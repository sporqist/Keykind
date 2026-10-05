//! The UI thread: tray icon, tray menu and global hotkeys.
//!
//! Ported from `WndProc`, `handleMenuCommand`, `buildContextMenu`, `updateTrayTooltip` and `run` (source/app.d).
//! Key handling runs on the hook thread; this thread sends it [`Command`]s and shows its [`Status`]. The menu is
//! built from the status each time it opens, so it can't go stale.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use reneo_core::config::{self, Config};
use reneo_core::localization::{text, Language, Text};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CheckMenuRadioItem, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetMessageW, KillTimer, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetMenuDefaultItem, SetTimer, TranslateMessage, HMENU, MB_ICONERROR, MB_ICONWARNING, MB_OK, MENU_ITEM_FLAGS, MESSAGEBOX_STYLE, MF_BYPOSITION,
    MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, SW_SHOWNORMAL, WM_CLOSE,
    WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::hook::{Command, HookSetup, HookThread, Snapshot, UiNotice, WM_HOOK_NOTICE};
use crate::flyout::{self, FlyoutAction, FlyoutData, WM_FLYOUT_ACTION};
use crate::osk::{self, OskSetup, OskState};
use crate::setup::{self, Setup};
use crate::theme;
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
const ID_VERSION: u32 = 0x110E;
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

/// Runs ReNeo until it's quit from the tray menu
pub fn run(data_dir: PathBuf, setup: Setup, log_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    init_com();
    // SAFETY: the class is registered with a valid window procedure before the window is created
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("ReNeo"), ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("ReNeo"), w!("ReNeo"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?
    };
    // SAFETY: plain FFI call
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    // The settings window asks to apply the saved config.json. It runs without administrator rights, so this one
    // message must be let through to the elevated ReNeo. All it does is reload, like the tray menu's "Reload".
    // SAFETY: plain FFI calls with our own window
    let reload_settings = unsafe {
        let message = RegisterWindowMessageW(w!("ReNeoReloadSettings"));
        let _ = ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None);
        message
    };

    let Setup { config, config_dir, engine, hook, first_start } = setup;
    let layouts = layout_names(&engine);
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
        osk,
        hook: Some(hook),
        tray,
        icons,
        taskbar_created,
        reload_settings,
        quitting: false,
        updates: std::sync::mpsc::channel(),
        notification: None,
    };
    app.register_hotkeys();
    theme::apply_menu_theme(hwnd, app.config.dark_menus);
    app.refresh();
    if first_start {
        app.open_onboarding();
    }
    app.start_updates();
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
fn layout_names(engine: &reneo_core::engine::Engine) -> Vec<(String, Option<String>)> {
    engine.layouts().iter().map(|layout| (layout.name.clone(), layout.dll_name.clone())).collect()
}

fn osk_setup(config: &Config, engine: &reneo_core::engine::Engine, config_dir: &Path) -> OskSetup {
    OskSetup {
        layouts: engine.shared_layouts(),
        options: config.osk.options.clone(),
        appearance: config.osk.appearance,
        language: config.language,
        mirror_key: config.mirror_key,
        mirror_map: Arc::new(config.mirror_map.clone()),
        window_file: Some(config_dir.join("osk-window.json")),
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
                // A left click opens the flyout (design C); the right-click menu stays native
                NIN_SELECT => {
                    with_app(|app| flyout::toggle(hwnd, anchor, app.flyout_data()));
                }
                WM_CONTEXTMENU => {
                    with_app(|app| app.show_menu(anchor));
                }
                NIN_BALLOONUSERCLICK => {
                    with_app(App::notification_clicked);
                }
                NIN_KEYSELECT => {
                    with_app(|app| {
                        if !app.tray.menu_just_closed() {
                            app.show_menu(anchor);
                        }
                    });
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_UPDATE_DONE => {
            with_app(App::update_finished);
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
            // Light or dark mode may have changed: menus pick it up after a flush
            if msg == WM_SETTINGCHANGE {
                with_app(|app| theme::apply_menu_theme(hwnd, app.config.dark_menus));
            }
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
    osk: OskSetup,
    /// `None` after quitting
    hook: Option<HookThread>,
    tray: TrayIcon,
    icons: Option<TrayIcons>,
    taskbar_created: u32,
    reload_settings: u32,
    quitting: bool,
    /// A finished update check, from its background thread
    updates: (std::sync::mpsc::Sender<UpdateResult>, std::sync::mpsc::Receiver<UpdateResult>),
    /// What a click on the last notification does
    notification: Option<NotificationClick>,
}

type UpdateResult = Result<update::Outcome, String>;

#[derive(Clone, Debug)]
enum NotificationClick {
    OpenPage(String),
    Install,
}

/// Posted when an update check finished
const WM_UPDATE_DONE: u32 = WM_APP + 18;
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

    /// What the flyout shows
    fn flyout_data(&self) -> FlyoutData {
        let status = self.status();
        let language = self.language();
        let layout = status.layout.and_then(|i| self.layouts.get(i)).map(|(name, _)| name.clone());
        let subtitle = match (tray_state(&status), layout) {
            (TrayState::Paused, _) => text(language, Text::TrayPaused, &[]),
            (TrayState::Bypassed, _) | (_, None) => text(language, Text::TrayBypassed, &[]),
            (_, Some(name)) => text(language, if status.standalone { Text::FlyoutStandalone } else { Text::FlyoutExtension }, &[&name]),
        };
        let layouts = if self.config.standalone_mode { self.layouts.iter().map(|(name, _)| name.clone()).collect() } else { Vec::new() };
        FlyoutData {
            language,
            dark: !osk::system_is_light(),
            enabled: status.enabled,
            activation_hotkey: self.config.hotkeys.toggle_activation.map(|h| h.label(language)).unwrap_or_default(),
            osk_hotkey: self.config.hotkeys.toggle_osk.map_or_else(|| BUILTIN_OSK_HOTKEY.to_string(), |h| h.label(language)),
            one_handed_hotkey: self.config.hotkeys.toggle_one_handed_mode.map_or_else(|| BUILTIN_ONE_HANDED_HOTKEY.to_string(), |h| h.label(language)),
            subtitle,
            selected_layout: self.layouts.iter().position(|(name, _)| *name == self.config.standalone_layout),
            layouts,
            osk_visible: osk::is_visible(),
            one_handed: status.one_handed,
            layer: status.osk_layer,
            mod4_lock: status.mod4_lock,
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

    fn show_menu(&mut self, anchor: POINT) {
        let Ok(menu) = self.build_menu() else { return };
        let command = self.tray.show_menu(self.hwnd, menu, anchor);
        // SAFETY: our own menu, also destroys the layout submenu
        let _ = unsafe { DestroyMenu(menu) };
        self.handle_command(command);
        self.refresh();
    }

    fn build_menu(&self) -> windows::core::Result<HMENU> {
        let language = self.language();
        let status = self.status();
        let hotkey_label = |hotkey: Option<reneo_core::config::Hotkey>| hotkey.map(|h| h.label(language)).unwrap_or_default();
        let item = |id: Text, args: &[&dyn std::fmt::Display]| HSTRING::from(text(language, id, args));
        // Menu items with a hotkey show it right-aligned after a tab
        let with_hotkey = |id: Text, hotkey: &str| {
            let label = text(language, id, &[]);
            HSTRING::from(if hotkey.is_empty() { label } else { format!("{label}	{hotkey}") })
        };

        // SAFETY: menus are created and filled by us; strings live until the call returns
        unsafe {
            let menu = CreatePopupMenu()?;
            if let Some(version) = self.waiting_update() {
                AppendMenuW(menu, MF_STRING, ID_INSTALL_UPDATE as usize, &item(Text::MenuInstallUpdate, &[&version]))?;
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            }
            // In extension mode the layout is selected in Windows, so the submenu is disabled and says why
            if self.config.standalone_mode {
                let layouts = CreatePopupMenu()?;
                for (i, (name, _)) in self.layouts.iter().enumerate() {
                    AppendMenuW(layouts, MF_STRING, ID_LAYOUT as usize + i, &HSTRING::from(name.as_str()))?;
                }
                if let Some(selected) = self.layouts.iter().position(|(name, _)| *name == self.config.standalone_layout) {
                    let _ = CheckMenuRadioItem(layouts, 0, self.layouts.len() as u32 - 1, selected as u32, MF_BYPOSITION.0);
                }
                let (label, state) = if status.standalone { (Text::MenuChooseLayout, MF_STRING) } else { (Text::MenuLayoutFromWindows, MF_GRAYED) };
                AppendMenuW(menu, MF_POPUP | state, layouts.0 as usize, &item(label, &[]))?;
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            }

            let osk_hotkey = hotkey_label(self.config.hotkeys.toggle_osk);
            let osk_hotkey = if osk_hotkey.is_empty() { BUILTIN_OSK_HOTKEY.to_string() } else { osk_hotkey };
            AppendMenuW(menu, MF_STRING | checked(osk::is_visible()), ID_OSK as usize, &with_hotkey(Text::MenuOsk, &osk_hotkey))?;
            let one_handed = hotkey_label(self.config.hotkeys.toggle_one_handed_mode);
            let one_handed = if one_handed.is_empty() { BUILTIN_ONE_HANDED_HOTKEY.to_string() } else { one_handed };
            AppendMenuW(menu, MF_STRING | checked(status.one_handed), ID_ONE_HANDED_MODE as usize, &with_hotkey(Text::MenuOneHandedMode, &one_handed))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            AppendMenuW(menu, MF_STRING, ID_OPEN_SETTINGS as usize, &item(Text::MenuOpenSettings, &[]))?;
            if cfg!(feature = "file-log") {
                AppendMenuW(menu, MF_STRING, ID_OPEN_LOG_FOLDER as usize, &item(Text::MenuOpenLogFolder, &[]))?;
            }
            AppendMenuW(menu, MF_STRING, ID_RELOAD as usize, &item(Text::MenuReload, &[]))?;
            let activation = hotkey_label(self.config.hotkeys.toggle_activation);
            let toggle = if status.enabled { Text::MenuDisable } else { Text::MenuEnable };
            AppendMenuW(menu, MF_STRING, ID_ACTIVATE as usize, &with_hotkey(toggle, &activation))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            AppendMenuW(menu, MF_STRING | MF_GRAYED, ID_VERSION as usize, &HSTRING::from(version_label(language)))?;
            AppendMenuW(menu, MF_STRING, ID_QUIT as usize, &item(Text::MenuQuit, &[]))?;
            SetMenuDefaultItem(menu, ID_ACTIVATE, 0)?;
            Ok(menu)
        }
    }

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

    /// Starts the settings window next to reneo.exe, or opens config.json if there is none
    fn open_settings(&self) {
        let window = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("reneo-settings.exe")));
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
        let state = update::State::load(&self.update_state_path());
        let pending = state.available.as_ref().is_some_and(|a| a.setup.is_some() && Some(a.version) > update::current_version());
        if pending && self.config.update_action == reneo_core::update::UpdateAction::InstallAtNextStart {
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
        use reneo_core::update::UpdateAction;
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
        let title = text(language, Text::UpdateAvailable, &[&available.version]);
        match (self.config.update_action, available.setup.is_some()) {
            (UpdateAction::InstallNow, true) => self.install_update(),
            (UpdateAction::InstallAtNextStart, true) => self.tray.notify(&title, &text(language, Text::UpdateAtNextStart, &[])),
            (UpdateAction::DownloadAndAsk, true) => {
                self.notification = Some(NotificationClick::Install);
                self.tray.notify(&title, &text(language, Text::UpdateReady, &[]));
            }
            _ => {
                self.notification = Some(NotificationClick::OpenPage(available.page.clone()));
                self.tray.notify(&title, &text(language, Text::UpdateSeeNews, &[]));
            }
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
    fn waiting_update(&self) -> Option<reneo_core::update::Version> {
        let state = update::State::load(&self.update_state_path());
        let available = state.available?;
        (available.setup.is_some() && Some(available.version) > update::current_version()).then_some(available.version)
    }

    /// Runs the downloaded setup; it stops ReNeo and starts it again
    fn install_update(&mut self) {
        let state = update::State::load(&self.update_state_path());
        let Some((setup, hash)) = state.available.and_then(|a| a.setup) else { return };
        if let Err(e) = update::install(&setup, &hash) {
            let language = self.language();
            message_box(&text(language, Text::UpdateFailed, &[&e]), "ReNeo", MB_ICONWARNING);
        }
    }

    /// The first start: choose the layout and whether to install the Windows driver
    fn open_onboarding(&self) {
        let Some(window) = std::env::current_exe().ok().map(|exe| exe.with_file_name("reneo-settings.exe")).filter(|w| w.is_file()) else { return };
        // SAFETY: plain FFI call with valid strings
        unsafe { ShellExecuteW(Some(self.hwnd), w!("open"), &HSTRING::from(window.as_os_str()), w!("--onboarding"), None, SW_SHOWNORMAL) };
    }

    fn reload(&mut self) {
        debug_log!("Reloading");
        match setup::load(&self.data_dir) {
            Ok(Setup { config, config_dir, engine, hook, .. }) => {
                self.layouts = layout_names(&engine);
                self.osk = osk_setup(&config, &engine, &self.config_dir);
                osk::set_setup(&self.osk);
                self.config = config;
                self.config_dir = config_dir;
                self.send(Command::Reload(Box::new(engine), hook));
                self.register_hotkeys();
                theme::apply_menu_theme(self.hwnd, self.config.dark_menus);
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

fn checked(on: bool) -> MENU_ITEM_FLAGS {
    if on { MF_CHECKED } else { MENU_ITEM_FLAGS(0) }
}

fn logging_active() -> bool {
    #[cfg(feature = "file-log")]
    return crate::logging::file_logging_active();
    #[cfg(not(feature = "file-log"))]
    false
}

/// Opens a file with its associated program, or a folder in Explorer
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
            lines.push(format!("ReNeo · {}", text(language, Text::TrayPaused, &[])));
            if let Some(hotkey) = activation_hotkey {
                lines.push(text(language, Text::TrayResumeHint, &[&hotkey]));
            }
        }
        (TrayState::Bypassed, _) | (_, None) => {
            lines.push(format!("ReNeo · {}", text(language, Text::TrayBypassed, &[])));
            let reason = if status.blacklisted { Text::TrayBlacklisted } else { Text::TrayNoNeoLayout };
            lines.push(text(language, reason, &[]));
        }
        (_, Some((name, dll_name))) => {
            lines.push(format!("ReNeo · {name}"));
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
    lines.join("\n")
}

/// The release workflow sets `RENEO_VERSION` to the tag, other builds are development builds
fn version_label(language: Language) -> String {
    match option_env!("RENEO_VERSION") {
        Some(version) if !version.is_empty() => format!("ReNeo {version}"),
        _ => text(language, Text::MenuDevelopmentVersion, &[]),
    }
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
        assert_eq!(tip(extension, None, false), "ReNeo · Bone\nExtension for kbdbone.dll");
        let standalone = Snapshot { standalone: true, mod4_lock: true, one_handed: true, layout: Some(0), ..extension };
        assert_eq!(tip(standalone, None, true), "ReNeo · Neo\nStandalone\nMod4 lock on\nOne-handed mode on\nWriting log");

        let paused = Snapshot { enabled: false, ..extension };
        assert_eq!(tip(paused, Some("Shift+Pause"), false), "ReNeo · paused\nShift+Pause to resume");
        assert_eq!(tip(paused, None, false), "ReNeo · paused");
        assert_eq!(tip(Snapshot { blacklisted: true, ..extension }, None, false), "ReNeo · not active right now\nOff in this window (exclusion list)");
        assert_eq!(
            tooltip(Language::German, &Snapshot { bypassed: true, ..extension }, &layouts, None, false),
            "ReNeo · gerade nicht aktiv\nIn Windows ist kein Neo-Layout eingestellt"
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
        }
    }
}
