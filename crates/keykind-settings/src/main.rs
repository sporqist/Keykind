//! Keykind's settings window: native WinUI 3 through windows-reactor.
//!
//! A separate program that the tray starts on demand, so the key handling process never loads the WinUI runtime.
//! Every change is checked with Keykind's own rules, saved to config.json and applied by the running Keykind right away.
//! Texts come from the Fluent files in `locales/`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;
#[cfg(windows)]
mod drivers;
#[cfg(windows)]
mod onboarding;
#[cfg(windows)]
mod reveal;
#[cfg(windows)]
mod updates;

#[cfg(not(windows))]
fn main() {
    eprintln!("This settings window is for Windows, macOS gets its own");
}

#[cfg(windows)]
fn main() {
    window::run();
}

#[cfg(windows)]
mod window {
    use std::path::{Path, PathBuf};

    use keykind_core::localization::{text, Language, Text};
    use serde_json::Value;
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, MessageBoxW, PostMessageW, RegisterWindowMessageW, SystemParametersInfoW, MB_ICONWARNING, MB_OK, SPI_GETHIGHCONTRAST,
        SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    use windows_reactor::*;

    use crate::drivers::{self, Action};
    use crate::updates;
    use crate::model::{LayoutInfo, Settings};
    use keykind_core::driver::{DriverStatus, FileState};

    const SOURCE_URL: &str = "https://github.com/sporqist/Keykind";
    const NEO_URL: &str = "https://neo-layout.org";

    pub fn run() {
        let data_dir = match data_dir() {
            Ok(dir) => dir,
            Err(e) => return message_box(Language::default(), &e),
        };
        crate::reveal::install();
        // First start: Keykind opens the onboarding instead of the settings
        let result = if std::env::args().any(|arg| arg == "--onboarding") {
            App::run_component::<crate::onboarding::Onboarding>(data_dir.clone())
        } else {
            App::run_component::<SettingsWindow>(data_dir.clone())
        };
        if let Err(e) = result {
            // Most likely the Windows App Runtime is missing: fall back to editing config.json
            let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
            let settings = Settings::load(&data_dir, appdata.as_deref());
            let language = settings.as_ref().map_or(Language::default(), Settings::language);
            message_box(language, &text(language, Text::SettingsRuntimeMissing, &[&e]));
            if let Ok(settings) = settings {
                open(settings.path(), true);
            }
        }
    }

    fn message_box(language: Language, message: &str) {
        let title = text(language, Text::SettingsTitle, &[]);
        // SAFETY: plain FFI call with valid strings
        unsafe { MessageBoxW(None, &HSTRING::from(message), &HSTRING::from(title), MB_OK | MB_ICONWARNING) };
    }

    /// Data files next to the executable, else in the working directory (the repository root for `cargo run`)
    fn data_dir() -> Result<PathBuf, String> {
        let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        exe_dir
            .into_iter()
            .chain(std::env::current_dir().ok())
            .find(|dir| dir.join("layouts.json").is_file())
            .ok_or_else(|| "layouts.json not found next to the executable or in the working directory".to_string())
    }

    /// Opens a file with its program (Notepad for config.json if nothing is associated), a folder or a web page
    fn open(target: &Path, is_file: bool) {
        // SAFETY: plain FFI calls with valid strings
        unsafe {
            let result = ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL);
            if result.0 as usize <= 32 && is_file {
                let quoted = HSTRING::from(format!("\"{}\"", target.display()));
                ShellExecuteW(None, w!("open"), w!("notepad.exe"), &quoted, None, SW_SHOWNORMAL);
            }
        }
    }

    /// Asks a running Keykind to apply the saved settings. False if none runs.
    pub(crate) fn apply_in_keykind() -> bool {
        // SAFETY: plain FFI calls; the tray window lets exactly this message through
        unsafe {
            let message = RegisterWindowMessageW(w!("KeykindReloadSettings"));
            match FindWindowW(w!("Keykind"), w!("Keykind")) {
                Ok(window) => PostMessageW(Some(window), message, Default::default(), Default::default()).is_ok(),
                Err(_) => false,
            }
        }
    }

    /// Asks a running Keykind to save its key record to the log folder and open it. False if none runs.
    fn save_key_record_in_keykind() -> bool {
        // SAFETY: plain FFI calls; the tray window lets exactly this message through
        unsafe {
            let message = RegisterWindowMessageW(w!("KeykindSaveKeyRecord"));
            match FindWindowW(w!("Keykind"), w!("Keykind")) {
                Ok(window) => PostMessageW(Some(window), message, Default::default(), Default::default()).is_ok(),
                Err(_) => false,
            }
        }
    }

    // ─── Component ─────────────────────────────────────────────────────────────

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Page {
        General,
        Layouts,
        Osk,
        Hotkeys,
        Blacklist,
        OneHanded,
        Security,
        Updates,
        About,
    }

    impl Page {
        const ALL: [Page; 9] =
            [Page::General, Page::Layouts, Page::Osk, Page::Hotkeys, Page::Blacklist, Page::OneHanded, Page::Security, Page::Updates, Page::About];

        fn tag(self) -> &'static str {
            match self {
                Page::General => "general",
                Page::Layouts => "layouts",
                Page::Osk => "osk",
                Page::Hotkeys => "hotkeys",
                Page::Blacklist => "blacklist",
                Page::OneHanded => "onehanded",
                Page::Security => "security",
                Page::Updates => "updates",
                Page::About => "about",
            }
        }

        fn title(self) -> Text {
            match self {
                Page::General => Text::NavGeneral,
                Page::Layouts => Text::NavLayouts,
                Page::Osk => Text::NavOsk,
                Page::Hotkeys => Text::NavHotkeys,
                Page::Blacklist => Text::NavBlacklist,
                Page::OneHanded => Text::NavOneHanded,
                Page::Security => Text::NavSecurity,
                Page::Updates => Text::NavUpdates,
                Page::About => Text::NavAbout,
            }
        }

        fn icon(self) -> Symbol {
            match self {
                Page::General => Symbol::Setting,
                Page::Layouts => Symbol::Globe,
                Page::Osk => Symbol::Keyboard,
                Page::Hotkeys => Symbol::Character,
                Page::Blacklist => Symbol::BlockContact,
                Page::OneHanded => Symbol::TouchPointer,
                Page::Security => Symbol::Permissions,
                Page::Updates => Symbol::Download,
                Page::About => Symbol::Help,
            }
        }
    }

    /// The three configurable hotkeys: config.json key and label
    const HOTKEYS: [(&str, Text); 4] = [
        ("/hotkeys/toggleActivation", Text::SettingsHotkeyActivation),
        ("/hotkeys/toggleOSK", Text::SettingsHotkeyOsk),
        ("/hotkeys/toggleOskEvade", Text::SettingsHotkeyOskEvade),
        ("/hotkeys/toggleOneHandedMode", Text::SettingsHotkeyOneHanded),
    ];

    #[derive(Clone)]
    enum Message {
        Navigate(Option<String>),
        /// Set a value in config.json, given as JSON pointer
        Set(&'static str, Value),
        Layout(Option<usize>),
        Hotkey(usize, String),
        BlacklistDraft(String),
        BlacklistAdd,
        BlacklistRemove(usize),
        OpenConfig,
        /// user-layouts.json in an editor
        OpenOwnLayouts,
        /// config.json was edited by hand: read it again here and in Keykind
        ReloadConfig,
        OpenLogFolder,
        SaveKeyRecord,
        OpenWebsite(&'static str),
        /// A button on a layout card: install, remove or add a native driver
        Driver(Action),
        DriversLoaded(Result<Vec<DriverStatus>, String>),
        /// The action's result and the status afterwards
        DriverDone(Action, Result<(), String>, Result<Vec<DriverStatus>, String>),
        CheckForUpdates,
        UpdateChecked(Result<updates::Status, String>),
        InstallUpdate,
        UpdateInstalled(Result<(), String>),
    }

    struct SettingsWindow {
        settings: Result<Settings, String>,
        page: Page,
        /// The last change was refused (invalid) or couldn't be saved
        error: Option<String>,
        /// Result of the last successful change, for the status line
        applied: Option<bool>,
        /// What the user typed in the hotkey fields, possibly not valid yet
        hotkeys: [String; 4],
        hotkey_errors: [Option<String>; 4],
        blacklist_draft: String,
        /// Native layout drivers, from `keykind.exe --driver status`; `None` while loading
        drivers: Option<Result<Vec<DriverStatus>, String>>,
        /// A driver action is running (buttons are disabled meanwhile)
        driver_busy: bool,
        /// After an action: an error, or what to do next
        driver_notice: Option<(InfoBarSeverity, String)>,
        /// What update.json says, refreshed after "Jetzt nachsehen"
        update_status: updates::Status,
        update_busy: bool,
        update_error: Option<String>,
    }

    impl SettingsWindow {
        fn language(&self) -> Language {
            self.settings.as_ref().map_or(Language::default(), Settings::language)
        }

        fn t(&self, id: Text) -> String {
            text(self.language(), id, &[])
        }

        /// Runs a change; if something changed Keykind applies it, on failure the error is shown
        fn change(&mut self, change: impl FnOnce(&mut Settings) -> Result<bool, String>) -> bool {
            let Ok(settings) = &mut self.settings else { return false };
            match change(settings) {
                Ok(changed) => {
                    self.error = None;
                    if changed {
                        self.applied = Some(apply_in_keykind());
                    }
                    true
                }
                Err(e) => {
                    self.error = Some(e);
                    false
                }
            }
        }
    }

    impl Component for SettingsWindow {
        type Input = PathBuf;
        type Message = Message;

        fn create(data_dir: &PathBuf, context: &ComponentContext<Self>) -> Self {
            context.spawn_background(|_| Message::DriversLoaded(drivers::status()));
            let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
            let settings = Settings::load(data_dir, appdata.as_deref());
            let update_status = settings.as_ref().map(|s| updates::load(&update_state(s))).unwrap_or_default();
            let hotkeys = HOTKEYS.map(|(pointer, _)| settings.as_ref().map(|s| s.string(pointer).to_string()).unwrap_or_default());
            SettingsWindow {
                settings,
                // "--page layouts" opens a page directly (the tray could use it, and it makes screenshots easy)
                page: std::env::args()
                    .skip_while(|arg| arg != "--page")
                    .nth(1)
                    .and_then(|tag| Page::ALL.into_iter().find(|page| page.tag() == tag))
                    .unwrap_or(Page::General),
                error: None,
                applied: None,
                hotkeys,
                hotkey_errors: [None, None, None, None],
                blacklist_draft: String::new(),
                drivers: None,
                driver_busy: false,
                driver_notice: None,
                update_status,
                update_busy: false,
                update_error: None,
            }
        }

        fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
            match message {
                Message::Driver(action) => {
                    self.driver_busy = true;
                    self.driver_notice = None;
                    // In the background: Windows may ask for administrator rights meanwhile
                    context.spawn_background(move |_| {
                        let result = drivers::run(action);
                        Message::DriverDone(action, result, drivers::status())
                    });
                }
                Message::DriversLoaded(status) => self.drivers = Some(status),
                Message::CheckForUpdates => {
                    if let Ok(settings) = &self.settings {
                        let (action, state) = (settings.config().update_action.name(), update_state(settings));
                        self.update_busy = true;
                        self.update_error = None;
                        context.spawn_background(move |_| Message::UpdateChecked(updates::check(action, &state)));
                    }
                }
                Message::UpdateChecked(result) => {
                    self.update_busy = false;
                    match result {
                        Ok(status) => self.update_status = status,
                        Err(e) => self.update_error = Some(e),
                    }
                }
                Message::InstallUpdate => {
                    if let Ok(settings) = &self.settings {
                        let state = update_state(settings);
                        self.update_busy = true;
                        context.spawn_background(move |_| Message::UpdateInstalled(updates::install(&state)));
                    }
                }
                Message::UpdateInstalled(result) => {
                    self.update_busy = false;
                    self.update_error = result.err();
                }
                Message::DriverDone(action, result, status) => {
                    self.driver_busy = false;
                    self.drivers = Some(status);
                    self.driver_notice = match (result, action) {
                        (Err(e), _) => Some((InfoBarSeverity::Error, format!("{}: {e}", self.t(Text::DriverFailed)))),
                        (Ok(()), Action::Install(..)) => Some((InfoBarSeverity::Success, self.t(Text::DriverInstalled))),
                        (Ok(()), Action::Remove(_)) => Some((InfoBarSeverity::Success, self.t(Text::DriverRemoved))),
                        (Ok(()), Action::Add(_)) => None,
                    };
                }
                Message::Navigate(tag) => {
                    if let Some(page) = Page::ALL.into_iter().find(|page| Some(page.tag()) == tag.as_deref()) {
                        self.page = page;
                    }
                }
                Message::Set(pointer, value) => {
                    self.change(|s| s.set(pointer, value));
                }
                Message::Layout(Some(index)) => {
                    self.change(|s| s.set_standalone_layout(index));
                }
                Message::Layout(None) => {}
                Message::Hotkey(i, typed) => {
                    // Saved as soon as it's valid; empty means no hotkey
                    let value = if typed.trim().is_empty() { Value::Null } else { Value::String(typed.trim().to_string()) };
                    self.hotkeys[i] = typed;
                    let Ok(settings) = &mut self.settings else { return };
                    match settings.set(HOTKEYS[i].0, value) {
                        Ok(changed) => {
                            self.hotkey_errors[i] = None;
                            if changed {
                                self.applied = Some(apply_in_keykind());
                            }
                        }
                        Err(e) => self.hotkey_errors[i] = Some(e),
                    }
                }
                Message::BlacklistDraft(typed) => self.blacklist_draft = typed,
                Message::BlacklistAdd => {
                    let pattern = self.blacklist_draft.trim().to_string();
                    if !pattern.is_empty() && self.change(|s| s.add_to_blacklist(&pattern)) {
                        self.blacklist_draft.clear();
                    }
                }
                Message::BlacklistRemove(index) => {
                    self.change(|s| s.remove_from_blacklist(index));
                }
                Message::OpenConfig => {
                    if let Ok(settings) = &self.settings {
                        open(settings.path(), true);
                    }
                }
                Message::OpenOwnLayouts => {
                    if let Ok(settings) = &self.settings {
                        open(settings.own_layouts_path(), true);
                    }
                }
                Message::ReloadConfig => {
                    let Some(dir) = self.settings.as_ref().ok().and_then(|s| s.path().parent().map(Path::to_path_buf)) else { return };
                    self.settings = Settings::load(&dir, None);
                    self.hotkeys = HOTKEYS.map(|(pointer, _)| self.settings.as_ref().map(|s| s.string(pointer).to_string()).unwrap_or_default());
                    self.hotkey_errors = [None, None, None, None];
                    if let Err(e) = &self.settings {
                        self.error = Some(e.clone());
                    } else {
                        self.error = None;
                        self.applied = Some(apply_in_keykind());
                    }
                }
                Message::OpenWebsite(url) => open(Path::new(url), false),
                Message::SaveKeyRecord => {
                    save_key_record_in_keykind();
                }
                Message::OpenLogFolder => {
                    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                        let dir = PathBuf::from(local).join(keykind_core::config::APP_DIR).join("logs");
                        let _ = std::fs::create_dir_all(&dir);
                        open(&dir, false);
                    }
                }
            }
        }

        fn view(&self, _data_dir: &PathBuf, context: &mut ViewContext<Self>) -> View {
            context.window_title(self.t(Text::SettingsTitle));
            context.window_visuals(
                WindowVisuals::new()
                    .backdrop(WindowBackdrop::Mica)
                    .theme(WindowTheme::System)
                    .client_size(1080.0, 720.0)
                    .constraints(WindowConstraints { min_width: Some(640.0), min_height: Some(480.0), ..Default::default() }),
            );

            let items: Vec<KeyedView> = Page::ALL
                .into_iter()
                .map(|page| {
                    let item = NavigationViewItem::new().tag(page.tag()).is_selected(page == self.page).slots([
                        SlotView::new(NavigationViewItemSlot::Content, TextBlock::new().text(self.t(page.title()))),
                        SlotView::new(NavigationViewItemSlot::Icon, SymbolIcon::new().symbol(page.icon())),
                    ]);
                    KeyedView::new(page.tag(), item)
                })
                .collect();

            // Always docked on the left like Windows' own Settings app, so the pane never covers the page
            NavigationView::new()
                .pane_display_mode(NavigationViewPaneDisplayMode::Left)
                .is_pane_open(true)
                .is_pane_toggle_button_visible(false)
                .is_settings_visible(false)
                .is_back_button_visible(NavigationViewBackButtonVisible::Collapsed)
                .open_pane_length(260.0)
                .on_selected_tag_changed(context.callback(Message::Navigate))
                .slots([
                    SlotView::collection(NavigationViewSlot::MenuItems, items),
                    SlotView::new(NavigationViewSlot::Content, self.page_view(context)),
                ])
        }
    }

    // ─── Pages ─────────────────────────────────────────────────────────────────

    type Rows = Vec<(String, View)>;

    impl SettingsWindow {
        fn page_view(&self, context: &mut ViewContext<Self>) -> View {
            // Stable keys, so rows keep their identity when a message appears above them
            let mut rows: Rows = vec![("title".into(), TextBlock::new().text(self.t(self.page.title())).font_size(28.0).font_weight(FontWeight::SEMI_BOLD).into())];
            match &self.settings {
                Err(e) => rows.push(("error".into(), info_bar(&self.t(Text::SettingsLoadFailed), e, InfoBarSeverity::Error))),
                Ok(settings) => {
                    if let Some(e) = &self.error {
                        rows.push(("error".into(), info_bar(&self.t(Text::SettingsRefused), e, InfoBarSeverity::Error)));
                    }
                    rows.extend(match self.page {
                        Page::General => self.general(settings, context),
                        Page::Layouts => self.layouts(settings, context),
                        Page::Osk => self.osk(settings, context),
                        Page::Hotkeys => self.hotkey_page(context),
                        Page::Blacklist => self.blacklist(settings, context),
                        Page::OneHanded => self.one_handed(context),
                        Page::Security => self.security(settings, context),
                        Page::Updates => self.updates(settings, context),
                        Page::About => self.about(context),
                    });
                    if let Some(applied) = self.applied {
                        let path = settings.path().display().to_string();
                        let status = text(self.language(), if applied { Text::SettingsApplied } else { Text::SettingsSavedNotRunning }, &[&path]);
                        rows.push(("status".into(), note(&status).margin(Thickness::from(4.0)).into()));
                    }
                }
            }
            ScrollView::new().content(StackPanel::new().spacing(6.0).margin(Thickness::from(28.0)).max_width(900.0).keyed_children(rows))
        }

        fn general(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let config = settings.config();
            let mode = RadioButtons::new()
                .items_source([self.t(Text::SettingsModeStandalone), self.t(Text::SettingsModeExtension)])
                .selected_index(if config.standalone_mode { 0 } else { 1 })
                .on_selection_changed(context.callback(|i: Option<usize>| Message::Set("/standaloneMode", Value::Bool(i == Some(0)))));
            let layout = ComboBox::new()
                .items_source(settings.layouts.iter().map(|layout| layout.name.clone()).collect::<Vec<_>>())
                .selected_index(settings.standalone_layout())
                .is_enabled(config.standalone_mode)
                .on_selection_changed(context.callback(Message::Layout));
            let language = choice(
                context,
                "/language",
                &[("german", "Deutsch".to_string()), ("english", "English".to_string())],
                settings.string("/language"),
            );
            vec![
                ("mode".into(), card(StackPanel::new().spacing(8.0).children((TextBlock::new().text(self.t(Text::SettingsMode)).font_weight(FontWeight::SEMI_BOLD), mode)))),
                ("layout".into(), setting_row(&self.t(Text::SettingsLayout), &self.t(Text::SettingsLayoutNote), layout)),
                ("language".into(), setting_row(&self.t(Text::SettingsLanguage), &self.t(Text::SettingsLanguageNote), language)),
                ("mod4".into(), self.toggle(context, settings, "/enableMod4Lock", Text::SettingsMod4Lock, Text::SettingsMod4LockNote)),
                ("numlock".into(), self.toggle(context, settings, "/autoNumlock", Text::SettingsAutoNumlock, Text::SettingsAutoNumlockNote)),
                ("filter".into(), self.toggle(context, settings, "/filterNeoModifiers", Text::SettingsFilterNeo, Text::SettingsFilterNeoNote)),
            ]
        }

        /// The layouts, each with its native driver's checks (approved design: driver management on this page)
        fn layouts(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let mut rows: Rows = vec![
                ("intro".into(), note(&self.t(Text::SettingsLayoutsIntro)).into()),
                ("driverintro".into(), note(&self.t(Text::DriverIntro)).into()),
            ];
            if let Some(error) = &settings.own_error {
                rows.push(("ownerror".into(), info_bar("", &text(self.language(), Text::OwnLayoutsBroken, &[error]), InfoBarSeverity::Warning)));
                rows.push((
                    "ownerroropen".into(),
                    HyperlinkButton::new().on_click(context.message(Message::OpenOwnLayouts)).content(self.t(Text::OwnLayoutsOpenFile)),
                ));
            }
            if let Some((severity, message)) = &self.driver_notice {
                rows.push(("drivernotice".into(), info_bar("", message, *severity)));
            }
            if let Some(Err(e)) = &self.drivers {
                rows.push(("driverstatus".into(), info_bar(&self.t(Text::DriverUnknown), e, InfoBarSeverity::Warning)));
            }
            let current = settings.standalone_layout();
            for (i, layout) in settings.layouts.iter().enumerate() {
                let status = layout.dll_name.as_deref().and_then(|dll| self.driver_status(dll));
                rows.push((format!("layout-{}", layout.name), self.layout_card(layout, current == Some(i), status, context)));
            }
            rows
        }

        /// Variant B of the approved design: how often to look, what to do with a new version, and the status
        fn updates(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let config = settings.config();
            let check = choice(
                context,
                "/updates/check",
                &[
                    ("never", self.t(Text::SettingsCheckNever)),
                    ("daily", self.t(Text::SettingsCheckDaily)),
                    ("weekly", self.t(Text::SettingsCheckWeekly)),
                    ("monthly", self.t(Text::SettingsCheckMonthly)),
                ],
                config.update_check.name(),
            );
            let action = choice(
                context,
                "/updates/action",
                &[
                    ("notify", self.t(Text::SettingsActionNotify)),
                    ("download", self.t(Text::SettingsActionDownload)),
                    ("installAtNextStart", self.t(Text::SettingsActionNextStart)),
                    ("installNow", self.t(Text::SettingsActionNow)),
                ],
                config.update_action.name(),
            );
            let mut rows: Rows = vec![
                ("check".into(), setting_row(&self.t(Text::SettingsUpdateCheck), &self.t(Text::SettingsUpdateCheckNote), check)),
                ("action".into(), setting_row(&self.t(Text::SettingsUpdateAction), &self.t(Text::SettingsUpdateActionNote), action)),
            ];
            if let Some(e) = &self.update_error {
                rows.push(("updateerror".into(), info_bar(&self.t(Text::DriverFailed), e, InfoBarSeverity::Error)));
            }
            // "Du hast die neueste Version (1.0.0) · zuletzt nachgesehen vor 2 Stunden", or what's new
            let version = option_env!("KEYKIND_VERSION").and_then(keykind_core::update::Version::parse);
            let status = &self.update_status;
            let headline = match (&status.available, version) {
                (_, None) => self.t(Text::UpdateDevelopment),
                (Some((newer, _)), _) => text(self.language(), Text::UpdateAvailable, &[newer]),
                (None, _) if status.no_release => self.t(Text::UpdateNoRelease),
                (None, Some(version)) => text(self.language(), Text::UpdateLatest, &[&version]),
            };
            let checked = match status.last_check {
                Some(when) => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    text(self.language(), Text::UpdateLastCheck, &[&(now.saturating_sub(when) / 3600)])
                }
                None => self.t(Text::UpdateNeverChecked),
            };
            let line = note(&format!("{headline} · {checked}")).grid_column(0).vertical_alignment(VerticalAlignment::Center);
            let button = if status.available.as_ref().is_some_and(|(_, downloaded)| *downloaded) {
                Button::new().style(ButtonStyle::Accent).is_enabled(!self.update_busy).on_click(context.message(Message::InstallUpdate)).content(self.t(Text::UpdateInstallNow))
            } else {
                let label = if self.update_busy { Text::SettingsChecking } else { Text::SettingsCheckNow };
                Button::new().is_enabled(!self.update_busy && version.is_some()).on_click(context.message(Message::CheckForUpdates)).content(self.t(label))
            };
            let button = Border::new().grid_column(1).content(button);
            rows.push(("status".into(), Grid::new().columns([GridLength::STAR, GridLength::Auto]).column_spacing(16.0).margin(Thickness::from(4.0)).children((line, button))));
            rows
        }

        fn driver_status(&self, file: &str) -> Option<&DriverStatus> {
            self.drivers.as_ref()?.as_ref().ok()?.iter().find(|status| status.spec.file.eq_ignore_ascii_case(file))
        }

        fn layout_card(&self, layout: &LayoutInfo, current: bool, status: Option<&DriverStatus>, context: &mut ViewContext<Self>) -> View {
            let mut name = layout.name.clone();
            if layout.own {
                name = format!("{name} · {}", self.t(Text::LayoutOwn));
            }
            if current {
                name = format!("{name} · {}", self.t(Text::DriverCurrent));
            }
            let detail = match &layout.dll_name {
                Some(file) => text(self.language(), Text::DriverFile, &[file]),
                None => self.t(Text::DriverNoneAvailable),
            };
            let labels = StackPanel::new().spacing(2.0).grid_column(0).children((TextBlock::new().text(name).font_weight(FontWeight::SEMI_BOLD), note(&detail)));
            let Some(status) = status else {
                // No driver for this layout, or the status isn't known (yet)
                let state = if layout.dll_name.is_none() { chip(Mark::Off, &self.t(Text::DriverStateUnavailable)) } else { chip(Mark::Off, "…") };
                let state = Border::new().grid_column(1).vertical_alignment(VerticalAlignment::Center).content(state);
                return card(Grid::new().columns([GridLength::STAR, GridLength::Auto]).column_spacing(16.0).children((labels, state)));
            };
            let file = status.spec.file;
            let card_state = CardState::of(status);
            let (mark, state_text) = match card_state {
                CardState::NotInstalled => (Mark::Off, Text::DriverStateNone),
                CardState::Leftover => (Mark::Warn, Text::DriverStateLeftover),
                CardState::Other => (Mark::Warn, Text::DriverStateOther),
                CardState::Problem => (Mark::Bad, Text::DriverStateProblem),
                CardState::Installed => (Mark::Ok, Text::DriverStateInstalled),
                CardState::Active => (Mark::Ok, Text::DriverStateActive),
            };
            let button = |label: Text, action: Action, accent: bool| {
                let button = Button::new().is_enabled(!self.driver_busy).on_click(context.message(Message::Driver(action)));
                let button = if accent { button.style(ButtonStyle::Accent) } else { button };
                button.content(self.t(label))
            };
            let action = match card_state {
                CardState::NotInstalled | CardState::Leftover => Some(button(Text::DriverInstall, Action::Install(file, false), true)),
                CardState::Other => Some(button(Text::DriverReplace, Action::Install(file, true), false)),
                _ if status.installed_by_keykind => Some(button(Text::DriverRemove, Action::Remove(file), false)),
                _ => None,
            };
            let right = StackPanel::new().orientation(Orientation::Horizontal).spacing(12.0).grid_column(1).vertical_alignment(VerticalAlignment::Center);
            let right = match action {
                Some(action) => right.children((chip(mark, &self.t(state_text)), action)),
                None => right.children((chip(mark, &self.t(state_text)),)),
            };
            let header = Grid::new().columns([GridLength::STAR, GridLength::Auto]).column_spacing(16.0).children((labels, right));
            if card_state == CardState::NotInstalled {
                return card(header);
            }

            // The four checks; a fix button only where a check fails, saying what it does
            let files = match (status.file64, status.file32) {
                (FileState::Missing, _) => (Mark::Bad, self.t(Text::DriverFilesMissing), Some((Text::DriverFixFiles, Action::Install(file, false)))),
                (_, FileState::Missing) => (Mark::Bad, self.t(Text::DriverFilesMissing32), Some((Text::DriverFixFiles, Action::Install(file, false)))),
                (FileState::Ours, FileState::Ours) => (Mark::Ok, self.t(Text::DriverFilesOk), None),
                // Keykind installed them, but from another build: an update brings the current ones
                _ if status.installed_by_keykind => (Mark::Warn, self.t(Text::DriverFilesOlder), Some((Text::DriverUpdateFiles, Action::Install(file, false)))),
                _ => (Mark::Warn, self.t(Text::DriverFilesOther), None),
            };
            let registered = if status.registered {
                (Mark::Ok, text(self.language(), Text::DriverRegisteredAs, &[&status.spec.text]), None)
            } else {
                (Mark::Bad, self.t(Text::DriverNotRegistered), Some((Text::DriverFixRegister, Action::Install(file, false))))
            };
            let in_list = match (status.in_list, status.registered) {
                (true, _) => (Mark::Ok, self.t(Text::DriverInList), None),
                (false, true) => (Mark::Warn, self.t(Text::DriverNotInList), Some((Text::DriverFixList, Action::Add(file)))),
                (false, false) => (Mark::Off, self.t(Text::DriverNotInList), None),
            };
            let active = if status.active { (Mark::Ok, self.t(Text::DriverActive), None) } else { (Mark::Off, self.t(Text::DriverNotActive), None) };
            let checks = [(Text::DriverCheckFiles, files), (Text::DriverCheckRegistered, registered), (Text::DriverCheckList, in_list), (Text::DriverCheckActive, active)];
            let cells: Vec<View> = checks
                .into_iter()
                .enumerate()
                .map(|(column, (title, (mark, detail, fix)))| {
                    let top = StackPanel::new().orientation(Orientation::Horizontal).spacing(6.0).children((mark.symbol(), TextBlock::new().text(self.t(title)).font_size(12.0)));
                    let cell = StackPanel::new().spacing(4.0).grid_column(column as i32);
                    // Fixes only for drivers Keykind installed; otherwise the card's own button is the way forward
                    let fix = fix.filter(|_| card_state == CardState::Problem);
                    match fix {
                        Some((label, action)) => cell.children((top, note(&detail), button(label, action, mark == Mark::Bad))),
                        None => cell.children((top, note(&detail))),
                    }
                })
                .collect();
            let cells: [View; 4] = cells.try_into().unwrap_or_else(|_| unreachable!("four checks"));
            let matrix = Grid::new().columns([GridLength::STAR, GridLength::STAR, GridLength::STAR, GridLength::STAR]).column_spacing(12.0).children(cells);
            card(StackPanel::new().spacing(12.0).children((header, matrix)))
        }

        fn osk(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let options = &settings.config().osk.options;
            let appearance = choice(
                context,
                "/osk/appearance",
                &[
                    ("system", self.t(Text::SettingsAppearanceSystem)),
                    ("light", self.t(Text::SettingsAppearanceLight)),
                    ("dark", self.t(Text::SettingsAppearanceDark)),
                ],
                match settings.string("/osk/appearance") {
                    "" => "system",
                    other => other,
                },
            );
            // The D version knows only these theme names: the coloured ones mean finger zones
            let zones = ToggleSwitch::new().is_on(options.finger_zones).on_toggled(
                context.callback(|on: bool| Message::Set("/osk/theme", Value::String(if on { "ColorClassic" } else { "Grey" }.into()))),
            );
            let mark = choice(
                context,
                "/osk/homeMark",
                &[
                    ("nub", self.t(Text::SettingsHomeMarkNub)),
                    ("bar", self.t(Text::SettingsHomeMarkBar)),
                    ("ring", self.t(Text::SettingsHomeMarkRing)),
                    ("underline", self.t(Text::SettingsHomeMarkUnderline)),
                ],
                match settings.string("/osk/homeMark") {
                    "" => "nub",
                    other => other,
                },
            );
            let shape = choice(
                context,
                "/osk/layout",
                &[("iso", self.t(Text::SettingsShapeIso)), ("ansi", self.t(Text::SettingsShapeAnsi))],
                if options.iso { "iso" } else { "ansi" },
            );
            let names = choice(
                context,
                "/osk/modifierNames",
                &[("standard", self.t(Text::SettingsModifierNamesStandard)), ("three", self.t(Text::SettingsModifierNamesThree))],
                if options.three_modifier_names { "three" } else { "standard" },
            );
            // Percent on the slider, a fraction in config.json
            let opacity = Slider::new()
                .minimum(f64::from(keykind_core::config::MIN_OSK_OPACITY) * 100.0)
                .maximum(100.0)
                .step_frequency(5.0)
                .value((f64::from(settings.config().osk.opacity) * 100.0).round())
                .width(200.0)
                .on_value_changed(context.callback(|percent: f64| Message::Set("/osk/opacity", Value::from((percent / 5.0).round() * 5.0 / 100.0))));
            vec![
                ("appearance".into(), setting_row(&self.t(Text::SettingsAppearance), "", appearance)),
                ("zones".into(), setting_row(&self.t(Text::SettingsFingerZones), &self.t(Text::SettingsFingerZonesNote), zones)),
                ("mark".into(), setting_row(&self.t(Text::SettingsHomeMark), &self.t(Text::SettingsHomeMarkNote), mark)),
                ("numpad".into(), self.toggle(context, settings, "/osk/numpad", Text::SettingsNumpad, Text::SettingsNumpad)),
                ("numberrow".into(), self.toggle(context, settings, "/osk/numberRow", Text::SettingsNumberRow, Text::SettingsNumberRow)),
                ("shape".into(), setting_row(&self.t(Text::SettingsKeyboardShape), "", shape)),
                ("ortho".into(), self.toggle(context, settings, "/osk/ortholinear", Text::SettingsOrtholinear, Text::SettingsOrtholinearNote)),
                ("opacity".into(), setting_row(&self.t(Text::SettingsOskOpacity), &self.t(Text::SettingsOskOpacityNote), opacity)),
                ("names".into(), setting_row(&self.t(Text::SettingsModifierNames), "", names)),
            ]
        }

        fn hotkey_page(&self, context: &mut ViewContext<Self>) -> Rows {
            let mut rows: Rows = vec![("intro".into(), note(&self.t(Text::SettingsHotkeysIntro)).into())];
            for (i, (_, label)) in HOTKEYS.iter().enumerate() {
                let field = TextBox::new()
                    .text(self.hotkeys[i].clone())
                    .placeholder_text("Ctrl+Alt+F12")
                    .width(220.0)
                    .on_text_changed(context.callback(move |typed: String| Message::Hotkey(i, typed)));
                let detail = self.hotkey_errors[i].clone().unwrap_or_default();
                rows.push((format!("hotkey-{i}"), setting_row(&self.t(*label), &detail, field)));
            }
            rows
        }

        fn blacklist(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let mut rows: Rows = vec![("intro".into(), note(&self.t(Text::SettingsBlacklistIntro)).into())];
            let entries = settings.blacklist();
            if entries.is_empty() {
                rows.push(("empty".into(), card(TextBlock::new().text(self.t(Text::SettingsBlacklistEmpty)))));
            }
            for (i, pattern) in entries.iter().enumerate() {
                let remove = Button::new().on_click(context.message(Message::BlacklistRemove(i))).content(self.t(Text::SettingsBlacklistRemove));
                rows.push((format!("entry-{i}-{pattern}"), setting_row(pattern, "", remove)));
            }
            let field = TextBox::new()
                .text(self.blacklist_draft.clone())
                .placeholder_text(self.t(Text::SettingsBlacklistPlaceholder))
                .width(320.0)
                .on_text_changed(context.callback(Message::BlacklistDraft));
            let add = Button::new().on_click(context.message(Message::BlacklistAdd)).content(self.t(Text::SettingsBlacklistAdd));
            rows.push(("add".into(), card(StackPanel::new().orientation(Orientation::Horizontal).spacing(8.0).children((field, add)))));
            rows
        }

        fn one_handed(&self, context: &mut ViewContext<Self>) -> Rows {
            vec![
                ("intro".into(), card(note(&self.t(Text::SettingsOneHandedIntro)))),
                ("config".into(), HyperlinkButton::new().on_click(context.message(Message::OpenConfig)).content(self.t(Text::SettingsOpenConfig))),
            ]
        }

        fn security(&self, settings: &Settings, context: &mut ViewContext<Self>) -> Rows {
            let days = NumberBox::new()
                .minimum(1.0)
                .maximum(365.0)
                .value(f64::from(settings.config().debug_log_retention_days))
                .width(120.0)
                .on_value_changed(context.callback(|days: Option<f64>| match days {
                    Some(days) if days.is_finite() => Message::Set("/debugLogRetentionDays", Value::from(days.round().clamp(1.0, 365.0) as u64)),
                    _ => Message::Navigate(None),
                }));
            vec![
                (
                    "renderer".into(),
                    setting_row(
                        &self.t(Text::SettingsGpuRender),
                        &self.t(Text::SettingsGpuRenderNote),
                        ToggleSwitch::new().is_on(settings.string("/renderer").eq_ignore_ascii_case("hardware")).on_toggled(context.callback(|on: bool| {
                            Message::Set("/renderer", Value::String(if on { "hardware" } else { "software" }.into()))
                        })),
                    ),
                ),
                ("warn".into(), self.toggle(context, settings, "/warnUnprotectedInstallation", Text::SettingsWarnUnprotected, Text::SettingsWarnUnprotectedNote)),
                ("days".into(), setting_row(&self.t(Text::SettingsLogRetention), &self.t(Text::SettingsLogRetentionNote), days)),
                ("logs".into(), HyperlinkButton::new().on_click(context.message(Message::OpenLogFolder)).content(self.t(Text::SettingsOpenLogFolder))),
                (
                    "record".into(),
                    setting_row(
                        &self.t(Text::SettingsKeyRecord),
                        &self.t(Text::SettingsKeyRecordNote),
                        Button::new().on_click(context.message(Message::SaveKeyRecord)).content(self.t(Text::SettingsKeyRecordSave)),
                    ),
                ),
            ]
        }

        fn about(&self, context: &mut ViewContext<Self>) -> Rows {
            let version = match option_env!("KEYKIND_VERSION") {
                Some(version) if !version.is_empty() => text(self.language(), Text::SettingsVersion, &[&version]),
                _ => self.t(Text::MenuDevelopmentVersion),
            };
            vec![
                ("version".into(), card(StackPanel::new().spacing(4.0).children((TextBlock::new().text(version).font_weight(FontWeight::SEMI_BOLD), note(&self.t(Text::SettingsLicense)))))),
                ("source".into(), HyperlinkButton::new().on_click(context.message(Message::OpenWebsite(SOURCE_URL))).content(self.t(Text::SettingsSource))),
                ("neo".into(), HyperlinkButton::new().on_click(context.message(Message::OpenWebsite(NEO_URL))).content(self.t(Text::SettingsNeoWebsite))),
                ("config".into(), HyperlinkButton::new().on_click(context.message(Message::OpenConfig)).content(self.t(Text::SettingsOpenConfig))),
                ("reload".into(), HyperlinkButton::new().on_click(context.message(Message::ReloadConfig)).content(self.t(Text::SettingsReload))),
            ]
        }

        fn toggle(&self, context: &mut ViewContext<Self>, settings: &Settings, pointer: &'static str, title: Text, detail: Text) -> View {
            let toggle = ToggleSwitch::new().is_on(settings.flag(pointer)).on_toggled(context.callback(move |on: bool| Message::Set(pointer, Value::Bool(on))));
            let detail = if detail == title { String::new() } else { self.t(detail) };
            setting_row(&self.t(title), &detail, toggle)
        }
    }

    /// update.json, next to config.json
    fn update_state(settings: &Settings) -> PathBuf {
        settings.path().with_file_name("update.json")
    }

    /// A combo box whose choices are JSON strings for one setting
    fn choice(context: &mut ViewContext<SettingsWindow>, pointer: &'static str, choices: &[(&'static str, String)], current: &str) -> ComboBox {
        let values: Vec<&'static str> = choices.iter().map(|(value, _)| *value).collect();
        ComboBox::new()
            .items_source(choices.iter().map(|(_, label)| label.clone()).collect::<Vec<_>>())
            .selected_index(values.iter().position(|value| value.eq_ignore_ascii_case(current)))
            .on_selection_changed(context.callback(move |i: Option<usize>| match i.and_then(|i| values.get(i)) {
                Some(value) => Message::Set(pointer, Value::String((*value).to_string())),
                None => Message::Navigate(None),
            }))
    }

    pub(crate) fn note(text: &str) -> TextBlock {
        TextBlock::new().text(text).font_size(12.0).text_wrapping(TextWrapping::Wrap)
    }

    /// One card: title and note on the left, the control on the right
    fn setting_row(title: &str, detail: &str, control: impl Into<View>) -> View {
        let labels = StackPanel::new().spacing(2.0).grid_column(0).vertical_alignment(VerticalAlignment::Center);
        let labels = if detail.is_empty() { labels.children((TextBlock::new().text(title),)) } else { labels.children((TextBlock::new().text(title), note(detail))) };
        let control = Border::new().grid_column(1).vertical_alignment(VerticalAlignment::Center).content(control.into());
        card(Grid::new().columns([GridLength::STAR, GridLength::Auto]).column_spacing(16.0).children((labels, control)))
    }

    /// How a layout card looks, from its driver's status
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum CardState {
        NotInstalled,
        /// Files of a removal by hand, no registered layout
        Leftover,
        /// Installed by someone else (by hand, the Neo installer)
        Other,
        Problem,
        Installed,
        Active,
    }

    impl CardState {
        fn of(status: &DriverStatus) -> CardState {
            let by_someone_else = !status.installed_by_keykind && status.file64 == FileState::Other;
            if !status.installed() {
                CardState::NotInstalled
            } else if by_someone_else && !status.registered {
                CardState::Leftover
            } else if by_someone_else {
                CardState::Other
            } else if status.file64 == FileState::Missing || status.file32 == FileState::Missing || !status.registered || !status.in_list {
                CardState::Problem
            } else if status.active {
                CardState::Active
            } else {
                CardState::Installed
            }
        }
    }

    /// A check's result: a coloured sign in front of its title. Errors use WinUI's critical colour. WinUI's success and
    /// caution colours aren't reachable through windows-reactor yet (its `ThemeBrush` has neither), so ok and warning
    /// use Keykind's own green and amber, and the theme's text colour in high contrast, where Windows sets the colours.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Mark {
        Ok,
        Warn,
        Bad,
        Off,
    }

    impl Mark {
        fn symbol(self) -> TextBlock {
            let own = |color: Color| -> Brush { if high_contrast() { ThemeBrush::PrimaryText.into() } else { color.into() } };
            let (sign, brush): (&str, Brush) = match self {
                Mark::Ok => ("✓", own(oklch(0.58, 0.14, 150.0))),
                Mark::Warn => ("!", own(oklch(0.70, 0.15, 75.0))),
                Mark::Bad => ("!", ThemeBrush::SystemCritical.into()),
                Mark::Off => ("–", ThemeBrush::PrimaryText.into()),
            };
            TextBlock::new().text(sign).font_weight(FontWeight::BOLD).foreground(brush)
        }
    }

    /// A status with its sign, e.g. "✓ Treiber aktiv"
    pub(crate) fn chip(mark: Mark, label: &str) -> View {
        StackPanel::new().orientation(Orientation::Horizontal).spacing(6.0).vertical_alignment(VerticalAlignment::Center).children((mark.symbol(), TextBlock::new().text(label).font_size(12.0)))
    }

    /// Whether a high contrast theme is on
    fn high_contrast() -> bool {
        let mut settings = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        // SAFETY: a correctly sized HIGHCONTRASTW
        let read = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, settings.cbSize, Some(std::ptr::from_mut(&mut settings).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        read.is_ok() && settings.dwFlags.contains(HCF_HIGHCONTRASTON)
    }

    /// Colours are defined in OKLCH, like everywhere in Keykind
    fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color {
        let c = keykind_core::osk::Rgba::oklch(lightness, chroma, hue);
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color::rgb(byte(c.r), byte(c.g), byte(c.b))
    }

    pub(crate) fn card(content: impl Into<View>) -> View {
        Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(1.0)
            .corner_radius(6.0)
            .padding(Thickness::from(16.0))
            .content(content.into())
    }

    pub(crate) fn info_bar(title: &str, message: &str, severity: InfoBarSeverity) -> View {
        InfoBar::new().title(title).message(message).severity(severity).is_open(true).is_closable(false).into()
    }
}
