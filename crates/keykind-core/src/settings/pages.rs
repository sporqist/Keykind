//! Which settings the settings window shows, page by page: their config.json keys, kinds, choices, ranges and
//! texts. Each platform's window draws these with its own controls (WinUI on Windows); parts that need more than one
//! value, like the layout cards, are named here and built by the window.

use serde_json::Value;

use crate::config::MIN_OSK_OPACITY;
use crate::driver::{DriverStatus, FileState};
use crate::localization::{text, Language, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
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
    pub const ALL: [Page; 9] =
        [Page::General, Page::Layouts, Page::Osk, Page::Hotkeys, Page::Blacklist, Page::OneHanded, Page::Security, Page::Updates, Page::About];

    /// Stable name, e.g. for `keykind-settings --page layouts`
    pub fn tag(self) -> &'static str {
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

    pub fn by_tag(tag: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.tag() == tag)
    }

    pub fn title(self) -> Text {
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

    /// What the page shows, from top to bottom
    pub fn entries(self) -> &'static [Entry] {
        match self {
            Page::General => GENERAL,
            Page::Layouts => LAYOUTS,
            Page::Osk => OSK,
            Page::Hotkeys => HOTKEY_PAGE,
            Page::Blacklist => BLACKLIST,
            Page::OneHanded => ONE_HANDED,
            Page::Security => SECURITY,
            Page::Updates => UPDATES,
            Page::About => ABOUT,
        }
    }
}

/// Only in installed copies ([`Settings::shows`](super::Settings::shows))
pub const START_AT_SIGN_IN: &str = "/startAtSignIn";

const GENERAL: &[Entry] = &[
    Entry::Setting(MODE),
    Entry::StandaloneLayout,
    Entry::Setting(LANGUAGE),
    Entry::Setting(toggle("signin", START_AT_SIGN_IN, Text::SettingsStartAtSignIn, Some(Text::SettingsStartAtSignInNote))),
    Entry::Setting(toggle("mod4", "/enableMod4Lock", Text::SettingsMod4Lock, Some(Text::SettingsMod4LockNote))),
    Entry::Setting(toggle("numlock", "/autoNumlock", Text::SettingsAutoNumlock, Some(Text::SettingsAutoNumlockNote))),
    Entry::Setting(toggle("filter", "/filterNeoModifiers", Text::SettingsFilterNeo, Some(Text::SettingsFilterNeoNote))),
];

const LAYOUTS: &[Entry] = &[Entry::Intro(Text::SettingsLayoutsIntro), Entry::Intro(Text::DriverIntro), Entry::LayoutCards];

const OSK: &[Entry] = &[
    Entry::Setting(APPEARANCE),
    Entry::Setting(FINGER_ZONES),
    Entry::Setting(HOME_MARK),
    Entry::Setting(toggle("numpad", "/osk/numpad", Text::SettingsNumpad, None)),
    Entry::Setting(toggle("numberrow", "/osk/numberRow", Text::SettingsNumberRow, None)),
    Entry::Setting(SHAPE),
    Entry::Setting(toggle("ortho", "/osk/ortholinear", Text::SettingsOrtholinear, Some(Text::SettingsOrtholinearNote))),
    Entry::Setting(OPACITY),
    Entry::Setting(MODIFIER_NAMES),
];

const HOTKEY_PAGE: &[Entry] = &[
    Entry::Intro(Text::SettingsHotkeysIntro),
    Entry::Setting(HOTKEYS[0]),
    Entry::Setting(HOTKEYS[1]),
    Entry::Setting(HOTKEYS[2]),
    Entry::Setting(HOTKEYS[3]),
];

const BLACKLIST: &[Entry] = &[Entry::Intro(Text::SettingsBlacklistIntro), Entry::Blacklist];

const ONE_HANDED: &[Entry] = &[Entry::Explanation(Text::SettingsOneHandedIntro), Entry::Command { command: Command::OpenConfig, label: Text::SettingsOpenConfig, row: None }];

const SECURITY: &[Entry] = &[
    Entry::Setting(RENDERER),
    Entry::Setting(toggle("warn", "/warnUnprotectedInstallation", Text::SettingsWarnUnprotected, Some(Text::SettingsWarnUnprotectedNote))),
    Entry::Setting(LOG_RETENTION),
    Entry::Command { command: Command::OpenLogFolder, label: Text::SettingsOpenLogFolder, row: None },
    Entry::Command {
        command: Command::SaveKeyRecord,
        label: Text::SettingsKeyRecordSave,
        row: Some((Text::SettingsKeyRecord, Text::SettingsKeyRecordNote)),
    },
];

const UPDATES: &[Entry] = &[Entry::Setting(UPDATE_CHECK), Entry::Setting(UPDATE_ACTION), Entry::UpdateStatus];

const ABOUT: &[Entry] = &[
    Entry::Version,
    Entry::Command { command: Command::OpenSource, label: Text::SettingsSource, row: None },
    Entry::Command { command: Command::OpenNeoWebsite, label: Text::SettingsNeoWebsite, row: None },
    Entry::Command { command: Command::OpenConfig, label: Text::SettingsOpenConfig, row: None },
    Entry::Command { command: Command::ReloadConfig, label: Text::SettingsReload, row: None },
];

/// One part of a page
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// A setting with its own control
    Setting(Setting),
    /// A short text, as is
    Intro(Text),
    /// A longer text that stands on its own, like a setting
    Explanation(Text),
    /// The layout Keykind uses on its own (standalone mode), from the layouts it knows
    StandaloneLayout,
    /// Every layout with its native driver's state and checks ([`DriverCard`])
    LayoutCards,
    /// The window title patterns where Keykind stays off, with a field to add one
    Blacklist,
    /// The installed version, the last check and a button to check now or install
    UpdateStatus,
    /// The version and licence
    Version,
    /// Something to do rather than a value: a link, or with `row` a button next to a title and a note
    Command { command: Command, label: Text, row: Option<(Text, Text)> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// config.json in an editor
    OpenConfig,
    /// Read config.json again (after editing it by hand), here and in Keykind
    ReloadConfig,
    OpenLogFolder,
    /// Ask the running Keykind to save its key record
    SaveKeyRecord,
    OpenSource,
    OpenNeoWebsite,
}

impl Command {
    /// The web page a link command opens
    pub fn url(self) -> Option<&'static str> {
        match self {
            Command::OpenSource => Some(SOURCE_URL),
            Command::OpenNeoWebsite => Some(NEO_URL),
            _ => None,
        }
    }
}

pub const SOURCE_URL: &str = "https://github.com/sporqist/Keykind";
pub const NEO_URL: &str = "https://neo-layout.org";

/// A value in config.json the user can change
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// Stable name, not shown
    pub key: &'static str,
    /// Where it is in config.json (a JSON pointer)
    pub pointer: &'static str,
    pub title: Text,
    pub note: Option<Text>,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// On or off
    Toggle(Toggle),
    /// One of a few values. `all_visible`: show every choice at once (radio buttons) instead of a list that opens.
    /// `default` is the choice meant when config.json has no value.
    Choice { choices: &'static [Choice], default: Option<usize>, all_visible: bool },
    /// A number from `min` to `max` in steps of `step`. `percent`: shown in percent, stored as a fraction.
    Number { min: f64, max: f64, step: f64, percent: bool },
    /// A key combination like "Ctrl+Alt+F12", typed by the user; empty means none
    Hotkey,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Toggle {
    /// true or false
    Bool,
    /// Text values: any of `on` means on (the first is written), `off` is written for off
    Names { on: &'static [&'static str], off: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub value: ChoiceValue,
    pub label: Label,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceValue {
    Bool(bool),
    /// Matched ignoring case
    Name(&'static str),
}

impl ChoiceValue {
    fn matches(self, value: &Value) -> bool {
        match self {
            ChoiceValue::Bool(b) => value.as_bool() == Some(b),
            ChoiceValue::Name(name) => value.as_str().is_some_and(|v| v.eq_ignore_ascii_case(name)),
        }
    }

    fn json(self) -> Value {
        match self {
            ChoiceValue::Bool(b) => Value::Bool(b),
            ChoiceValue::Name(name) => Value::String(name.to_string()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Text(Text),
    /// The same in every language, e.g. a language's own name
    Name(&'static str),
}

impl Label {
    pub fn text(self, language: Language) -> String {
        match self {
            Label::Text(id) => text(language, id, &[]),
            Label::Name(name) => name.to_string(),
        }
    }
}

impl Setting {
    /// The labels of a choice setting, in order
    pub fn choice_labels(&self, language: Language) -> Vec<String> {
        match self.kind {
            Kind::Choice { choices, .. } => choices.iter().map(|choice| choice.label.text(language)).collect(),
            _ => Vec::new(),
        }
    }

    /// What config.json gets when a toggle is switched
    pub fn toggled(&self, on: bool) -> Value {
        match self.kind {
            Kind::Toggle(Toggle::Names { on: names, off }) => Value::String(if on { names[0] } else { off }.to_string()),
            _ => Value::Bool(on),
        }
    }

    /// What config.json gets for the choice at `index`
    pub fn chosen(&self, index: usize) -> Option<Value> {
        match self.kind {
            Kind::Choice { choices, .. } => choices.get(index).map(|choice| choice.value.json()),
            _ => None,
        }
    }

    /// What config.json gets for a number as shown: on a step and in range. `None` for no number.
    pub fn number(&self, shown: f64) -> Option<Value> {
        let Kind::Number { min, max, step, percent } = self.kind else { return None };
        if !shown.is_finite() {
            return None;
        }
        let shown = ((shown / step).round() * step).clamp(min, max);
        Some(if percent { Value::from(shown / 100.0) } else { Value::from(shown as u64) })
    }

    /// What config.json gets for a typed hotkey: empty means none
    pub fn hotkey(&self, typed: &str) -> Value {
        if typed.trim().is_empty() { Value::Null } else { Value::String(typed.trim().to_string()) }
    }

    /// Whether a toggle is on, given the value in config.json
    pub fn is_on(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Toggle(Toggle::Bool) => value.as_bool().unwrap_or(false),
            Kind::Toggle(Toggle::Names { on, .. }) => on.iter().any(|name| value.as_str().is_some_and(|v| v.eq_ignore_ascii_case(name))),
            _ => false,
        }
    }

    /// The current choice, given the value in config.json
    pub fn choice_of(&self, value: &Value) -> Option<usize> {
        let Kind::Choice { choices, default, .. } = self.kind else { return None };
        let unset = value.is_null() || value.as_str() == Some("");
        if unset {
            return default;
        }
        choices.iter().position(|choice| choice.value.matches(value))
    }

    /// The number to show, given the value in config.json
    pub fn shown_number(&self, value: &Value) -> f64 {
        let Kind::Number { min, percent, .. } = self.kind else { return 0.0 };
        match value.as_f64() {
            Some(n) if percent => (n * 100.0).round(),
            Some(n) => n,
            None => min,
        }
    }
}

const fn toggle(key: &'static str, pointer: &'static str, title: Text, note: Option<Text>) -> Setting {
    Setting { key, pointer, title, note, kind: Kind::Toggle(Toggle::Bool) }
}

const MODE: Setting = Setting {
    key: "mode",
    pointer: "/standaloneMode",
    title: Text::SettingsMode,
    note: None,
    kind: Kind::Choice {
        choices: &[
            Choice { value: ChoiceValue::Bool(true), label: Label::Text(Text::SettingsModeStandalone) },
            Choice { value: ChoiceValue::Bool(false), label: Label::Text(Text::SettingsModeExtension) },
        ],
        default: None,
        all_visible: true,
    },
};

const LANGUAGE: Setting = Setting {
    key: "language",
    pointer: "/language",
    title: Text::SettingsLanguage,
    note: Some(Text::SettingsLanguageNote),
    kind: Kind::Choice {
        choices: &[Choice { value: ChoiceValue::Name("german"), label: Label::Name("Deutsch") }, Choice { value: ChoiceValue::Name("english"), label: Label::Name("English") }],
        default: None,
        all_visible: false,
    },
};

/// A choice of names, shown in a list that opens
const fn named(key: &'static str, pointer: &'static str, title: Text, note: Option<Text>, choices: &'static [Choice], default: Option<usize>) -> Setting {
    Setting { key, pointer, title, note, kind: Kind::Choice { choices, default, all_visible: false } }
}

const fn name(value: &'static str, label: Text) -> Choice {
    Choice { value: ChoiceValue::Name(value), label: Label::Text(label) }
}

const APPEARANCE: Setting = named(
    "appearance",
    "/osk/appearance",
    Text::SettingsAppearance,
    None,
    &[name("system", Text::SettingsAppearanceSystem), name("light", Text::SettingsAppearanceLight), name("dark", Text::SettingsAppearanceDark)],
    Some(0),
);

/// The D version knows only its four theme names: the coloured ones mean finger zones
const FINGER_ZONES: Setting = Setting {
    key: "zones",
    pointer: "/osk/theme",
    title: Text::SettingsFingerZones,
    note: Some(Text::SettingsFingerZonesNote),
    kind: Kind::Toggle(Toggle::Names { on: &["ColorClassic", "ColorGreen"], off: "Grey" }),
};

const HOME_MARK: Setting = named(
    "mark",
    "/osk/homeMark",
    Text::SettingsHomeMark,
    Some(Text::SettingsHomeMarkNote),
    &[
        name("nub", Text::SettingsHomeMarkNub),
        name("bar", Text::SettingsHomeMarkBar),
        name("ring", Text::SettingsHomeMarkRing),
        name("underline", Text::SettingsHomeMarkUnderline),
    ],
    Some(0),
);

const SHAPE: Setting = named("shape", "/osk/layout", Text::SettingsKeyboardShape, None, &[name("iso", Text::SettingsShapeIso), name("ansi", Text::SettingsShapeAnsi)], None);

const OPACITY: Setting = Setting {
    key: "opacity",
    pointer: "/osk/opacity",
    title: Text::SettingsOskOpacity,
    note: Some(Text::SettingsOskOpacityNote),
    kind: Kind::Number { min: MIN_OSK_OPACITY as f64 * 100.0, max: 100.0, step: 5.0, percent: true },
};

const MODIFIER_NAMES: Setting = named(
    "names",
    "/osk/modifierNames",
    Text::SettingsModifierNames,
    None,
    &[name("standard", Text::SettingsModifierNamesStandard), name("three", Text::SettingsModifierNamesThree)],
    None,
);

/// The configurable hotkeys
pub const HOTKEYS: [Setting; 4] = [
    hotkey("hotkey-0", "/hotkeys/toggleActivation", Text::SettingsHotkeyActivation),
    hotkey("hotkey-1", "/hotkeys/toggleOSK", Text::SettingsHotkeyOsk),
    hotkey("hotkey-2", "/hotkeys/toggleOskEvade", Text::SettingsHotkeyOskEvade),
    hotkey("hotkey-3", "/hotkeys/toggleOneHandedMode", Text::SettingsHotkeyOneHanded),
];

const fn hotkey(key: &'static str, pointer: &'static str, title: Text) -> Setting {
    Setting { key, pointer, title, note: None, kind: Kind::Hotkey }
}

const RENDERER: Setting = Setting {
    key: "renderer",
    pointer: "/renderer",
    title: Text::SettingsGpuRender,
    note: Some(Text::SettingsGpuRenderNote),
    kind: Kind::Toggle(Toggle::Names { on: &["hardware"], off: "software" }),
};

const LOG_RETENTION: Setting = Setting {
    key: "days",
    pointer: "/debugLogRetentionDays",
    title: Text::SettingsLogRetention,
    note: Some(Text::SettingsLogRetentionNote),
    kind: Kind::Number { min: 1.0, max: 365.0, step: 1.0, percent: false },
};

pub const UPDATE_CHECK: Setting = named(
    "check",
    "/updates/check",
    Text::SettingsUpdateCheck,
    Some(Text::SettingsUpdateCheckNote),
    &[
        name("never", Text::SettingsCheckNever),
        name("daily", Text::SettingsCheckDaily),
        name("weekly", Text::SettingsCheckWeekly),
        name("monthly", Text::SettingsCheckMonthly),
    ],
    None,
);

pub const UPDATE_ACTION: Setting = named(
    "action",
    "/updates/action",
    Text::SettingsUpdateAction,
    Some(Text::SettingsUpdateActionNote),
    &[
        name("notify", Text::SettingsActionNotify),
        name("download", Text::SettingsActionDownload),
        name("installAtNextStart", Text::SettingsActionNextStart),
        name("installNow", Text::SettingsActionNow),
    ],
    None,
);

// ─── Layout cards ──────────────────────────────────────────────────────────────

/// How a layout card looks, from its native driver's status
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverCard {
    NotInstalled,
    /// Files of a removal by hand, no registered layout
    Leftover,
    /// Installed by someone else (by hand, the Neo installer)
    Other,
    Problem,
    Installed,
    Active,
}

impl DriverCard {
    pub fn of(status: &DriverStatus) -> DriverCard {
        let by_someone_else = !status.installed_by_keykind && status.file64 == FileState::Other;
        if !status.installed() {
            DriverCard::NotInstalled
        } else if by_someone_else && !status.registered {
            DriverCard::Leftover
        } else if by_someone_else {
            DriverCard::Other
        } else if status.file64 == FileState::Missing || status.file32 == FileState::Missing || !status.registered || !status.in_list {
            DriverCard::Problem
        } else if status.active {
            DriverCard::Active
        } else {
            DriverCard::Installed
        }
    }
}
