//! The first start (approved design "Ersteinrichtung mit Treiber"): choose a layout, choose whether Neo runs with the
//! Windows driver, set it up, try it. Keykind opens it with `keykind-settings --onboarding` when it starts without a
//! config.json.

use std::path::PathBuf;

use keykind_core::driver::DriverSpec;
use keykind_core::localization::{text, Language, Text};
use windows_reactor::*;

use crate::drivers::{self, Action};
use crate::model::Settings;
use crate::window::{apply_in_keykind, card, chip, info_bar, note, Mark};

/// The layout families offered on the first page, with a line about each
const FAMILIES: [(&str, Text); 4] = [("Neo", Text::OnbNeo), ("Bone", Text::OnbBone), ("NeoQwertz", Text::OnbNeoQwertz), ("Noted", Text::OnbNoted)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Layout,
    How,
    Setup,
    Try,
}

impl Step {
    fn number(self) -> usize {
        match self {
            Step::Layout => 1,
            Step::How => 2,
            Step::Setup => 3,
            Step::Try => 4,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Family(usize),
    WithDriver(bool),
    Next,
    Back,
    /// Result of installing the driver
    DriverDone(Result<(), String>),
    SkipDriver,
    Typed(String),
    SignOut,
    Close,
}

pub struct Onboarding {
    settings: Result<Settings, String>,
    step: Step,
    family: usize,
    with_driver: bool,
    /// None: running, Some: finished
    driver: Option<Result<(), String>>,
    applied: bool,
    typed: String,
}

impl Onboarding {
    fn language(&self) -> Language {
        self.settings.as_ref().map_or(Language::default(), Settings::language)
    }

    fn t(&self, id: Text) -> String {
        text(self.language(), id, &[])
    }

    fn driver_file(&self) -> Option<&'static str> {
        DriverSpec::by_layout(FAMILIES[self.family].0).map(|spec| spec.file)
    }

    /// Saves the layout, then installs the driver in the background if wanted
    fn start_setup(&mut self, context: &ComponentContext<Self>) {
        let family = FAMILIES[self.family].0;
        if let Ok(settings) = &mut self.settings {
            if let Some(index) = settings.layouts.iter().position(|layout| layout.name == family) {
                let _ = settings.set_standalone_layout(index);
            }
        }
        self.applied = apply_in_keykind();
        match (self.with_driver, self.driver_file()) {
            (true, Some(file)) => {
                self.driver = None;
                context.spawn_background(move |_| Message::DriverDone(drivers::run(Action::Install(file, false))));
            }
            _ => self.driver = Some(Ok(())),
        }
    }

    fn footer(&self, context: &mut ViewContext<Self>, back: bool, next: Option<(Text, Message, bool)>) -> View {
        let back = Button::new().is_enabled(back).on_click(context.message(Message::Back)).content(self.t(Text::OnbBack));
        let right: View = match next {
            Some((label, message, enabled)) => Button::new().style(ButtonStyle::Accent).is_enabled(enabled).on_click(context.message(message)).content(self.t(label)),
            None => TextBlock::new().text("").into(),
        };
        let right = Border::new().grid_column(1).content(right);
        Grid::new().columns([GridLength::STAR, GridLength::Auto]).children((Border::new().grid_column(0).content(back), right))
    }

    /// One choice as a full-width button: title and description, accent while chosen
    fn option(&self, context: &mut ViewContext<Self>, chosen: bool, message: Message, title: String, lines: &[String]) -> View {
        let mut texts = vec![TextBlock::new().text(title.clone()).font_weight(FontWeight::SEMI_BOLD).into()];
        texts.extend(lines.iter().map(|line| View::from(note(line))));
        let content = match texts.len() {
            1 => StackPanel::new().spacing(2.0).children([texts.remove(0)]),
            2 => StackPanel::new().spacing(2.0).children([texts.remove(0), texts.remove(0)]),
            _ => StackPanel::new().spacing(2.0).children([texts.remove(0), texts.remove(0), texts.remove(0)]),
        };
        // The title as the button's name, so screen readers say what it is before its description
        let button = Button::new()
            .automation_name(title.clone())
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Left)
            .on_click(context.message(message));
        let button = if chosen { button.style(ButtonStyle::Accent) } else { button };
        button.content(content)
    }
}

impl Component for Onboarding {
    type Input = PathBuf;
    type Message = Message;

    fn create(data_dir: &PathBuf, _context: &ComponentContext<Self>) -> Self {
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let settings = Settings::load(data_dir, appdata.as_deref());
        // Start with the family the setup put into the defaults
        let current = settings.as_ref().ok().and_then(|s| s.standalone_layout()).and_then(|i| s_name(&settings, i));
        let family = current.and_then(|name| FAMILIES.iter().position(|(family, _)| *family == name)).unwrap_or(0);
        Onboarding { settings, step: Step::Layout, family, with_driver: true, driver: None, applied: false, typed: String::new() }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Family(i) => self.family = i,
            Message::WithDriver(with) => self.with_driver = with,
            Message::Next => {
                self.step = match self.step {
                    Step::Layout => Step::How,
                    Step::How => {
                        self.start_setup(context);
                        Step::Setup
                    }
                    Step::Setup | Step::Try => Step::Try,
                }
            }
            Message::Back => {
                self.step = match self.step {
                    Step::Layout | Step::How => Step::Layout,
                    Step::Setup => Step::How,
                    Step::Try => Step::Setup,
                }
            }
            Message::DriverDone(result) => self.driver = Some(result),
            Message::SkipDriver => {
                self.with_driver = false;
                self.driver = Some(Ok(()));
            }
            Message::Typed(typed) => self.typed = typed,
            Message::SignOut => sign_out(),
            Message::Close => {
                let _ = context.window().request_close();
            }
        }
    }

    fn view(&self, _data_dir: &PathBuf, context: &mut ViewContext<Self>) -> View {
        context.window_title(self.t(Text::OnbTitle));
        context.window_visuals(WindowVisuals::new().backdrop(WindowBackdrop::Mica).theme(WindowTheme::System).client_size(640.0, 600.0));
        let step = text(self.language(), Text::OnbStep, &[&self.step.number(), &4]);
        let label = TextBlock::new().text(step).font_size(12.0).font_weight(FontWeight::SEMI_BOLD).foreground(ThemeBrush::AccentText);
        let heading = |id| TextBlock::new().text(self.t(id)).font_size(26.0).font_weight(FontWeight::SEMI_BOLD);
        let rows: Vec<(String, View)> = match self.step {
            Step::Layout => {
                let mut rows: Vec<(String, View)> = vec![
                    ("label".into(), label.into()),
                    ("heading".into(), heading(Text::OnbWelcome).into()),
                    ("text".into(), note(&self.t(Text::OnbWelcomeText)).into()),
                ];
                for (i, (name, line)) in FAMILIES.iter().enumerate() {
                    rows.push((format!("family-{name}"), self.option(context, i == self.family, Message::Family(i), name.to_string(), &[self.t(*line)])));
                }
                rows.push(("more".into(), note(&self.t(Text::OnbMoreLayouts)).into()));
                rows.push(("footer".into(), self.footer(context, false, Some((Text::OnbNext, Message::Next, true)))));
                rows
            }
            Step::How => vec![
                ("label".into(), label.into()),
                ("heading".into(), heading(Text::OnbHow).into()),
                (
                    "driver".into(),
                    self.option(context, self.with_driver, Message::WithDriver(true), self.t(Text::OnbWithDriver), &[self.t(Text::OnbWithDriverText), self.t(Text::OnbWithDriverNote)]),
                ),
                (
                    "only".into(),
                    self.option(context, !self.with_driver, Message::WithDriver(false), self.t(Text::OnbOnlyKeykind), &[self.t(Text::OnbOnlyKeykindText), self.t(Text::OnbOnlyKeykindNote)]),
                ),
                ("footer".into(), self.footer(context, true, Some((Text::OnbNext, Message::Next, true)))),
            ],
            Step::Setup => {
                let mut rows: Vec<(String, View)> = vec![
                    ("label".into(), label.into()),
                    ("heading".into(), heading(Text::OnbSetup).into()),
                    ("text".into(), note(&self.t(Text::OnbSetupText)).into()),
                    ("saved".into(), chip(Mark::Ok, &self.t(Text::OnbSaved))),
                ];
                if self.with_driver {
                    let row = match &self.driver {
                        None => chip(Mark::Off, &self.t(Text::OnbDriverRunning)),
                        Some(Ok(())) => chip(Mark::Ok, &self.t(Text::OnbDriverDone)),
                        Some(Err(_)) => chip(Mark::Bad, &self.t(Text::DriverFailed)),
                    };
                    rows.push(("driver".into(), row));
                }
                rows.push(("applied".into(), chip(if self.applied { Mark::Ok } else { Mark::Off }, &self.t(Text::OnbApplied))));
                if let Some(Err(e)) = &self.driver {
                    rows.push(("error".into(), info_bar(&self.t(Text::DriverFailed), e, InfoBarSeverity::Error)));
                    let retry = Button::new().on_click(context.message(Message::Next)).content(self.t(Text::OnbRetry));
                    let skip = Button::new().on_click(context.message(Message::SkipDriver)).content(self.t(Text::OnbWithoutDriver));
                    rows.push(("choices".into(), StackPanel::new().orientation(Orientation::Horizontal).spacing(8.0).children((retry, skip))));
                }
                let done = matches!(self.driver, Some(Ok(())));
                rows.push(("footer".into(), self.footer(context, done || self.driver.is_some(), Some((Text::OnbNext, Message::Next, done)))));
                rows
            }
            Step::Try => {
                let field = TextBox::new()
                    .text(self.typed.clone())
                    .placeholder_text(self.t(Text::OnbTryField))
                    .accepts_return(true)
                    .text_wrapping(TextWrapping::Wrap)
                    .height(110.0)
                    .on_text_changed(context.callback(Message::Typed));
                let mut rows: Vec<(String, View)> = vec![
                    ("label".into(), label.into()),
                    ("heading".into(), heading(Text::OnbTry).into()),
                    ("text".into(), note(&self.t(Text::OnbTryText)).into()),
                    ("field".into(), field.into()),
                ];
                if self.with_driver {
                    rows.push(("signout".into(), info_bar("", &self.t(Text::OnbSignOutNote), InfoBarSeverity::Informational)));
                    let later = Button::new().on_click(context.message(Message::Close)).content(self.t(Text::OnbSignOutLater));
                    let now = Button::new().style(ButtonStyle::Accent).on_click(context.message(Message::SignOut)).content(self.t(Text::OnbSignOutNow));
                    let buttons = StackPanel::new().orientation(Orientation::Horizontal).spacing(8.0).horizontal_alignment(HorizontalAlignment::Right).children((later, now));
                    rows.push(("footer".into(), buttons));
                } else {
                    rows.push(("footer".into(), self.footer(context, true, Some((Text::OnbDone, Message::Close, true)))));
                }
                rows
            }
        };
        let page = StackPanel::new().spacing(12.0).margin(Thickness::from(32.0)).keyed_children(rows);
        ScrollView::new().content(card(page))
    }
}

fn s_name(settings: &Result<Settings, String>, index: usize) -> Option<&str> {
    settings.as_ref().ok()?.layouts.get(index).map(|layout| layout.name.as_str())
}

/// Signs the user out (only on their click), so every program picks up the new driver
fn sign_out() {
    use windows::Win32::System::Shutdown::{ExitWindowsEx, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_APPLICATION, SHTDN_REASON_MINOR_RECONFIG};
    // SAFETY: plain FFI call
    let _ = unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_MINOR_RECONFIG | SHTDN_REASON_FLAG_PLANNED) };
}
