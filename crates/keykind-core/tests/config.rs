mod common;

use std::fs;
use std::path::PathBuf;

use common::repo_file;
use keykind_core::config::{config_dir, hotkey_mods, load, locate_config_dir, merge, read_json, starts_at_sign_in, AppearanceSetting, Config, Hotkey, Install, Renderer};
use keykind_core::osk::HomeMark;
use keykind_core::keys::{vk, Scancode};
use keykind_core::localization::Language;
use serde_json::{json, Value};

fn defaults() -> Value {
    read_json(&repo_file("config.default.json"), Language::English).unwrap()
}

/// A fresh directory under the system temp directory
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("keykind_test_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn shipped_defaults() {
    let config = Config::from_json(&defaults()).unwrap();
    assert!(config.standalone_mode);
    assert_eq!(config.standalone_layout, "Neo");
    assert_eq!(config.language, Language::German);
    assert_eq!(config.debug_log_retention_days, 7);
    assert_eq!(config.hotkeys.toggle_activation, Some(Hotkey { modifiers: hotkey_mods::NOREPEAT | hotkey_mods::SHIFT, vk: 0x13 }));
    assert_eq!(config.hotkeys.toggle_osk, None);
    assert_eq!(config.mirror_key, Scancode::new(0x39, false));
    assert_eq!(config.mirror_map[&Scancode::new(0x02, false)], Scancode::new(0x0B, false));
    assert!(config.blacklist.is_empty());
    // The shipped default theme ColorClassic shows finger zones, the numpad is hidden by default
    assert!(config.osk.options.finger_zones && !config.osk.options.numpad && config.osk.options.iso);
    assert_eq!(config.osk.appearance, AppearanceSetting::System);
    assert_eq!(config.osk.options.home_mark, HomeMark::Nub);
}

#[test]
fn shipped_example_configs_apply() {
    for name in ["config.neo.json", "config.bone.json", "config.3l.json", "config.neoqwertz.json", "config.noted.json"] {
        let mut json = defaults();
        merge(&read_json(&repo_file(name), Language::English).unwrap(), &mut json);
        Config::from_json(&json).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn user_settings_override_defaults() {
    let mut json = defaults();
    let user = json!({
        "language": "english",
        "osk": { "numpad": false },
        "oneHandedMode": { "mirrorMap": { "10": "19" } },
        "blacklist": [{ "windowTitle": "^Remote Desktop" }],
        "unknownSetting": 1,
    });
    merge(&user, &mut json);

    // Nested objects are merged, the mirror map is replaced
    assert_eq!(json["osk"]["numpad"], false);
    assert_eq!(json["osk"]["layout"], "iso");
    assert_eq!(json["oneHandedMode"]["mirrorMap"].as_object().unwrap().len(), 1);
    assert_eq!(json["oneHandedMode"]["mirrorKey"], "39");
    assert_eq!(json["unknownSetting"], 1);

    let config = Config::from_json(&json).unwrap();
    assert_eq!(config.language, Language::English);
    assert!(config.blacklist[0].is_match("Remote Desktop Connection"));
    assert!(!config.blacklist[0].is_match("Notepad - Remote Desktop"));
}

#[test]
fn invalid_settings_give_helpful_errors() {
    let error = |user: Value| {
        let mut json = defaults();
        merge(&user, &mut json);
        Config::from_json(&json).unwrap_err()
    };
    assert!(error(json!({ "language": "klingon" })).contains("language"));
    assert!(error(json!({ "language": "english", "autoNumlock": "yes" })).contains("autoNumlock"));
    assert!(error(json!({ "language": "english", "hotkeys": { "toggleOSK": "Hyper+F1" } })).contains("Hyper"));
    assert!(error(json!({ "language": "english", "blacklist": [{ "title": "x" }] })).contains("windowTitle"));
    assert!(error(json!({ "language": "english", "blacklist": [{ "windowTitle": "(" }] })).contains("'('"));
    assert!(error(json!({ "language": "german", "oneHandedMode": { "mirrorKey": "space" } })).contains("ungültigen Wert"));
    assert!(error(json!({ "language": "english", "osk": { "theme": "Rainbow" } })).contains("osk/theme"));
    assert!(error(json!({ "language": "english", "osk": { "homeMark": "star" } })).contains("osk/homeMark"));
    assert!(error(json!({ "language": "english", "osk": { "opacity": 0.05 } })).contains("osk/opacity"));
    assert!(error(json!({ "language": "english", "osk": { "opacity": "half" } })).contains("osk/opacity"));
}

#[test]
fn osk_opacity_is_optional() {
    assert_eq!(Config::from_json(&defaults()).unwrap().osk.opacity, 1.0);
    let mut json = defaults();
    merge(&json!({ "osk": { "opacity": 0.6 } }), &mut json);
    assert_eq!(Config::from_json(&json).unwrap().osk.opacity, 0.6);
}

#[test]
fn renderer_is_software_unless_chosen() {
    assert_eq!(Config::from_json(&defaults()).unwrap().renderer, Renderer::Software);
    let mut json = defaults();
    json.as_object_mut().unwrap().remove("renderer");
    assert_eq!(Config::from_json(&json).unwrap().renderer, Renderer::Software);
    merge(&json!({ "renderer": "Hardware" }), &mut json);
    assert_eq!(Config::from_json(&json).unwrap().renderer, Renderer::Hardware);
    merge(&json!({ "language": "english", "renderer": "gpu" }), &mut json);
    assert!(Config::from_json(&json).unwrap_err().contains("renderer"));
}

#[test]
fn hotkeys() {
    let parse = |spec| Hotkey::parse(spec, Language::English);
    let hotkey = parse("ctrl + alt + F12").unwrap();
    assert_eq!(hotkey.modifiers, hotkey_mods::NOREPEAT | hotkey_mods::CONTROL | hotkey_mods::ALT);
    assert_eq!(hotkey.vk, 0x7B);
    assert_eq!(hotkey.label(Language::German), "Strg+Alt+F12");
    assert_eq!(parse("Win+Shift+a").unwrap().label(Language::English), "Win+Shift+A");
    assert_eq!(parse("Shift+Pause").unwrap().label(Language::English), "Shift+Pause");
    assert_eq!(parse("Pause").unwrap().vk, 0x13);
    assert_eq!(parse("Win+Left").unwrap().vk, vk::LEFT);
    assert!(parse("Ctrl+Nope").unwrap_err().contains("Nope"));
}

#[test]
fn config_dir_prefers_the_program_folder() {
    let root = temp_dir("config_dir");
    let (exe, appdata) = (root.join("exe"), root.join("appdata"));
    fs::create_dir_all(&exe).unwrap();

    // Writable program folder without any config.json: portable install
    assert_eq!(config_dir(&exe, Some(&appdata), &Install::default()).unwrap(), exe);
    // An existing config.json in %APPDATA% wins over a writable program folder
    fs::create_dir_all(appdata.join("Keykind")).unwrap();
    fs::write(appdata.join("Keykind").join("config.json"), "{}").unwrap();
    assert_eq!(config_dir(&exe, Some(&appdata), &Install::default()).unwrap(), appdata.join("Keykind"));
    // ... unless the program folder has one too
    fs::write(exe.join("config.json"), "{}").unwrap();
    assert_eq!(config_dir(&exe, Some(&appdata), &Install::default()).unwrap(), exe);

    // A program folder that can't be written (here: doesn't exist) falls back to %APPDATA%, which is created
    let fresh_appdata = root.join("fresh");
    assert_eq!(config_dir(&root.join("missing"), Some(&fresh_appdata), &Install::default()).unwrap(), fresh_appdata.join("Keykind"));
    assert!(fresh_appdata.join("Keykind").is_dir());
    fs::remove_dir_all(root).unwrap();
}

/// %APPDATA%\ReNeo with settings, an imported layout and its compose module, like ReNeo 2.0 left them
fn old_reneo_settings(appdata: &std::path::Path) {
    let old = appdata.join("ReNeo");
    fs::create_dir_all(old.join("user-compose")).unwrap();
    fs::write(old.join("config.json"), r#"{"language": "english"}"#).unwrap();
    fs::write(old.join("user-layouts.json"), "[]").unwrap();
    fs::write(old.join("osk-window.json"), r#"{"x": 5}"#).unwrap();
    fs::write(old.join("user-compose").join("Mine.module"), "<a> <b> : \"c\"\n").unwrap();
}

#[test]
fn reneo_settings_are_copied_once() {
    let root = temp_dir("migration");
    let (exe, appdata) = (root.join("missing"), root.join("appdata"));
    old_reneo_settings(&appdata);

    let (dir, note) = locate_config_dir(&exe, Some(&appdata), &Install::default()).unwrap();
    assert_eq!(dir, appdata.join("Keykind"));
    assert!(note.unwrap().starts_with("Copied the settings of ReNeo"));
    assert_eq!(fs::read_to_string(dir.join("config.json")).unwrap(), r#"{"language": "english"}"#);
    assert_eq!(fs::read_to_string(dir.join("user-layouts.json")).unwrap(), "[]");
    assert!(dir.join("user-compose").join("Mine.module").is_file());
    assert_eq!(fs::read_to_string(dir.join("osk-window.json")).unwrap(), r#"{"x": 5}"#);
    // The old folder stays
    assert!(appdata.join("ReNeo").join("config.json").is_file());

    // Keykind's own settings are never overwritten again
    fs::write(dir.join("config.json"), "{}").unwrap();
    assert_eq!(locate_config_dir(&exe, Some(&appdata), &Install::default()).unwrap(), (dir.clone(), None));
    assert_eq!(fs::read_to_string(dir.join("config.json")).unwrap(), "{}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reneo_settings_are_used_by_a_writable_program_folder_too() {
    // Without the copy a writable program folder would start without settings (portable install)
    let root = temp_dir("migration_writable");
    let (exe, appdata) = (root.join("exe"), root.join("appdata"));
    fs::create_dir_all(&exe).unwrap();
    old_reneo_settings(&appdata);
    assert_eq!(locate_config_dir(&exe, Some(&appdata), &Install::default()).unwrap().0, appdata.join("Keykind"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn portable_settings_need_no_copy() {
    let root = temp_dir("migration_portable");
    let (exe, appdata) = (root.join("exe"), root.join("appdata"));
    fs::create_dir_all(&exe).unwrap();
    fs::write(exe.join("config.json"), "{}").unwrap();
    old_reneo_settings(&appdata);
    assert_eq!(locate_config_dir(&exe, Some(&appdata), &Install::default()).unwrap(), (exe, None));
    assert!(!appdata.join("Keykind").exists());
    // Nothing to copy from either
    let empty = root.join("empty");
    assert_eq!(locate_config_dir(&root.join("missing"), Some(&empty), &Install::default()).unwrap(), (empty.join("Keykind"), None));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn load_writes_the_combined_settings_back() {
    let exe = temp_dir("load");
    fs::copy(repo_file("config.default.json"), exe.join("config.default.json")).unwrap();
    fs::write(exe.join("config.json"), r#"{ "language": "english", "autoNumlock": false }"#).unwrap();

    let loaded = load(&exe, None, &Install::default()).unwrap();
    assert_eq!(loaded.dir, exe);
    assert!(loaded.write_error.is_none());
    assert!(!loaded.config.auto_numlock);

    let written = fs::read_to_string(exe.join("config.json")).unwrap();
    assert!(written.contains("\n    \"standaloneLayout\": \"Neo\""), "{written}");
    assert!(written.contains("\"autoNumlock\": false"));
    // Keys keep the order of config.default.json
    assert!(written.find("standaloneLayout").unwrap() < written.find("oneHandedMode").unwrap());

    fs::write(exe.join("config.json"), "{ broken").unwrap();
    assert!(load(&exe, None, &Install::default()).unwrap_err().contains("config.json"));
    fs::remove_dir_all(exe).unwrap();
}

#[test]
fn the_first_start_is_noticed_once() {
    let exe = temp_dir("first");
    fs::copy(repo_file("config.default.json"), exe.join("config.default.json")).unwrap();
    // No config.json yet: first start, and the defaults are written
    assert!(load(&exe, None, &Install::default()).unwrap().first_start);
    assert!(exe.join("config.json").is_file());
    assert!(!load(&exe, None, &Install::default()).unwrap().first_start);
    fs::remove_dir_all(exe).unwrap();
}

#[test]
fn portable_mode_never_applies_to_program_files() {
    use keykind_core::config::portable_install_allowed as allowed;
    use std::path::{Path, PathBuf};
    let pf = [PathBuf::from(r"C:\Program Files"), PathBuf::from(r"C:\Program Files (x86)")];
    assert!(!allowed(Path::new(r"C:\Program Files\Keykind"), &pf));
    assert!(!allowed(Path::new(r"c:\program files (x86)\Keykind\"), &pf));
    assert!(!allowed(Path::new(r"C:\Program Files"), &pf));
    assert!(allowed(Path::new(r"C:\Program Files Portable\Keykind"), &pf));
    assert!(allowed(Path::new(r"D:\Tools\Keykind"), &pf));
    assert!(allowed(Path::new(r"C:\Program Files\Keykind"), &[]));
}

/// A layout renamed in layouts.json stays selected when config.json still has its old name
#[test]
fn old_layout_names_still_select_the_layout() {
    let old = "Colemak-DH ISO + Neo-Ebenen (Mod4 rechts)";
    let new = "Colemak-DH ISO + Neo-Ebenen";
    let mut json = defaults();
    let user = json!({
        "standaloneLayout": old,
        "shortcuts": { old: "position" },
        "keyboards": { "devices": [{ "name": "Mine", "match": { "vid": "1D50" }, "rule": "keykind", "layout": old }] },
    });
    merge(&user, &mut json);
    let config = Config::from_json(&json).unwrap();
    assert_eq!(config.standalone_layout, new);
    assert_eq!(config.shortcuts.get(new), Some(&keykind_core::layout::Shortcuts::Position));
    assert_eq!(config.keyboards.devices[0].layout.as_deref(), Some(new));
}

/// "Mine" means the order of April 2022 now. Settings from before keep the old one, and only once: choosing the new
/// one later sticks.
#[test]
fn settings_from_before_the_new_mine_keep_the_old_letters() {
    let dir = temp_dir("mine");
    fs::copy(repo_file("config.neo.json"), dir.join("config.default.json")).unwrap();
    let file = dir.join("config.json");
    let load = || load(&dir, None, &Install::default()).unwrap().config;
    let old = json!({
        "standaloneLayout": "Mine",
        "shortcuts": { "Mine": "position", "Bone": "position" },
        "keyboards": { "devices": [{ "name": "Mine", "match": { "vid": "1D50" }, "rule": "keykind", "layout": "Mine" }] },
    });
    fs::write(&file, old.to_string()).unwrap();
    for _ in 0..2 {
        let config = load();
        assert_eq!(config.standalone_layout, "Mine (bis 2022)");
        assert_eq!(config.keyboards.devices[0].layout.as_deref(), Some("Mine (bis 2022)"));
        assert_eq!(config.shortcuts.len(), 2);
        assert!(config.shortcuts.contains_key("Mine (bis 2022)"));
    }
    let mut saved: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    // The keyboard's own name is the user's
    assert_eq!(saved["keyboards"]["devices"][0]["name"], "Mine");
    saved["standaloneLayout"] = "Mine".into();
    fs::write(&file, saved.to_string()).unwrap();
    assert_eq!(load().standalone_layout, "Mine");

    // The settings window can be the first to see old settings, and new ones start with the new version
    for user in [Some(old.to_string()), None] {
        let _ = fs::remove_file(&file);
        if let Some(user) = &user {
            fs::write(&file, user).unwrap();
        }
        fs::copy(repo_file("layouts.json"), dir.join("layouts.json")).unwrap();
        let mut settings = keykind_core::settings::Settings::load(&dir, None, &Install::default()).unwrap();
        assert_eq!(settings.string("/standaloneLayout"), if user.is_some() { "Mine (bis 2022)" } else { "Neo" });
        settings.set("/standaloneLayout", "Mine".into()).unwrap();
        assert_eq!(load().standalone_layout, "Mine");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// The values an installer writes, for the folder `dir`
fn installed(dir: &std::path::Path, new_accounts: &str, enabled: &str) -> Install {
    let dir = dir.display().to_string();
    let install = Install::from_values(std::path::Path::new(&dir.to_uppercase()), |name| match name {
        "InstallDir" => Some(format!("{dir}\\")),
        "Family" => Some("Bone".into()),
        "NewAccounts" => Some(new_accounts.into()),
        "EnabledAccounts" => Some(enabled.into()),
        _ => None,
    });
    Install { account: Some("S-1-5-21-1-2-3-1001".into()), ..install.unwrap() }
}

#[test]
fn installer_values_only_count_for_their_folder() {
    use std::path::Path;
    let values = |family: &'static str| move |name: &str| match name {
        "InstallDir" => Some(r"C:\Program Files\Keykind\".to_string()),
        "Family" => Some(family.to_string()),
        _ => None,
    };
    let install = Install::from_values(Path::new(r"c:\program files\keykind"), values("Bone")).unwrap();
    assert_eq!(install.family.as_deref(), Some("Bone"));
    // Missing values lock nobody out
    assert!(install.autostart && install.new_accounts && install.starts_for_account());
    assert_eq!(Install::from_values(Path::new(r"D:\Tools\Keykind"), values("Bone")), None);
    assert_eq!(Install::from_values(Path::new(r"C:\Program Files\Keykind"), |_| None), None);
    // The family becomes a file name, so nothing that leaves the folder
    let install = Install::from_values(Path::new(r"C:\Program Files\Keykind"), values(r"..\x")).unwrap();
    assert!(install.defaults_file(Path::new("missing")).ends_with("families/Neo.json"));
}

#[test]
fn an_account_chooses_before_the_installer_does() {
    let root = temp_dir("sign_in");
    let (exe, appdata) = (root.join("exe"), root.join("appdata"));
    fs::create_dir_all(&exe).unwrap();
    old_reneo_settings(&appdata);
    let starts = |install: &Install| starts_at_sign_in(&exe, Some(&appdata), install);

    // Not chosen: the installer's list of accounts, then its default for the others
    assert!(starts(&installed(&exe, "on", "")));
    assert!(!starts(&installed(&exe, "off", "")));
    assert!(!starts(&installed(&exe, "OFF", "S-1-5-21-1-2-3-1002")));
    assert!(starts(&installed(&exe, "off", "S-1-5-21-1-2-3-1002; s-1-5-21-1-2-3-1001")));
    assert!(starts(&Install::default()));
    // Asking wrote nothing: no settings folder, no copy of ReNeo's settings, nothing next to the program
    assert!(!appdata.join("Keykind").exists());
    assert_eq!(fs::read_dir(&exe).unwrap().count(), 0);

    let own = appdata.join("Keykind");
    fs::create_dir_all(&own).unwrap();
    for (json, with_default_on, with_default_off) in [
        (r#"{ "startAtSignIn": true }"#, true, true),
        (r#"{ "startAtSignIn": false }"#, false, false),
        (r#"{ "startAtSignIn": null }"#, true, false),
        ("{}", true, false),
        ("{ broken", true, false),
    ] {
        fs::write(own.join("config.json"), json).unwrap();
        assert_eq!(starts(&installed(&exe, "on", "")), with_default_on, "{json}");
        assert_eq!(starts(&installed(&exe, "off", "")), with_default_off, "{json}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn installed_copies_keep_settings_in_appdata_and_not_chosen_stays_so() {
    let root = temp_dir("installed");
    let (exe, appdata) = (root.join("exe"), root.join("appdata"));
    fs::create_dir_all(exe.join("families")).unwrap();
    // The MSI ships every family's defaults and records the picked one
    fs::copy(repo_file("config.bone.json"), exe.join("families").join("Bone.json")).unwrap();

    let loaded = load(&exe, Some(&appdata), &installed(&exe, "on", "")).unwrap();
    // Although the program folder is writable
    assert_eq!(loaded.dir, appdata.join("Keykind"));
    assert_eq!(loaded.config.standalone_layout, "Bone");
    assert_eq!(loaded.config.start_at_sign_in, None);
    assert!(fs::read_to_string(loaded.dir.join("config.json")).unwrap().contains("\"startAtSignIn\": null"));
    fs::remove_dir_all(root).unwrap();
}
