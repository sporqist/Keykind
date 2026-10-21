//! The UI thread: tray icon, tray menu and global hotkeys.
//!
//! Ported from `WndProc`, `handleMenuCommand`, `buildContextMenu`, `updateTrayTooltip` and `run` (source/app.d).
//! Key handling runs on the hook thread; this thread sends it [`Command`]s and shows its [`Status`]. The menu is
//! built from the status each time it opens, so it can't go stale.

use keykind_core::layout::{Layout, LayoutGroup};
use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use keykind_core::config::{self, Config};
use keykind_core::localization::{text, Language, Text};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetMessageW, KillTimer, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetTimer, TranslateMessage, MB_ICONERROR, MB_ICONWARNING, MB_OK, MESSAGEBOX_STYLE, MSG, MSGFLT_ALLOW, SW_SHOWNORMAL, WM_CLOSE,
    WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::hook::{Command, HookSetup, HookThread, Snapshot, UiNotice, WM_HOOK_NOTICE};
use crate::flyout::{self, FlyoutAction, FlyoutData, WM_FLYOUT_ACTION};
use crate::osk::{self, OskSetup, OskState};
use crate::setup::{self, Setup};
use crate::toast::{self, Toast};
use crate::tray::{TrayIcon, TrayIcons, TrayState, NIN_BALLOONUSERCLICK, NIN_KEYSELECT, NIN_SELECT, WM_TRAYICON};
use crate::update;

const TRAY_ICON_ID: u32 = 0x1000;

// Menu commands
const ID_ACTIVATE: u32 = 0x1100;
const ID_RELOAD: u32 = 0x1101;
const ID_OSK: u32 = 0x1102;
const ID_ONE_HANDED_MODE: u32 = 0x1103;
const ID_OPEN_SETTINGS: u32 = 0x1104;
const ID_OPEN_LOG_FOLDER: u32 = 0x1105;
const ID_INSTALL_UPDATE: u32 = 0x1106;
const ID_QUIT: u32 = 0x110F;
/// Plus the layout index
const ID_LAYOUT: u32 = 0x1200;

// Global hotkeys
const HOTKEY_ACTIVATION: i32 = 1;
const HOTKEY_OSK: i32 = 2;
const HOTKEY_ONE_HANDED_MODE: i32 = 3;
const HOTKEY_OSK_EVADE: i32 = 4;

/// Mod3+F10 always toggles one-handed mode and Mod3+F1 the OSK, also without a configured hotkey
const BUILTIN_ONE_HANDED_HOTKEY: &str = "M3+F10";
const BUILTIN_OSK_HOTKEY: &str = "M3+F1";
const BUILTIN_OSK_EVADE_HOTKEY: &str = "M3+F2";

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// A status notice arrived while the app was busy (e.g. showing the menu)
    static REFRESH_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// COM on the UI thread, which UI Automation (screen readers) needs
pub fn init_com() {
    // SAFETY: once per thread, before any COM use
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// Hands memory that the heap keeps after startup's temporary allocations (parsing the data files) back to Windows.
/// Later allocations get fresh pages as usual.
pub fn trim_memory() {
    use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    /// HEAP_OPTIMIZE_RESOURCES_INFORMATION
    #[repr(C)]
    struct Information {
        version: u32,
        flags: u32,
    }
    let information = Information { version: 1, flags: 0 };
    // SAFETY: the structure Windows expects for this class, with its size; no heap handle means all heaps
    let _ = unsafe { HeapSetInformation(None, HeapOptimizeResources, Some((&raw const information).cast()), size_of::<Information>()) };
}

/// Runs Keykind until it's quit from the tray menu
pub fn run(data_dir: PathBuf, setup: Setup, log_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    init_com();
    crate::paint::use_configured_renderer(setup.config.renderer);
    debug_log!("Drawing with the {:?} renderer", crate::paint::renderer());
    // SAFETY: the class is registered with a valid window procedure before the window is created
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("Keykind"), ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("Keykind"), w!("Keykind"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?
    };
    // SAFETY: plain FFI call
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    // The settings window asks to apply the saved config.json. It runs without administrator rights, so this one
    // message must be let through to the elevated Keykind. All it does is reload, like the tray menu's "Reload".
    // SAFETY: plain FFI calls with our own window
    let reload_settings = unsafe {
        let message = RegisterWindowMessageW(w!("KeykindReloadSettings"));
        let _ = ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None);
        message
    };
    // The settings window asks to save the key record; the same applies
    // SAFETY: plain FFI calls with our own window
    let save_key_record = unsafe {
        let message = RegisterWindowMessageW(w!("KeykindSaveKeyRecord"));
        let _ = ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None);
        message
    };

    let Setup { config, config_dir, engine, hook, first_start } = setup;
    let layouts = layout_names(&engine);
    let layout_groups = engine.layouts().iter().map(Layout::group).collect();
    let osk = osk_setup(&config, &engine, &config_dir);
    let hook = HookThread::spawn(HookSetup { engine, config: hook, notify: Some(hwnd.0 as isize) })?;
    // The hook only reports key presses while the on-screen keyboard shows them
    let status = Arc::clone(&hook.status);
    osk::on_visibility_change(move |visible| status.osk_visible.store(visible, Ordering::Relaxed));
    // Keys tapped on the interactive on-screen keyboard go to the hook like physical ones
    let keys = hook.key_sender();
    osk::set_key_sink(move |scan, down| keys.send(scan, down));

    let icons = TrayIcons::load();
    let mut tray = TrayIcon::new(hwnd, TRAY_ICON_ID, icons.as_ref().map(|i| i.get(TrayState::Active)).unwrap_or_default());
    tray.show();

    let mut app = App {
        hwnd,
        data_dir,
        config_dir,
        log_dir,
        config,
        layouts,
        layout_groups,
        osk,
        hook: Some(hook),
        tray,
        icons,
        taskbar_created,
        reload_settings,
        save_key_record,
        quitting: false,
        updates: std::sync::mpsc::channel(),
        notification: None,
        toast: None,
    };
    app.register_hotkeys();
    app.refresh();
    if first_start {
        app.open_onboarding();
    }
    app.start_updates();
    flyout::prepare(hwnd, app.flyout_data());
    trim_memory();
    APP.with(|cell| *cell.borrow_mut() = Some(app));

    let mut msg = MSG::default();
    // SAFETY: standard message loop
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|cell| cell.borrow_mut().take());
    Ok(())
}

/// Name and driver of each layout, for the menu and tooltip
fn layout_names(engine: &keykind_core::engine::Engine) -> Vec<(String, Option<String>)> {
    engine.layouts().iter().map(|layout| (layout.name.clone(), layout.dll_name.clone())).collect()
}

fn osk_setup(config: &Config, engine: &keykind_core::engine::Engine, config_dir: &Path) -> OskSetup {
    OskSetup {
        layouts: engine.shared_layouts(),
        options: config.osk.options.clone(),
        appearance: config.osk.appearance,
        language: config.language,
        mirror_key: config.mirror_key,
        mirror_map: Arc::new(config.mirror_map.clone()),
        window_file: Some(config_dir.join("osk-window.json")),
        opacity: config.osk.opacity,
        evade_hotkey: config.hotkeys.toggle_osk_evade.map_or_else(|| BUILTIN_OSK_EVADE_HOTKEY.to_string(), |h| h.label(config.language)),
    }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let result = APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut app) => app.as_mut().map(f),
        Err(_) => None,
    });
    if result.is_some() && REFRESH_PENDING.take() {
        with_app(App::refresh);
    }
    result
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            // Version 4: the event is in the low word of lParam, the icon's anchor point in wParam
            let anchor = POINT { x: i32::from(wparam.0 as u16 as i16), y: i32::from((wparam.0 >> 16) as u16 as i16) };
            match lparam.0 as u32 & 0xFFFF {
                // Left click, right click and the keyboard (Enter or the menu key on the focused icon) all open the
                // flyout; it replaced the old native menu
                NIN_SELECT | WM_CONTEXTMENU => {
                    with_app(|app| flyout::toggle(hwnd, anchor, app.flyout_data()));
                }
                NIN_KEYSELECT => {
                    with_app(|app| {
                        if !app.tray.key_select_repeated() {
                            flyout::toggle(hwnd, anchor, app.flyout_data());
                        }
                    });
                }
                NIN_BALLOONUSERCLICK => {
                    with_app(App::notification_clicked);
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_UPDATE_DONE => {
            with_app(App::update_finished);
            return LRESULT(0);
        }
        WM_UPDATE_INSTALL => {
            with_app(App::install_update);
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == UPDATE_TIMER || wparam.0 == UPDATE_FIRST_TIMER => {
            if wparam.0 == UPDATE_FIRST_TIMER {
                // SAFETY: our own window and timer
                let _ = unsafe { KillTimer(Some(hwnd), UPDATE_FIRST_TIMER) };
            }
            with_app(App::check_for_updates_if_due);
            return LRESULT(0);
        }
        WM_FLYOUT_ACTION => {
            let command = match FlyoutAction::from_code(wparam.0) {
                Some(FlyoutAction::ToggleEnabled) => ID_ACTIVATE,
                Some(FlyoutAction::ToggleOsk) => ID_OSK,
                Some(FlyoutAction::ToggleOneHanded) => ID_ONE_HANDED_MODE,
                Some(FlyoutAction::OpenSettings) => ID_OPEN_SETTINGS,
                Some(FlyoutAction::Quit) => ID_QUIT,
                Some(FlyoutAction::InstallUpdate) => ID_INSTALL_UPDATE,
                Some(FlyoutAction::Layout(index)) => ID_LAYOUT + index as u32,
                None => 0,
            };
            with_app(|app| {
                app.handle_command(command);
                app.refresh();
            });
            return LRESULT(0);
        }
        WM_HOOK_NOTICE => {
            match UiNotice::from_wparam(wparam) {
                Some(UiNotice::State) if with_app(App::refresh).is_none() => REFRESH_PENDING.set(true),
                Some(UiNotice::State) => {}
                Some(UiNotice::ToggleOsk) => {
                    with_app(|app| app.handle_command(ID_OSK));
                }
                Some(UiNotice::ToggleOskEvade) => osk::toggle_evade(),
                Some(UiNotice::Osk) => {
                    with_app(|app| osk::update(app.osk_state()));
                }
                None => {}
            }
            return LRESULT(0);
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_OSK_EVADE {
                osk::toggle_evade();
                return LRESULT(0);
            }
            let command = match wparam.0 as i32 {
                HOTKEY_ACTIVATION => ID_ACTIVATE,
                HOTKEY_OSK => ID_OSK,
                HOTKEY_ONE_HANDED_MODE => ID_ONE_HANDED_MODE,
                _ => 0,
            };
            with_app(|app| app.handle_command(command));
            return LRESULT(0);
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            // The taskbar's DPI might have changed
            with_app(|app| app.reload_icons());
        }
        WM_CLOSE => {
            // Only the tray menu quits, WM_CLOSE from other programs is ignored
            if with_app(|app| app.quitting).unwrap_or(false) {
                // SAFETY: our own window
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            // SAFETY: plain FFI call
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {
            // When Explorer restarts, the shell broadcasts TaskbarCreated and tray icons must be added again
            if with_app(|app| msg == app.save_key_record).unwrap_or(false) {
                with_app(App::save_key_record);
                return LRESULT(0);
            }
            if with_app(|app| msg == app.reload_settings).unwrap_or(false) {
                with_app(|app| {
                    app.reload();
                    app.refresh();
                });
                return LRESULT(0);
            }
            if with_app(|app| msg == app.taskbar_created).unwrap_or(false) {
                with_app(|app| {
                    app.reload_icons();
                    app.tray.show();
                });
            }
        }
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ─── App ───────────────────────────────────────────────────────────────────────

struct App {
    hwnd: HWND,
    /// Program folder with layouts.json etc.
    data_dir: PathBuf,
    /// Folder of the user's config.json
    config_dir: PathBuf,
    log_dir: PathBuf,
    config: Config,
    layouts: Vec<(String, Option<String>)>,
    /// The quick menu's group of each layout
    layout_groups: Vec<LayoutGroup>,
    osk: OskSetup,
    /// `None` after quitting
    hook: Option<HookThread>,
    tray: TrayIcon,
    icons: Option<TrayIcons>,
    taskbar_created: u32,
    reload_settings: u32,
    save_key_record: u32,
    quitting: bool,
    /// A finished update check, from its background thread
    updates: (std::sync::mpsc::Sender<UpdateResult>, std::sync::mpsc::Receiver<UpdateResult>),
    /// What a click on the last tray balloon does
    notification: Option<NotificationClick>,
    /// The last update toast, kept so its buttons keep working
    toast: Option<windows::UI::Notifications::ToastNotification>,
}

type UpdateResult = Result<update::Outcome, String>;

#[derive(Clone, Debug)]
enum NotificationClick {
    OpenPage(String),
    Install,
}

/// Posted when an update check finished
const WM_UPDATE_DONE: u32 = WM_APP + 18;
/// Posted when "Jetzt installieren" was clicked in the update toast
const WM_UPDATE_INSTALL: u32 = WM_APP + 20;
/// Looks every hour whether a check is due (the interval itself comes from the settings)
const UPDATE_TIMER: usize = 7;
const UPDATE_TIMER_MS: u32 = 60 * 60 * 1000;
/// The first look a minute after starting, when the network is likely up
const UPDATE_FIRST_TIMER: usize = 8;

impl App {
    fn status(&self) -> Snapshot {
        self.hook.as_ref().map(|hook| hook.status.snapshot()).unwrap_or_default()
    }

    fn send(&self, command: Command) {
        if let Some(hook) = &self.hook {
            hook.send(command);
        }
    }

    fn language(&self) -> Language {
        self.config.language
    }

    fn osk_state(&self) -> OskState {
        let status = self.status();
        OskState {
            layout: status.layout,
            layer: status.osk_layer,
            capslock: status.capslock,
            mod4_lock: status.mod4_lock,
            pressed: status.pressed,
            one_handed: status.one_handed,
            mirroring: status.mirroring,
        }
    }

    /// Updates icon and tooltip from the hook's status
    fn refresh(&mut self) {
        let status = self.status();
        if let Some(icons) = &self.icons {
            self.tray.set_icon(icons.get(tray_state(&status)));
        }
        let activation = self.config.hotkeys.toggle_activation.map(|hotkey| hotkey.label(self.language()));
        let tip = tooltip(self.language(), &status, &self.layouts, activation.as_deref(), logging_active());
        self.tray.set_tip(&tip);
        flyout::update(self.flyout_data());
    }

    /// Writes the hook's key record to the log folder and opens it
    fn save_key_record(&mut self) {
        let Some(hook) = &self.hook else { return };
        let (reply, answer) = std::sync::mpsc::channel();
        let version = option_env!("KEYKIND_VERSION").filter(|v| !v.is_empty()).unwrap_or("development build");
        let header = format!("Keykind key record ({version}), saved {}", local_time(false));
        hook.send(Command::KeyRecord { header, timeout: hooks_timeout(), reply });
        let Ok(record) = answer.recv_timeout(std::time::Duration::from_secs(2)) else {
            debug_log!("The hook thread didn't send the key record");
            return;
        };
        let path = self.log_dir.join(format!("key-record_{}.txt", local_time(true)));
        let written = std::fs::create_dir_all(&self.log_dir).and_then(|()| std::fs::write(&path, record));
        match written {
            Ok(()) => open_in_shell(self.hwnd, &path, true),
            Err(e) => debug_log!("Could not save the key record: {e}"),
        }
    }

    /// What the flyout shows
    fn flyout_data(&self) -> FlyoutData {
        let status = self.status();
        let language = self.language();
        let layout = status.layout.and_then(|i| self.layouts.get(i)).map(|(name, _)| name.clone());
        let notice = match (tray_state(&status), &layout) {
            (TrayState::Paused, _) => Some(text(language, Text::TrayPaused, &[])),
            (TrayState::Bypassed, _) | (_, None) => Some(text(language, Text::TrayBypassed, &[])),
            _ => None,
        };
        let layouts = if self.config.standalone_mode {
            self.layouts.iter().zip(&self.layout_groups).map(|((name, _), group)| (name.clone(), *group)).collect()
        } else {
            Vec::new()
        };
        FlyoutData {
            language,
            dark: !osk::system_is_light(),
            enabled: status.enabled,
            activation_hotkey: self.config.hotkeys.toggle_activation.map(|h| h.label(language)).unwrap_or_default(),
            osk_hotkey: self.config.hotkeys.toggle_osk.map_or_else(|| BUILTIN_OSK_HOTKEY.to_string(), |h| h.label(language)),
            one_handed_hotkey: self.config.hotkeys.toggle_one_handed_mode.map_or_else(|| BUILTIN_ONE_HANDED_HOTKEY.to_string(), |h| h.label(language)),
            layout: layout.unwrap_or_default(),
            notice,
            selected_layout: self.layouts.iter().position(|(name, _)| *name == self.config.standalone_layout),
            layouts,
            osk_visible: osk::is_visible(),
            one_handed: status.one_handed,
            layer: status.osk_layer,
            mod4_lock: status.mod4_lock,
            update: self.waiting_update().map(|version| version.to_string()),
        }
    }

    fn reload_icons(&mut self) {
        if let Some(icons) = TrayIcons::load() {
            self.icons = Some(icons);
            self.refresh();
        }
    }

    fn register_hotkeys(&self) {
        let hotkeys = [
            (HOTKEY_ACTIVATION, self.config.hotkeys.toggle_activation),
            (HOTKEY_OSK, self.config.hotkeys.toggle_osk),
            (HOTKEY_ONE_HANDED_MODE, self.config.hotkeys.toggle_one_handed_mode),
            (HOTKEY_OSK_EVADE, self.config.hotkeys.toggle_osk_evade),
        ];
        for (id, hotkey) in hotkeys {
            // SAFETY: plain FFI calls with our own window
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), id);
                if let Some(hotkey) = hotkey {
                    if RegisterHotKey(Some(self.hwnd), id, HOT_KEY_MODIFIERS(hotkey.modifiers), u32::from(hotkey.vk)).is_err() {
                        debug_log!("Could not register hotkey {}", hotkey.label(Language::English));
                    }
                }
            }
        }
    }

    // ─── Menu ──────────────────────────────────────────────────────────────────

    fn handle_command(&mut self, command: u32) {
        match command {
            0 => {} // dismissed
            ID_ACTIVATE => self.send(Command::ToggleEnabled),
            ID_OSK => osk::toggle(&self.osk, self.osk_state()),
            ID_ONE_HANDED_MODE => self.send(Command::ToggleOneHandedMode),
            ID_OPEN_SETTINGS => self.open_settings(),
            ID_INSTALL_UPDATE => self.install_update(),
            ID_OPEN_LOG_FOLDER => {
                let _ = std::fs::create_dir_all(&self.log_dir);
                open_in_shell(self.hwnd, &self.log_dir, false);
            }
            ID_RELOAD => self.reload(),
            ID_QUIT => self.quit(),
            _ if command >= ID_LAYOUT && ((command - ID_LAYOUT) as usize) < self.layouts.len() => {
                self.select_layout((command - ID_LAYOUT) as usize);
            }
            _ => {}
        }
    }

    /// Starts the settings window next to keykind.exe, or opens config.json if there is none
    fn open_settings(&self) {
        let window = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("keykind-settings.exe")));
        match window {
            Some(window) if window.is_file() => open_in_shell(self.hwnd, &window, false),
            _ => open_in_shell(self.hwnd, &self.config_dir.join("config.json"), true),
        }
    }

    fn update_state_path(&self) -> PathBuf {
        self.config_dir.join("update.json")
    }

    /// Installs an update the user wanted at this start, then looks for new ones on a timer
    fn start_updates(&mut self) {
        let mut state = update::State::load(&self.update_state_path());
        // After an update: the setup that installed this version (or an older one) isn't needed anymore
        if update::forget_installed(&mut state, update::current_version()) {
            state.save(&self.update_state_path());
        }
        let pending = state.available.as_ref().is_some_and(|a| a.setup.is_some() && Some(a.version) > update::current_version());
        if pending && self.config.update_action == keykind_core::update::UpdateAction::InstallAtNextStart {
            self.install_update();
        }
        // SAFETY: our own window and timers
        unsafe {
            SetTimer(Some(self.hwnd), UPDATE_FIRST_TIMER, 60 * 1000, None);
            SetTimer(Some(self.hwnd), UPDATE_TIMER, UPDATE_TIMER_MS, None);
        }
    }

    /// Looks for a new release in the background if the settings say it's time (never for development builds)
    fn check_for_updates_if_due(&mut self) {
        let state = update::State::load(&self.update_state_path());
        if update::current_version().is_none() || !self.config.update_check.due(state.last_check, update::now()) {
            return;
        }
        let (sender, path, action, hwnd) = (self.updates.0.clone(), self.update_state_path(), self.config.update_action, self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let mut state = update::State::load(&path);
            let result = update::check(&update::https_get, update::current_version(), action, &update::download_dir(), &mut state);
            state.save(&path);
            let _ = sender.send(result);
            // SAFETY: plain FFI call; if the window is gone, nobody waits for the result
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_UPDATE_DONE, WPARAM(0), LPARAM(0)) };
        });
    }

    /// Tells about a new version or installs it, as the settings say
    fn update_finished(&mut self) {
        use keykind_core::update::UpdateAction;
        let Ok(result) = self.updates.1.try_recv() else { return };
        let available = match result {
            Ok(update::Outcome::Available(available)) => available,
            Ok(_) => return,
            Err(e) => {
                debug_log!("Update check failed: {e}");
                return;
            }
        };
        let language = self.language();
        let say = |id: Text| text(language, id, &[]);
        let title = text(language, Text::UpdateAvailable, &[&available.version]);
        let whats_new = say(Text::UpdateWhatsNew);
        let page = Some((available.page.as_str(), whats_new.as_str()));
        match (self.config.update_action, available.setup.is_some()) {
            (UpdateAction::InstallNow, true) => self.install_update(),
            (UpdateAction::InstallAtNextStart, true) => {
                let message = say(Text::UpdateAtNextStart);
                self.notify(&Toast { title: &title, text: Some(&message), install: None, page }, &message, None);
            }
            (UpdateAction::DownloadAndAsk, true) => {
                let (message, install, later) = (say(Text::UpdateReady), say(Text::UpdateInstallNow), say(Text::UpdateLater));
                let toast = Toast { title: &title, text: Some(&message), install: Some((&install, &later)), page };
                self.notify(&toast, &format!("{message} {}", say(Text::UpdateClickToInstall)), Some(NotificationClick::Install));
            }
            _ => {
                let toast = Toast { title: &title, text: None, install: None, page };
                self.notify(&toast, &say(Text::UpdateSeeNews), Some(NotificationClick::OpenPage(available.page.clone())));
            }
        }
    }

    /// Shows a Windows notification with buttons, or a tray balloon where Windows won't show it (a copy without the
    /// installer's Start menu entry): `balloon` is its text, `click` what a click on it does
    fn notify(&mut self, notification: &Toast, balloon: &str, click: Option<NotificationClick>) {
        let hwnd = self.hwnd.0 as isize;
        self.toast = toast::show(notification, move || {
            // SAFETY: plain FFI call; if the window is gone, nobody installs
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_UPDATE_INSTALL, WPARAM(0), LPARAM(0)) };
        });
        if self.toast.is_none() {
            self.notification = click;
            self.tray.notify(notification.title, balloon);
        }
    }

    fn notification_clicked(&mut self) {
        match self.notification.take() {
            Some(NotificationClick::Install) => self.install_update(),
            Some(NotificationClick::OpenPage(page)) if page.starts_with("https://") => open_in_shell(self.hwnd, Path::new(&page), false),
            _ => {}
        }
    }

    /// The version of a downloaded update that waits to be installed
    fn waiting_update(&self) -> Option<keykind_core::update::Version> {
        let state = update::State::load(&self.update_state_path());
        let available = state.available?;
        (available.setup.is_some() && Some(available.version) > update::current_version()).then_some(available.version)
    }

    /// Runs the downloaded setup; it stops Keykind and starts it again
    fn install_update(&mut self) {
        let state = update::State::load(&self.update_state_path());
        let Some((setup, hash)) = state.available.and_then(|a| a.setup) else { return };
        if let Err(e) = update::install(&setup, &hash) {
            let language = self.language();
            message_box(&text(language, Text::UpdateFailed, &[&e]), "Keykind", MB_ICONWARNING);
        }
    }

    /// The first start: choose the layout and whether to install the Windows driver
    fn open_onboarding(&self) {
        let Some(window) = std::env::current_exe().ok().map(|exe| exe.with_file_name("keykind-settings.exe")).filter(|w| w.is_file()) else { return };
        // SAFETY: plain FFI call with valid strings
        unsafe { ShellExecuteW(Some(self.hwnd), w!("open"), &HSTRING::from(window.as_os_str()), w!("--onboarding"), None, SW_SHOWNORMAL) };
    }

    fn reload(&mut self) {
        debug_log!("Reloading");
        match setup::load(&self.data_dir) {
            Ok(Setup { config, config_dir, engine, hook, .. }) => {
                self.layouts = layout_names(&engine);
                self.layout_groups = engine.layouts().iter().map(Layout::group).collect();
                crate::paint::use_configured_renderer(config.renderer);
                self.osk = osk_setup(&config, &engine, &self.config_dir);
                osk::set_setup(&self.osk);
                self.config = config;
                self.config_dir = config_dir;
                self.send(Command::Reload(Box::new(engine), hook));
                self.register_hotkeys();
            }
            // Keep running with the previous settings
            Err(e) => {
                let language = self.language();
                message_box(&text(language, Text::ErrorOccurredWhileStarting, &[&e]), &text(language, Text::ErrorWhileInitializing, &[]), MB_ICONERROR);
            }
        }
    }

    /// Uses another layout in standalone mode and remembers it in config.json
    fn select_layout(&mut self, index: usize) {
        self.send(Command::SelectStandaloneLayout(index));
        let name = self.layouts[index].0.clone();
        let path = self.config_dir.join("config.json");
        match config::read_json(&path, self.language()) {
            Ok(mut json) => {
                json["standaloneLayout"] = name.clone().into();
                if let Err(e) = config::write_json(&path, &json) {
                    debug_log!("Could not write config: {e}");
                }
            }
            Err(e) => debug_log!("Could not read config: {e}"),
        }
        self.config.standalone_layout = name;
    }

    fn quit(&mut self) {
        // Removes the hook and restores Numlock before the window goes away
        if let Some(hook) = self.hook.take() {
            hook.quit();
        }
        // SAFETY: plain FFI calls with our own window
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ACTIVATION);
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_OSK);
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ONE_HANDED_MODE);
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_OSK_EVADE);
        }
        self.tray.hide();
        self.quitting = true;
        // SAFETY: our own window; WM_CLOSE destroys it now
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn logging_active() -> bool {
    #[cfg(feature = "file-log")]
    return crate::logging::file_logging_active();
    #[cfg(not(feature = "file-log"))]
    false
}

/// Opens a file with its associated program, or a folder in Explorer
/// Local time as "2026-10-15 14:03:59", or with `file_name` as "2026-10-15_140359"
fn local_time(file_name: bool) -> String {
    // SAFETY: plain FFI call
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if file_name {
        format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    } else {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

/// Windows' LowLevelHooksTimeout in milliseconds, if the user or a program set it
fn hooks_timeout() -> Option<u32> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    let key = w!("Control Panel\\Desktop");
    let name = w!("LowLevelHooksTimeout");
    let mut value = 0u32;
    let mut size = 4u32;
    // SAFETY: the buffer is a DWORD of the given size
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size)) }.is_ok() {
        return Some(value);
    }
    let mut buffer = [0u16; 16];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the buffer and its size match
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length]).trim().parse().ok()
}

fn open_in_shell(hwnd: HWND, path: &Path, is_file: bool) {
    // SAFETY: plain FFI calls with valid strings
    unsafe {
        let result = ShellExecuteW(Some(hwnd), w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
        if result.0 as usize <= 32 && is_file {
            // No program is associated with the file type (common for .json), fall back to Notepad
            let quoted = HSTRING::from(format!("\"{}\"", path.display()));
            ShellExecuteW(Some(hwnd), w!("open"), w!("notepad.exe"), &quoted, None, SW_SHOWNORMAL);
        }
    }
}

pub fn message_box(message: &str, title: &str, style: MESSAGEBOX_STYLE) -> i32 {
    // SAFETY: plain FFI call with valid strings
    unsafe { MessageBoxW(None, &HSTRING::from(message), &HSTRING::from(title), MB_OK | style) }.0
}

// ─── What the tray shows ───────────────────────────────────────────────────────

pub fn tray_state(status: &Snapshot) -> TrayState {
    if !status.enabled {
        TrayState::Paused
    } else if status.bypassed || status.blacklisted || status.layout.is_none() {
        TrayState::Bypassed
    } else if status.mod4_lock {
        TrayState::Mod4Lock
    } else {
        TrayState::Active
    }
}

/// Tooltip lines: state, why, and active modes
pub fn tooltip(language: Language, status: &Snapshot, layouts: &[(String, Option<String>)], activation_hotkey: Option<&str>, logging: bool) -> String {
    let mut lines = Vec::new();
    let active = status.layout.and_then(|i| layouts.get(i));
    match (tray_state(status), active) {
        (TrayState::Paused, _) => {
            lines.push(format!("Keykind · {}", text(language, Text::TrayPaused, &[])));
            if let Some(hotkey) = activation_hotkey {
                lines.push(text(language, Text::TrayResumeHint, &[&hotkey]));
            }
        }
        (TrayState::Bypassed, _) | (_, None) => {
            lines.push(format!("Keykind · {}", text(language, Text::TrayBypassed, &[])));
            let reason = if status.blacklisted { Text::TrayBlacklisted } else { Text::TrayNoNeoLayout };
            lines.push(text(language, reason, &[]));
        }
        (_, Some((name, dll_name))) => {
            lines.push(format!("Keykind · {name}"));
            lines.push(if status.standalone {
                text(language, Text::TrayStandalone, &[])
            } else {
                text(language, Text::TrayExtension, &[&dll_name.as_deref().unwrap_or("?")])
            });
            if status.mod4_lock {
                lines.push(text(language, Text::TrayMod4Lock, &[]));
            }
            if status.one_handed {
                lines.push(text(language, Text::TrayOneHanded, &[]));
            }
        }
    }
    if logging {
        lines.push(text(language, Text::TrayLogging, &[]));
    }
    // The shell cuts tooltips after 127 characters: shorten the first line (a long layout name) so the others stay
    let length = |lines: &[String]| lines.iter().map(|line| line.encode_utf16().count()).sum::<usize>() + lines.len() - 1;
    if length(&lines) > 127 {
        let keep = lines[0].encode_utf16().count().saturating_sub(length(&lines) - 127 + 1);
        while lines[0].encode_utf16().count() > keep && lines[0].pop().is_some() {}
        lines[0].push('…');
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layouts() -> Vec<(String, Option<String>)> {
        vec![("Neo".to_string(), Some("kbdneo2.dll".to_string())), ("Bone".to_string(), Some("kbdbone.dll".to_string()))]
    }

    #[test]
    fn tray_states() {
        let active = Snapshot { enabled: true, layout: Some(0), ..Default::default() };
        assert_eq!(tray_state(&active), TrayState::Active);
        assert_eq!(tray_state(&Snapshot { mod4_lock: true, ..active }), TrayState::Mod4Lock);
        assert_eq!(tray_state(&Snapshot { blacklisted: true, mod4_lock: true, ..active }), TrayState::Bypassed);
        assert_eq!(tray_state(&Snapshot { bypassed: true, ..active }), TrayState::Bypassed);
        assert_eq!(tray_state(&Snapshot { layout: None, ..active }), TrayState::Bypassed);
        assert_eq!(tray_state(&Snapshot { enabled: false, bypassed: true, ..active }), TrayState::Paused);
    }

    #[test]
    fn tooltips() {
        let layouts = layouts();
        let tip = |status, hotkey, logging| tooltip(Language::English, &status, &layouts, hotkey, logging);

        let extension = Snapshot { enabled: true, layout: Some(1), ..Default::default() };
        assert_eq!(tip(extension, None, false), "Keykind · Bone\nExtension for kbdbone.dll");
        let standalone = Snapshot { standalone: true, mod4_lock: true, one_handed: true, layout: Some(0), ..extension };
        assert_eq!(tip(standalone, None, true), "Keykind · Neo\nStandalone\nMod4 lock on\nOne-handed mode on\nWriting log");

        let paused = Snapshot { enabled: false, ..extension };
        assert_eq!(tip(paused, Some("Shift+Pause"), false), "Keykind · paused\nShift+Pause to resume");
        assert_eq!(tip(paused, None, false), "Keykind · paused");
        assert_eq!(tip(Snapshot { blacklisted: true, ..extension }, None, false), "Keykind · not active right now\nOff in this window (exclusion list)");
        assert_eq!(
            tooltip(Language::German, &Snapshot { bypassed: true, ..extension }, &layouts, None, false),
            "Keykind · gerade nicht aktiv\nIn Windows ist kein Neo-Layout eingestellt"
        );
    }

    #[test]
    fn tooltips_fit_the_tray() {
        // The shell shows at most 127 characters (longer tooltips are cut). Worst case: the longest shipped layout
        // name, extension mode and every optional line.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo.join("layouts.json")).unwrap()).unwrap();
        let longest = json["layouts"].as_array().unwrap().iter().filter_map(|l| l["name"].as_str()).max_by_key(|n| n.chars().count()).unwrap();
        let layouts = vec![(longest.to_string(), Some("kbdneo2.dll".to_string()))];
        let status = Snapshot { enabled: true, layout: Some(0), mod4_lock: true, one_handed: true, ..Default::default() };
        for language in [Language::English, Language::German] {
            let tip = tooltip(language, &status, &layouts, None, true);
            assert!(tip.encode_utf16().count() <= 127, "{tip}");
            assert!(tip.ends_with(text(language, Text::TrayLogging, &[]).as_str()), "{tip}");
        }
        // Longer names (user layouts) lose their end, not the other lines
        let layouts = vec![("x".repeat(200), None)];
        let tip = tooltip(Language::English, &status, &layouts, None, true);
        assert_eq!(tip.encode_utf16().count(), 127);
        assert!(tip.starts_with("Keykind · xxx") && tip.contains("…\nExtension for ?") && tip.ends_with("Writing log"), "{tip}");
    }
}
