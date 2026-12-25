//! The settings shown in the settings window, read from and written to config.json.
//!
//! Shared by every platform's settings window: which settings exist and how they are grouped ([`pages`]), the first
//! start's steps ([`onboarding`]) and reading and saving them (here). Each window only draws them. Like Keykind itself,
//! it works on config.default.json with the user's config.json merged on top, and writes the combination back. Every
//! change is checked with Keykind's own rules first ([`Config::from_json`]), so the window never writes a config.json
//! that Keykind would refuse.

pub mod onboarding;
pub mod pages;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::{self, Config, Install};
use crate::keysym::Keysyms;
use crate::localization::Language;
use crate::update::UpdatePolicy;
use crate::user_layouts;
use pages::{Entry, Setting, START_AT_SIGN_IN, UPDATE_ACTION, UPDATE_CHECK};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutInfo {
    pub name: String,
    /// Driver of the native Neo layout, for extension mode
    pub dll_name: Option<String>,
    /// From the user's user-layouts.json (an imported layout), not shipped with Keykind
    pub own: bool,
}

pub struct Settings {
    /// The combined settings as written to config.json
    json: Value,
    config: Config,
    path: PathBuf,
    /// Where the shipped files are, for reading everything again
    data_dir: PathBuf,
    install: Install,
    pub layouts: Vec<LayoutInfo>,
    /// Why user-layouts.json can't be used (Keykind starts with the shipped layouts then), for a notice
    pub own_error: Option<String>,
    own_file: PathBuf,
}

impl Settings {
    /// Loads the settings like Keykind does: defaults from `data_dir`, the user's config.json from the config folder
    pub fn load(data_dir: &Path, appdata: Option<&Path>, install: &Install) -> Result<Settings, String> {
        let dir = config::config_dir(data_dir, appdata, install).map_err(|e| e.to_string())?;
        let path = dir.join("config.json");
        let mut json = config::read_json(&install.defaults_file(data_dir), Language::default())?;
        if path.is_file() {
            let mut user = config::read_json(&path, Language::default())?;
            config::upgrade(&mut user);
            config::merge(&user, &mut json);
        }
        json[config::VERSION] = config::SETTINGS_VERSION.into();
        let config = Config::from_json(&json)?.under(install);
        let layouts_json = config::read_json(&data_dir.join("layouts.json"), config.language)?;
        let info = |layout: &Value, own: bool| {
            let name = layout["name"].as_str()?.to_string();
            Some(LayoutInfo { name, dll_name: layout["dllName"].as_str().map(str::to_string), own })
        };
        let mut layouts: Vec<LayoutInfo> =
            layouts_json["layouts"].as_array().map(|layouts| layouts.iter().filter_map(|layout| info(layout, false)).collect()).unwrap_or_default();
        // The user's own layouts, named like Keykind names them. A broken file is reported, and Keykind goes without it.
        let mut own_error = None;
        match user_layouts::read(&dir) {
            Ok(Some(text)) => {
                match user_layouts::own_entries(&user_layouts::names(&layouts_json), &text) {
                    Ok(own) => layouts.extend(own.iter().filter_map(|layout| info(layout, true))),
                    Err(e) => own_error = Some(e),
                }
                // Invalid entries only show when the layouts are really built, which needs the keysyms
                if own_error.is_none() {
                    if let (Ok(keysyms), Ok(shipped)) = (fs::read_to_string(data_dir.join("keysymdef.h")), fs::read_to_string(data_dir.join("layouts.json"))) {
                        let keysyms = Keysyms::parse(&keysyms);
                        own_error = user_layouts::parse(&shipped, Some(&text), &keysyms).ok().and_then(|loaded| loaded.error);
                    }
                }
                if own_error.is_some() {
                    layouts.retain(|layout| !layout.own);
                }
            }
            Ok(None) => {}
            Err(e) => own_error = Some(e),
        }
        let own_file = dir.join(user_layouts::LAYOUTS_FILE);
        Ok(Settings { json, config, path, data_dir: data_dir.to_path_buf(), install: install.clone(), layouts, own_error, own_file })
    }

    /// Reads everything again, e.g. after config.json was edited by hand
    pub fn reload(&self, appdata: Option<&Path>) -> Result<Settings, String> {
        Settings::load(&self.data_dir, appdata, &self.install)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// user-layouts.json, which may not exist
    pub fn own_layouts_path(&self) -> &Path {
        &self.own_file
    }

    /// The settings as Keykind reads them
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn language(&self) -> Language {
        self.config.language
    }

    /// The raw value at a JSON pointer like "/osk/numpad"
    pub fn value(&self, pointer: &str) -> &Value {
        self.json.pointer(pointer).unwrap_or(&Value::Null)
    }

    pub fn flag(&self, pointer: &str) -> bool {
        self.value(pointer).as_bool().unwrap_or(false)
    }

    pub fn string(&self, pointer: &str) -> &str {
        self.value(pointer).as_str().unwrap_or_default()
    }

    /// Whether a toggle setting is on
    pub fn is_on(&self, setting: &Setting) -> bool {
        if setting.pointer == START_AT_SIGN_IN && self.value(START_AT_SIGN_IN).is_null() {
            return self.install.starts_for_account();
        }
        setting.is_on(self.value(setting.pointer))
    }

    /// Whether the window shows this part of a page: starting at sign-in is the installer's work, so without it
    /// (portable, or left out in the setup) there is nothing to switch
    pub fn shows(&self, entry: &Entry) -> bool {
        !matches!(entry, Entry::Setting(setting) if setting.pointer == START_AT_SIGN_IN) || self.install.autostart
    }

    /// Set by an administrator, so the window shows it but it can't be changed here. How often to look stays the account's
    /// choice, unless looking is off.
    pub fn fixed(&self, setting: &Setting) -> bool {
        match self.install.updates {
            None => false,
            Some(policy) => setting.pointer == UPDATE_ACTION.pointer || (policy == UpdatePolicy::Off && setting.pointer == UPDATE_CHECK.pointer),
        }
    }

    /// Whether "look now" does anything: not if an administrator turned updates off
    pub fn may_update(&self) -> bool {
        self.install.updates != Some(UpdatePolicy::Off)
    }

    /// The current choice of a choice setting
    pub fn choice(&self, setting: &Setting) -> Option<usize> {
        if self.fixed(setting) {
            let name = if setting.pointer == UPDATE_CHECK.pointer { self.config.update_check.name() } else { self.config.update_action.name() };
            return setting.choice_of(&Value::from(name));
        }
        setting.choice_of(self.value(setting.pointer))
    }

    /// The number a number setting shows
    pub fn number(&self, setting: &Setting) -> f64 {
        setting.shown_number(self.value(setting.pointer))
    }

    pub fn standalone_layout(&self) -> Option<usize> {
        self.layouts.iter().position(|layout| layout.name == self.config.standalone_layout)
    }

    /// Sets the value at a JSON pointer and saves, if Keykind accepts the result. Returns whether anything changed:
    /// controls report their initial state as a change too, which must not write anything. Errors are for the user.
    pub fn set(&mut self, pointer: &str, value: Value) -> Result<bool, String> {
        // The window doesn't offer it; a control reporting what it shows must not write either
        if self.install.updates.is_some() && pointer == UPDATE_ACTION.pointer || !self.may_update() && pointer == UPDATE_CHECK.pointer {
            return Ok(false);
        }
        // The switch shows the installer's default until the account chooses; reporting that back is no choice
        if pointer == START_AT_SIGN_IN && self.value(pointer).is_null() && value.as_bool() == Some(self.install.starts_for_account()) {
            return Ok(false);
        }
        let mut candidate = self.json.clone();
        set_pointer(&mut candidate, pointer, value);
        if candidate == self.json {
            return Ok(false);
        }
        let config = Config::from_json(&candidate)?.under(&self.install);
        config::write_json(&self.path, &candidate).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.json = candidate;
        self.config = config;
        Ok(true)
    }

    pub fn set_standalone_layout(&mut self, index: usize) -> Result<bool, String> {
        let name = self.layouts.get(index).ok_or("unknown layout")?.name.clone();
        self.set("/standaloneLayout", Value::String(name))
    }

    /// Window title patterns of the blacklist
    pub fn blacklist(&self) -> Vec<String> {
        self.value("/blacklist")
            .as_array()
            .map(|entries| entries.iter().filter_map(|e| e["windowTitle"].as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    }

    pub fn add_to_blacklist(&mut self, pattern: &str) -> Result<bool, String> {
        let mut entries = self.value("/blacklist").as_array().cloned().unwrap_or_default();
        entries.push(serde_json::json!({ "windowTitle": pattern }));
        self.set("/blacklist", Value::Array(entries))
    }

    pub fn remove_from_blacklist(&mut self, index: usize) -> Result<bool, String> {
        let mut entries = self.value("/blacklist").as_array().cloned().unwrap_or_default();
        if index < entries.len() {
            entries.remove(index);
        }
        self.set("/blacklist", Value::Array(entries))
    }
}

/// Sets a value at a JSON pointer, creating objects on the way
fn set_pointer(json: &mut Value, pointer: &str, value: Value) {
    let mut target = json;
    let keys: Vec<&str> = pointer.split('/').skip(1).collect();
    for (i, key) in keys.iter().enumerate() {
        if !target.is_object() {
            *target = Value::Object(Default::default());
        }
        let object = target.as_object_mut().expect("just made an object");
        if i == keys.len() - 1 {
            object.insert((*key).to_string(), value);
            return;
        }
        target = object.entry((*key).to_string()).or_insert(Value::Object(Default::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn program_folder(name: &str) -> PathBuf {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("keykind_settings_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for file in ["config.default.json", "layouts.json", "keysymdef.h"] {
            fs::copy(repo.join(file), dir.join(file)).unwrap();
        }
        dir
    }

    #[test]
    fn changes_are_written_to_config_json() {
        let dir = program_folder("write");
        fs::write(dir.join("config.json"), r#"{ "standaloneLayout": "Bone" }"#).unwrap();

        let mut settings = Settings::load(&dir, None, &Install::default()).unwrap();
        assert!(settings.layouts.iter().any(|layout| layout.name == "Noted" && layout.dll_name.as_deref() == Some("kbdnoted.dll")));
        assert_eq!(settings.standalone_layout().map(|i| settings.layouts[i].name.as_str()), Some("Bone"));
        assert!(settings.flag("/autoNumlock"));

        // Setting the current value changes nothing and writes nothing
        let before = fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!settings.set("/autoNumlock", Value::Bool(true)).unwrap());
        assert_eq!(fs::read_to_string(dir.join("config.json")).unwrap(), before);
        assert!(settings.set("/autoNumlock", Value::Bool(false)).unwrap());
        settings.set("/osk/homeMark", Value::String("ring".into())).unwrap();
        settings.set("/hotkeys/toggleOSK", Value::String("Ctrl+Alt+F12".into())).unwrap();
        settings.add_to_blacklist("^Remote Desktop").unwrap();
        let neo = settings.layouts.iter().position(|layout| layout.name == "Neo").unwrap();
        settings.set_standalone_layout(neo).unwrap();

        // What Keykind reads at its next start or reload
        let config = config::load(&dir, None, &Install::default()).unwrap().config;
        assert!(!config.auto_numlock);
        assert_eq!(config.standalone_layout, "Neo");
        assert_eq!(config.osk.options.home_mark, crate::osk::HomeMark::Ring);
        assert_eq!(config.hotkeys.toggle_osk.map(|h| h.vk), Some(0x7B));
        assert!(config.blacklist[0].is_match("Remote Desktop Connection"));

        settings.remove_from_blacklist(0).unwrap();
        assert!(settings.blacklist().is_empty());
        assert!(settings.set_standalone_layout(999).is_err());

        // The user's own layouts are listed after the shipped ones and marked
        fs::write(dir.join(user_layouts::LAYOUTS_FILE), r#"{ "layouts": [{ "name": "Neo", "letters": "Bone", "layersFrom": "Neo" }, { "name": "Tiny Own", "letters": "Bone", "layersFrom": "Neo" }] }"#).unwrap();
        let settings = Settings::load(&dir, None, &Install::default()).unwrap();
        let own: Vec<&str> = settings.layouts.iter().filter(|layout| layout.own).map(|layout| layout.name.as_str()).collect();
        assert_eq!(own, ["Neo (2)", "Tiny Own"]);
        assert!(!settings.layouts[0].own);
        assert_eq!(settings.own_error, None);

        // A broken file gives a notice, with the position for bad JSON, and no own layouts
        fs::write(dir.join(user_layouts::LAYOUTS_FILE), "{ \"layouts\": [").unwrap();
        let settings = Settings::load(&dir, None, &Install::default()).unwrap();
        assert!(settings.own_error.as_deref().unwrap().contains("line 1 column"), "{:?}", settings.own_error);
        assert!(settings.layouts.iter().all(|layout| !layout.own));
        fs::write(dir.join(user_layouts::LAYOUTS_FILE), r#"{ "layouts": [{ "name": "Bad", "letters": "Nope", "layersFrom": "Neo" }] }"#).unwrap();
        let settings = Settings::load(&dir, None, &Install::default()).unwrap();
        assert!(settings.own_error.as_deref().unwrap().contains("Nope"), "{:?}", settings.own_error);
        assert!(settings.layouts.iter().all(|layout| !layout.own));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn start_at_sign_in_follows_the_installer_until_chosen() {
        let dir = program_folder("sign_in");
        let appdata = dir.join("appdata");
        let entry = pages::Page::General.entries().iter().find(|e| matches!(e, Entry::Setting(s) if s.pointer == START_AT_SIGN_IN)).unwrap();
        let Entry::Setting(setting) = entry else { unreachable!() };
        let install = Install { dir: Some(dir.clone()), autostart: true, new_accounts: false, ..Install::default() };
        let mut settings = Settings::load(&dir, Some(&appdata), &install).unwrap();
        assert!(settings.shows(entry) && !settings.is_on(setting));
        // The switch reporting what it shows is no choice
        assert!(!settings.set(START_AT_SIGN_IN, Value::Bool(false)).unwrap());
        assert!(!settings.path().exists());
        assert!(settings.set(START_AT_SIGN_IN, Value::Bool(true)).unwrap());
        assert!(settings.is_on(setting) && config::starts_at_sign_in(&dir, Some(&appdata), &install));
        // Switched off again it stays the account's own choice
        assert!(settings.set(START_AT_SIGN_IN, Value::Bool(false)).unwrap());
        assert_eq!(settings.config().start_at_sign_in, Some(false));

        // Reading again finds the shipped files, although config.json is in another folder
        fs::write(settings.path(), r#"{ "startAtSignIn": true }"#).unwrap();
        let settings = settings.reload(Some(&appdata)).unwrap();
        assert!(settings.is_on(setting));

        let portable = Settings::load(&dir, None, &Install::default()).unwrap();
        assert!(!portable.shows(entry));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn updates_set_by_an_administrator_cant_be_changed() {
        let dir = program_folder("policy");
        fs::write(dir.join("config.json"), r#"{ "updates": { "check": "daily", "action": "installNow" } }"#).unwrap();
        let mut settings = Settings::load(&dir, None, &Install { updates: Some(UpdatePolicy::Notify), ..Install::default() }).unwrap();
        assert!(settings.fixed(&UPDATE_ACTION) && !settings.fixed(&UPDATE_CHECK) && settings.may_update());
        assert_eq!(settings.choice(&UPDATE_ACTION), UPDATE_ACTION.choice_of(&Value::from("notify")));
        assert_eq!(settings.config().update_action, crate::update::UpdateAction::Notify);
        assert!(!settings.set(UPDATE_ACTION.pointer, Value::from("download")).unwrap());
        assert!(settings.set(UPDATE_CHECK.pointer, Value::from("monthly")).unwrap());
        // The account's own choice is still there for when the administrator lets go
        assert!(fs::read_to_string(settings.path()).unwrap().contains("installNow"));

        let settings = Settings::load(&dir, None, &Install { updates: Some(UpdatePolicy::Off), ..Install::default() }).unwrap();
        assert!(settings.fixed(&UPDATE_CHECK) && !settings.may_update());
        assert_eq!(settings.choice(&UPDATE_CHECK), UPDATE_CHECK.choice_of(&Value::from("never")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_changes_are_refused_and_not_saved() {
        let dir = program_folder("refuse");
        let mut settings = Settings::load(&dir, None, &Install::default()).unwrap();
        let before = fs::read_to_string(dir.join("config.default.json")).unwrap();

        assert!(settings.set("/hotkeys/toggleOSK", Value::String("Hyper+F1".into())).unwrap_err().contains("Hyper"));
        assert!(settings.add_to_blacklist("(").is_err());
        // Nothing was written, and the settings in memory are unchanged
        assert!(!dir.join("config.json").exists());
        assert!(settings.blacklist().is_empty());
        assert_eq!(fs::read_to_string(dir.join("config.default.json")).unwrap(), before);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_setting_on_every_page_can_be_set_and_read_back() {
        use pages::{Kind, Page};
        let dir = program_folder("pages");
        let mut settings = Settings::load(&dir, None, &Install::default()).unwrap();
        let all: Vec<Setting> = Page::ALL.iter().flat_map(|page| page.entries()).filter_map(|entry| match entry {
            Entry::Setting(setting) => Some(*setting),
            _ => None,
        }).collect();
        assert_eq!(all.len(), 24);
        for setting in all {
            let key = setting.key;
            match setting.kind {
                Kind::Toggle(_) => {
                    for on in [true, false, true] {
                        settings.set(setting.pointer, setting.toggled(on)).unwrap_or_else(|e| panic!("{key}: {e}"));
                        assert_eq!(settings.is_on(&setting), on, "{key}");
                    }
                }
                Kind::Choice { choices, default, .. } => {
                    assert!(settings.choice(&setting).is_some() || default.is_none(), "{key}: the default config has no known choice");
                    for i in 0..choices.len() {
                        settings.set(setting.pointer, setting.chosen(i).unwrap()).unwrap_or_else(|e| panic!("{key}: {e}"));
                        assert_eq!(settings.choice(&setting), Some(i), "{key}");
                    }
                    assert_eq!(setting.choice_labels(Language::English).len(), choices.len());
                }
                Kind::Number { min, max, .. } => {
                    for shown in [min, max, (min + max) / 2.0] {
                        let value = setting.number(shown).unwrap();
                        settings.set(setting.pointer, value).unwrap_or_else(|e| panic!("{key}: {e}"));
                        assert!((settings.number(&setting) - shown).abs() <= 5.0, "{key}: {shown}");
                    }
                    assert_eq!(setting.number(f64::NAN), None);
                    assert_eq!(setting.number(max + 1000.0), setting.number(max));
                }
                Kind::Hotkey => {
                    settings.set(setting.pointer, setting.hotkey(" Ctrl+Alt+F11 ")).unwrap_or_else(|e| panic!("{key}: {e}"));
                    assert_eq!(settings.string(setting.pointer), "Ctrl+Alt+F11");
                    settings.set(setting.pointer, setting.hotkey("  ")).unwrap();
                    assert!(settings.value(setting.pointer).is_null());
                }
            }
        }
        // The opacity is shown in percent on steps of 5 and stored as a fraction
        let opacity = Page::Osk.entries().iter().find_map(|entry| match entry {
            Entry::Setting(setting) if setting.key == "opacity" => Some(*setting),
            _ => None,
        }).unwrap();
        assert_eq!(opacity.number(73.0), Some(Value::from(0.75)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn onboarding_steps_go_forward_and_back() {
        use onboarding::Step;
        let mut step = Step::Layout;
        for number in 1..=Step::COUNT {
            assert_eq!(step.number(), number);
            step = step.next();
        }
        assert_eq!(step, Step::Try);
        assert_eq!(Step::Try.back().back().back().back(), Step::Layout);
    }

    #[test]
    fn invalid_settings_are_not_shown() {
        let dir = program_folder("invalid");
        fs::write(dir.join("config.json"), r#"{ "autoNumlock": "yes" }"#).unwrap();
        assert!(Settings::load(&dir, None, &Install::default()).err().unwrap().contains("autoNumlock"));
        fs::remove_dir_all(dir).unwrap();
    }
}
