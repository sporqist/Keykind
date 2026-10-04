//! ReNeo's settings window: native WinUI 3 through windows-reactor.
//!
//! A separate program that the tray starts on demand, so the key handling process never loads the WinUI runtime.
//! Prototype for ui/02 (see docs/plans/rust-port.md): the "General" page of the approved design, with Mica and the
//! light or dark Windows theme. Changes are saved to config.json right away.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;

#[cfg(not(windows))]
fn main() {
    eprintln!("This settings window is for Windows, macOS gets its own");
}

#[cfg(windows)]
fn main() {
    if let Err(e) = window::run() {
        eprintln!("ReNeo settings: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod window {
    use std::path::{Path, PathBuf};

    use windows_reactor::*;

    use crate::model::Settings;

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        App::run_component::<SettingsWindow>(data_dir()?)?;
        Ok(())
    }

    /// Data files next to the executable, else in the working directory (the repository root for `cargo run`)
    fn data_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
        let exe_dir = std::env::current_exe()?.parent().map(Path::to_path_buf);
        exe_dir
            .into_iter()
            .chain(std::env::current_dir().ok())
            .find(|dir| dir.join("layouts.json").is_file())
            .ok_or_else(|| "layouts.json not found next to the executable or in the working directory".into())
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

        fn title(self) -> &'static str {
            match self {
                Page::General => "Allgemein",
                Page::Layouts => "Layouts",
                Page::Osk => "Bildschirmtastatur",
                Page::Hotkeys => "Tastenkürzel",
                Page::Blacklist => "Ausschlussliste",
                Page::OneHanded => "Einhandmodus",
                Page::Security => "Sicherheit und Protokolle",
                Page::About => "Info",
            }
        }

        fn icon(self) -> Symbol {
            match self {
                Page::General => Symbol::Setting,
                Page::Layouts => Symbol::Keyboard,
                Page::Osk => Symbol::Keyboard,
                Page::Hotkeys => Symbol::Character,
                Page::Blacklist => Symbol::BlockContact,
                Page::OneHanded => Symbol::TouchPointer,
                Page::Security => Symbol::Permissions,
                Page::About => Symbol::Help,
            }
        }
    }

    enum Message {
        Navigate(Option<String>),
        Mode(Option<usize>),
        Layout(Option<usize>),
        Toggle(&'static str, bool),
    }

    struct SettingsWindow {
        settings: Result<Settings, String>,
        page: Page,
        /// The last save failed
        error: Option<String>,
    }

    impl Component for SettingsWindow {
        type Input = PathBuf;
        type Message = Message;

        fn create(data_dir: &PathBuf, _context: &ComponentContext<Self>) -> Self {
            let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
            SettingsWindow { settings: Settings::load(data_dir, appdata.as_deref()), page: Page::General, error: None }
        }

        fn update(&mut self, message: Message, _context: &ComponentContext<Self>) {
            if let Message::Navigate(tag) = &message {
                if let Some(page) = Page::ALL.into_iter().find(|page| Some(page.tag()) == tag.as_deref()) {
                    self.page = page;
                }
                return;
            }
            let Ok(settings) = &mut self.settings else { return };
            let result = match message {
                Message::Mode(Some(index)) => settings.set_flag("standaloneMode", index == 0),
                Message::Layout(Some(index)) => settings.set_standalone_layout(index),
                Message::Toggle(key, on) => settings.set_flag(key, on),
                Message::Navigate(_) | Message::Mode(None) | Message::Layout(None) => Ok(()),
            };
            self.error = result.err();
        }

        fn view(&self, _data_dir: &PathBuf, context: &mut ViewContext<Self>) -> View {
            context.window_title("ReNeo – Einstellungen");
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
                        SlotView::new(NavigationViewItemSlot::Content, TextBlock::new().text(page.title())),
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

    impl SettingsWindow {
        fn page_view(&self, context: &mut ViewContext<Self>) -> View {
            // Stable keys, so rows keep their identity when an error bar appears above them
            let mut rows: Vec<(&str, View)> =
                vec![("title", TextBlock::new().text(self.page.title()).font_size(28.0).font_weight(FontWeight::SEMI_BOLD).into())];
            match &self.settings {
                Err(e) => rows.push(("error", info_bar("Einstellungen konnten nicht geladen werden", e, InfoBarSeverity::Error))),
                Ok(settings) => {
                    if let Some(e) = &self.error {
                        rows.push(("error", info_bar("Speichern fehlgeschlagen", e, InfoBarSeverity::Error)));
                    }
                    if self.page == Page::General {
                        rows.extend(general_page(settings, context));
                    } else {
                        rows.push(("todo", TextBlock::new().text("Diese Seite folgt nach dem Prototyp.").into()));
                    }
                }
            }
            ScrollView::new().content(StackPanel::new().spacing(6.0).margin(Thickness::from(28.0)).max_width(900.0).keyed_children(rows))
        }
    }

    fn general_page(settings: &Settings, context: &mut ViewContext<SettingsWindow>) -> Vec<(&'static str, View)> {
        let standalone = settings.flag("standaloneMode");
        let mode = RadioButtons::new()
            .items_source([
                "Standalone: ReNeo ersetzt das Windows-Layout (z. B. QWERTZ)",
                "Erweiterung: nur zusammen mit einem Neo-Treiber wie kbdneo",
            ])
            .selected_index(if standalone { 0 } else { 1 })
            .on_selection_changed(context.callback(Message::Mode));
        let layout = ComboBox::new()
            .items_source(settings.layouts.clone())
            .selected_index(settings.standalone_layout())
            .is_enabled(standalone)
            .on_selection_changed(context.callback(Message::Layout));

        let toggles = [
            ("enableMod4Lock", "Mod4-Lock", "Beide Mod4-Tasten zusammen schalten Ebene 4 fest"),
            ("autoNumlock", "NumLock automatisch einschalten", "Bei Laptops mit Ziffernblock im Buchstabenfeld ausschalten"),
            ("filterNeoModifiers", "Neo-Modifier vor Programmen verbergen", "Behebt Probleme in Qt- und GTK-Programmen"),
        ];

        let mut rows = vec![
            ("mode", card(StackPanel::new().spacing(8.0).children((TextBlock::new().text("Modus").font_weight(FontWeight::SEMI_BOLD), mode)))),
            ("layout", setting_row("Tastaturlayout", "Im Standalone-Modus, auch über das Tray-Menü wählbar", layout)),
        ];
        for (key, title, note) in toggles {
            let toggle = ToggleSwitch::new().is_on(settings.flag(key)).on_toggled(context.callback(move |on| Message::Toggle(key, on)));
            rows.push((key, setting_row(title, note, toggle)));
        }
        rows.push((
            "saved",
            TextBlock::new()
                .text(format!("Gespeichert in {}. Wirksam nach „Neu laden“ im Tray-Menü.", settings.path().display()))
                .font_size(12.0)
                .text_wrapping(TextWrapping::Wrap)
                .margin(Thickness::from(4.0))
                .into(),
        ));
        rows
    }

    /// One card: title and note on the left, the control on the right
    fn setting_row(title: &str, note: &str, control: impl Into<View>) -> View {
        let labels = StackPanel::new().spacing(2.0).grid_column(0).vertical_alignment(VerticalAlignment::Center).children((
            TextBlock::new().text(title),
            TextBlock::new().text(note).font_size(12.0).text_wrapping(TextWrapping::Wrap),
        ));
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
