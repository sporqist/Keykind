//! ReNeo's settings window: native WinUI 3 through windows-reactor.
//!
//! A separate program that the tray starts on demand, so the key handling process never loads the WinUI runtime.
//! Every change is checked with ReNeo's own rules, saved to config.json and applied by the running ReNeo right away.
//! Texts come from the Fluent files in `locales/`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;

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

    use reneo_core::localization::{text, Language, Text};
    use serde_json::Value;
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, MessageBoxW, PostMessageW, RegisterWindowMessageW, MB_ICONWARNING, MB_OK, SW_SHOWNORMAL,
    };
    use windows_reactor::*;

    use crate::model::Settings;

    const SOURCE_URL: &str = "https://github.com/sporqist/ReNeo";
    const NEO_URL: &str = "https://neo-layout.org";

    pub fn run() {
        let data_dir = match data_dir() {
            Ok(dir) => dir,
            Err(e) => return message_box(Language::default(), &e),
        };
        if let Err(e) = App::run_component::<SettingsWindow>(data_dir.clone()) {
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

    /// Asks a running ReNeo to apply the saved settings. False if none runs.
    fn apply_in_reneo() -> bool {
        // SAFETY: plain FFI calls; the tray window lets exactly this message through
        unsafe {
            let message = RegisterWindowMessageW(w!("ReNeoReloadSettings"));
            match FindWindowW(w!("ReNeo"), w!("ReNeo")) {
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
        About,
    }

    impl Page {
        const ALL: [Page; 8] =
            [Page::General, Page::Layouts, Page::Osk, Page::Hotkeys, Page::Blacklist, Page::OneHanded, Page::Security, Page::About];

        fn tag(self) -> &'static str {
            match self {
                Page::General => "general",
                Page::Layouts => "layouts",
                Page::Osk => "osk",
                Page::Hotkeys => "hotkeys",
                Page::Blacklist => "blacklist",
                Page::OneHanded => "onehanded",
                Page::Security => "security",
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
        OpenLogFolder,
        OpenWebsite(&'static str),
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
    }

    impl SettingsWindow {
        fn language(&self) -> Language {
            self.settings.as_ref().map_or(Language::default(), Settings::language)
        }

        fn t(&self, id: Text) -> String {
            text(self.language(), id, &[])
        }

        /// Runs a change; if something changed ReNeo applies it, on failure the error is shown
        fn change(&mut self, change: impl FnOnce(&mut Settings) -> Result<bool, String>) -> bool {
            let Ok(settings) = &mut self.settings else { return false };
            match change(settings) {
                Ok(changed) => {
                    self.error = None;
                    if changed {
                        self.applied = Some(apply_in_reneo());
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

        fn create(data_dir: &PathBuf, _context: &ComponentContext<Self>) -> Self {
            let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
            let settings = Settings::load(data_dir, appdata.as_deref());
            let hotkeys = HOTKEYS.map(|(pointer, _)| settings.as_ref().map(|s| s.string(pointer).to_string()).unwrap_or_default());
            SettingsWindow {
                settings,
                page: Page::General,
                error: None,
                applied: None,
                hotkeys,
                hotkey_errors: [None, None, None, None],
                blacklist_draft: String::new(),
            }
        }

        fn update(&mut self, message: Message, _context: &ComponentContext<Self>) {
            match message {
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
                                self.applied = Some(apply_in_reneo());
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
                Message::OpenWebsite(url) => open(Path::new(url), false),
                Message::OpenLogFolder => {
                    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                        let dir = PathBuf::from(local).join("ReNeo").join("logs");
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
                        Page::Layouts => self.layouts(settings),
                        Page::Osk => self.osk(settings, context),
                        Page::Hotkeys => self.hotkey_page(context),
                        Page::Blacklist => self.blacklist(settings, context),
                        Page::OneHanded => self.one_handed(context),
                        Page::Security => self.security(settings, context),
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
                ("darkmenus".into(), self.toggle(context, settings, "/darkMenus", Text::SettingsDarkMenus, Text::SettingsDarkMenusNote)),
            ]
        }

        fn layouts(&self, settings: &Settings) -> Rows {
            let mut rows: Rows = vec![("intro".into(), note(&self.t(Text::SettingsLayoutsIntro)).into())];
            for layout in &settings.layouts {
                let detail = match &layout.dll_name {
                    Some(driver) => text(self.language(), Text::SettingsLayoutDriver, &[driver]),
                    None => self.t(Text::SettingsLayoutNoDriver),
                };
                let labels = StackPanel::new().spacing(2.0).children((TextBlock::new().text(layout.name.clone()), note(&detail)));
                rows.push((format!("layout-{}", layout.name), card(labels)));
            }
            rows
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
            vec![
                ("appearance".into(), setting_row(&self.t(Text::SettingsAppearance), "", appearance)),
                ("zones".into(), setting_row(&self.t(Text::SettingsFingerZones), &self.t(Text::SettingsFingerZonesNote), zones)),
                ("mark".into(), setting_row(&self.t(Text::SettingsHomeMark), &self.t(Text::SettingsHomeMarkNote), mark)),
                ("numpad".into(), self.toggle(context, settings, "/osk/numpad", Text::SettingsNumpad, Text::SettingsNumpad)),
                ("numberrow".into(), self.toggle(context, settings, "/osk/numberRow", Text::SettingsNumberRow, Text::SettingsNumberRow)),
                ("shape".into(), setting_row(&self.t(Text::SettingsKeyboardShape), "", shape)),
                ("ortho".into(), self.toggle(context, settings, "/osk/ortholinear", Text::SettingsOrtholinear, Text::SettingsOrtholinearNote)),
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
                ("warn".into(), self.toggle(context, settings, "/warnUnprotectedInstallation", Text::SettingsWarnUnprotected, Text::SettingsWarnUnprotectedNote)),
                ("days".into(), setting_row(&self.t(Text::SettingsLogRetention), &self.t(Text::SettingsLogRetentionNote), days)),
                ("logs".into(), HyperlinkButton::new().on_click(context.message(Message::OpenLogFolder)).content(self.t(Text::SettingsOpenLogFolder))),
            ]
        }

        fn about(&self, context: &mut ViewContext<Self>) -> Rows {
            let version = match option_env!("RENEO_VERSION") {
                Some(version) if !version.is_empty() => text(self.language(), Text::SettingsVersion, &[&version]),
                _ => self.t(Text::MenuDevelopmentVersion),
            };
            vec![
                ("version".into(), card(StackPanel::new().spacing(4.0).children((TextBlock::new().text(version).font_weight(FontWeight::SEMI_BOLD), note(&self.t(Text::SettingsLicense)))))),
                ("source".into(), HyperlinkButton::new().on_click(context.message(Message::OpenWebsite(SOURCE_URL))).content(self.t(Text::SettingsSource))),
                ("neo".into(), HyperlinkButton::new().on_click(context.message(Message::OpenWebsite(NEO_URL))).content(self.t(Text::SettingsNeoWebsite))),
                ("config".into(), HyperlinkButton::new().on_click(context.message(Message::OpenConfig)).content(self.t(Text::SettingsOpenConfig))),
            ]
        }

        fn toggle(&self, context: &mut ViewContext<Self>, settings: &Settings, pointer: &'static str, title: Text, detail: Text) -> View {
            let toggle = ToggleSwitch::new().is_on(settings.flag(pointer)).on_toggled(context.callback(move |on: bool| Message::Set(pointer, Value::Bool(on))));
            let detail = if detail == title { String::new() } else { self.t(detail) };
            setting_row(&self.t(title), &detail, toggle)
        }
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

    fn note(text: &str) -> TextBlock {
        TextBlock::new().text(text).font_size(12.0).text_wrapping(TextWrapping::Wrap)
    }

    /// One card: title and note on the left, the control on the right
    fn setting_row(title: &str, detail: &str, control: impl Into<View>) -> View {
        let labels = StackPanel::new().spacing(2.0).grid_column(0).vertical_alignment(VerticalAlignment::Center);
        let labels = if detail.is_empty() { labels.children((TextBlock::new().text(title),)) } else { labels.children((TextBlock::new().text(title), note(detail))) };
        let control = Border::new().grid_column(1).vertical_alignment(VerticalAlignment::Center).content(control.into());
        card(Grid::new().columns([GridLength::STAR, GridLength::Auto]).column_spacing(16.0).children((labels, control)))
    }

    fn card(content: impl Into<View>) -> View {
        Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(1.0)
            .corner_radius(6.0)
            .padding(Thickness::from(16.0))
            .content(content.into())
    }

    fn info_bar(title: &str, message: &str, severity: InfoBarSeverity) -> View {
        InfoBar::new().title(title).message(message).severity(severity).is_open(true).is_closable(false).into()
    }
}
