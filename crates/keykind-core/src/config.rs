//! Settings: config.default.json (shipped) with the user's config.json on top.
//!
//! Ported from `initialize`, `parseHotkey` and `determineConfigDir` (source/app.d). Like the D version, the
//! combined settings are written back to config.json, so users see every setting there.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::Value;

use crate::keys::{vk, Scancode};
use crate::layout::{current_layout_name, Shortcuts};
use crate::localization::{text, Language, Text};
use crate::osk::{HomeMark, OskOptions};
use crate::update::{CheckInterval, UpdateAction, UpdatePolicy};

// ─── Hotkeys ───────────────────────────────────────────────────────────────────

/// Modifier flags of `RegisterHotKey`
pub mod hotkey_mods {
    pub const ALT: u32 = 0x1;
    pub const CONTROL: u32 = 0x2;
    pub const SHIFT: u32 = 0x4;
    pub const WIN: u32 = 0x8;
    pub const NOREPEAT: u32 = 0x4000;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    /// [`hotkey_mods`] flags, always including `NOREPEAT`
    pub modifiers: u32,
    pub vk: u16,
}

impl Hotkey {
    /// Parses "Shift+Pause", "Ctrl+Alt+F12", "Win+A", case insensitive
    pub fn parse(spec: &str, language: Language) -> Result<Hotkey, String> {
        let mut modifiers = hotkey_mods::NOREPEAT;
        let parts: Vec<&str> = spec.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last().ok_or_else(|| text(language, Text::ErrorInvalidHotkeyKey, &[&spec]))?;
        for part in mods {
            modifiers |= match part.to_ascii_uppercase().as_str() {
                "SHIFT" => hotkey_mods::SHIFT,
                "CTRL" => hotkey_mods::CONTROL,
                "ALT" => hotkey_mods::ALT,
                "WIN" => hotkey_mods::WIN,
                _ => return Err(text(language, Text::ErrorInvalidHotkeyModifier, &[part])),
            };
        }
        let name = key.to_ascii_uppercase();
        let code = vk::parse(&format!("VK_{name}"))
            .or_else(|| vk::parse(&format!("VK_KEY_{name}")))
            .ok_or_else(|| text(language, Text::ErrorInvalidHotkeyKey, &[key]))?;
        Ok(Hotkey { modifiers, vk: code })
    }

    /// Label for menus, e.g. "Strg+Alt+F12"
    pub fn label(&self, language: Language) -> String {
        let mut label = String::new();
        if self.modifiers & hotkey_mods::WIN != 0 {
            label.push_str("Win+");
        }
        if self.modifiers & hotkey_mods::CONTROL != 0 {
            label.push_str(language.ctrl_name());
            label.push('+');
        }
        if self.modifiers & hotkey_mods::ALT != 0 {
            label.push_str("Alt+");
        }
        if self.modifiers & hotkey_mods::SHIFT != 0 {
            label.push_str("Shift+");
        }
        let name = vk::name(self.vk).unwrap_or("?");
        let name = name.strip_prefix("KEY_").unwrap_or(name);
        let mut chars = name.chars();
        if let Some(first) = chars.next() {
            label.push(first);
            label.push_str(&chars.as_str().to_ascii_lowercase());
        }
        label
    }
}

// ─── Settings ──────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Hotkeys {
    pub toggle_activation: Option<Hotkey>,
    pub toggle_osk: Option<Hotkey>,
    pub toggle_osk_evade: Option<Hotkey>,
    pub toggle_one_handed_mode: Option<Hotkey>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub standalone_mode: bool,
    /// Name of the layout used in standalone mode
    pub standalone_layout: String,
    pub language: Language,
    pub filter_neo_modifiers: bool,
    pub auto_numlock: bool,
    pub enable_mod4_lock: bool,
    pub warn_unprotected_installation: bool,
    /// Whether Keykind runs for this account when it's started at sign-in. `None`: the account hasn't chosen, the
    /// installer's default holds ([`Install::starts_for_account`]).
    pub start_at_sign_in: Option<bool>,
    /// Automatic updates: how often to look and what to do with a new version
    pub update_check: CheckInterval,
    pub update_action: UpdateAction,
    pub debug_log_retention_days: u32,
    /// How the on-screen keyboard and the flyout are drawn
    pub renderer: Renderer,
    pub osk: OskConfig,
    pub hotkeys: Hotkeys,
    /// The hook is bypassed in windows whose title matches one of these
    pub blacklist: Vec<Regex>,
    pub mirror_key: Scancode,
    pub mirror_map: HashMap<Scancode, Scancode>,
    /// Rules per keyboard (optional section)
    pub keyboards: crate::keyboards::KeyboardRules,
    /// Per layout name: shortcuts by letter or by position, overriding layouts.json (optional)
    pub shortcuts: HashMap<String, Shortcuts>,
}

impl Config {
    /// Reads the combined settings. Errors name the setting, in the configured language.
    pub fn from_json(json: &Value) -> Result<Config, String> {
        let language = json.get("language").and_then(Value::as_str).and_then(Language::parse).ok_or_else(|| invalid(Language::default(), "language"))?;
        let get = |path: &str| -> Result<&Value, String> {
            path.split('/').try_fold(json, |value, key| value.get(key)).ok_or_else(|| invalid(language, path))
        };
        let boolean = |path: &str| get(path)?.as_bool().ok_or_else(|| invalid(language, path));
        let string = |path: &str| get(path)?.as_str().ok_or_else(|| invalid(language, path));
        let scancode = |path: &str, value: &Value| {
            value.as_str().and_then(|text| Scancode::parse(text).ok()).ok_or_else(|| invalid(language, path))
        };
        // A hotkey can be null: the user doesn't want one
        let hotkey = |path: &str| -> Result<Option<Hotkey>, String> {
            match get(path)? {
                Value::Null => Ok(None),
                Value::String(spec) => Hotkey::parse(spec, language).map(Some),
                _ => Err(invalid(language, path)),
            }
        };

        let mut blacklist = Vec::new();
        for entry in get("blacklist")?.as_array().ok_or_else(|| invalid(language, "blacklist"))? {
            let pattern = entry
                .get("windowTitle")
                .and_then(Value::as_str)
                .ok_or_else(|| text(language, Text::ErrorBlacklistMustContainWindowTitle, &[]))?;
            let regex = Regex::new(pattern).map_err(|e| text(language, Text::ErrorInvalidBlacklistPattern, &[&pattern, &e]))?;
            blacklist.push(regex);
        }

        let mut mirror_map = HashMap::new();
        let map = get("oneHandedMode/mirrorMap")?.as_object().ok_or_else(|| invalid(language, "oneHandedMode/mirrorMap"))?;
        for (from, to) in map {
            let from_scan = Scancode::parse(from).map_err(|_| invalid(language, "oneHandedMode/mirrorMap"))?;
            mirror_map.insert(from_scan, scancode("oneHandedMode/mirrorMap", to)?);
        }

        let retention = get("debugLogRetentionDays")?.as_u64().and_then(|days| u32::try_from(days).ok());
        Ok(Config {
            standalone_mode: boolean("standaloneMode")?,
            standalone_layout: current_layout_name(string("standaloneLayout")?).to_string(),
            language,
            filter_neo_modifiers: boolean("filterNeoModifiers")?,
            auto_numlock: boolean("autoNumlock")?,
            enable_mod4_lock: boolean("enableMod4Lock")?,
            warn_unprotected_installation: boolean("warnUnprotectedInstallation")?,
            start_at_sign_in: match json.get("startAtSignIn") {
                None | Some(Value::Null) => None,
                Some(value) => Some(value.as_bool().ok_or_else(|| invalid(language, "startAtSignIn"))?),
            },
            // Optional, like everything the D version doesn't know ("darkMenus" of the old tray menu is ignored)
            update_check: match json.pointer("/updates/check") {
                None => CheckInterval::default(),
                Some(value) => value.as_str().and_then(CheckInterval::parse).ok_or_else(|| invalid(language, "updates/check"))?,
            },
            update_action: match json.pointer("/updates/action") {
                None => UpdateAction::default(),
                Some(value) => value.as_str().and_then(UpdateAction::parse).ok_or_else(|| invalid(language, "updates/action"))?,
            },
            debug_log_retention_days: retention.ok_or_else(|| invalid(language, "debugLogRetentionDays"))?,
            renderer: match json.get("renderer") {
                None => Renderer::default(),
                Some(value) => value.as_str().and_then(Renderer::parse).ok_or_else(|| invalid(language, "renderer"))?,
            },
            osk: osk_config(get("osk")?, language)?,
            hotkeys: Hotkeys {
                toggle_activation: hotkey("hotkeys/toggleActivation")?,
                toggle_osk: hotkey("hotkeys/toggleOSK")?,
                toggle_osk_evade: hotkey("hotkeys/toggleOskEvade")?,
                toggle_one_handed_mode: hotkey("hotkeys/toggleOneHandedMode")?,
            },
            blacklist,
            mirror_key: scancode("oneHandedMode/mirrorKey", get("oneHandedMode/mirrorKey")?)?,
            mirror_map,
            keyboards: {
                let mut keyboards = crate::keyboards::parse(json.get("keyboards"), &|path| invalid(language, path))?;
                for layout in keyboards.devices.iter_mut().filter_map(|device| device.layout.as_mut()) {
                    *layout = current_layout_name(layout).to_string();
                }
                keyboards
            },
            shortcuts: match json.get("shortcuts") {
                None => HashMap::new(),
                Some(value) => value
                    .as_object()
                    .ok_or_else(|| invalid(language, "shortcuts"))?
                    .iter()
                    .map(|(name, mode)| {
                        let mode = mode.as_str().and_then(Shortcuts::parse).ok_or_else(|| invalid(language, &format!("shortcuts/{name}")))?;
                        Ok((current_layout_name(name).to_string(), mode))
                    })
                    .collect::<Result<_, String>>()?,
            },
        })
    }
}

/// Who draws the on-screen keyboard and the flyout. Either way Windows adds the backdrop and the rounded corners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// The processor: no graphics device, which saves about 30 MB (`keykind --memory-report`)
    #[default]
    Software,
    /// The graphics card
    Hardware,
}

impl Renderer {
    pub fn parse(name: &str) -> Option<Renderer> {
        match name.to_ascii_lowercase().as_str() {
            "software" => Some(Renderer::Software),
            "hardware" => Some(Renderer::Hardware),
            _ => None,
        }
    }
}

/// Light or dark on-screen keyboard
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppearanceSetting {
    /// Follow the Windows setting for apps
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OskConfig {
    pub options: OskOptions,
    pub appearance: AppearanceSetting,
    /// How opaque the window is, from `MIN_OSK_OPACITY` to 1 (fully opaque, the default)
    pub opacity: f32,
}

/// Below this the keyboard would be hard to find again
pub const MIN_OSK_OPACITY: f32 = 0.2;

/// The "osk" object. The D version reads the same keys and fails on values it doesn't know, so "theme" keeps its four
/// D values: the coloured themes mean finger zones, the plain ones not. "appearance", "homeMark", "ortholinear" and
/// "opacity" are
/// new and optional, D ignores them.
fn osk_config(json: &Value, language: Language) -> Result<OskConfig, String> {
    let get = |key: &str| json.get(key).ok_or_else(|| invalid(language, &format!("osk/{key}")));
    let boolean = |key: &str| get(key)?.as_bool().ok_or_else(|| invalid(language, &format!("osk/{key}")));
    let string = |key: &str| get(key)?.as_str().ok_or_else(|| invalid(language, &format!("osk/{key}")));
    let finger_zones = match string("theme")? {
        "ColorClassic" | "ColorGreen" => true,
        "Grey" | "NeoBlue" => false,
        _ => return Err(invalid(language, "osk/theme")),
    };
    let iso = match string("layout")?.to_ascii_lowercase().as_str() {
        "iso" => true,
        "ansi" => false,
        _ => return Err(invalid(language, "osk/layout")),
    };
    let three_modifier_names = match string("modifierNames")?.to_ascii_lowercase().as_str() {
        "standard" => false,
        "three" => true,
        _ => return Err(invalid(language, "osk/modifierNames")),
    };
    let appearance = match json.get("appearance").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
        None | Some("system") => AppearanceSetting::System,
        Some("light") => AppearanceSetting::Light,
        Some("dark") => AppearanceSetting::Dark,
        Some(_) => return Err(invalid(language, "osk/appearance")),
    };
    let ortholinear = match json.get("ortholinear") {
        None => false,
        Some(value) => value.as_bool().ok_or_else(|| invalid(language, "osk/ortholinear"))?,
    };
    let opacity = match json.get("opacity") {
        None => 1.0,
        Some(value) => value.as_f64().filter(|o| (f64::from(MIN_OSK_OPACITY)..=1.0).contains(o)).ok_or_else(|| invalid(language, "osk/opacity"))? as f32,
    };
    let home_mark = match json.get("homeMark").and_then(Value::as_str) {
        None => HomeMark::default(),
        Some(name) => HomeMark::parse(name).ok_or_else(|| invalid(language, "osk/homeMark"))?,
    };
    let options = OskOptions {
        numpad: boolean("numpad")?,
        number_row: boolean("numberRow")?,
        iso,
        ortholinear,
        three_modifier_names,
        finger_zones,
        home_mark,
        ..OskOptions::default()
    };
    Ok(OskConfig { options, appearance, opacity })
}

fn invalid(language: Language, path: &str) -> String {
    text(language, Text::ErrorInvalidSetting, &[&path])
}

/// Copies the user's settings over the defaults, recursively for objects. The mirror map is replaced as a whole, so
/// keys the user removed don't come back from the defaults.
pub fn merge(user: &Value, defaults: &mut Value) {
    let (Value::Object(user), Value::Object(defaults)) = (user, defaults) else { return };
    for (key, value) in user {
        match defaults.get_mut(key) {
            Some(target) if value.is_object() && target.is_object() && key != "mirrorMap" => merge(value, target),
            _ => {
                defaults.insert(key.clone(), value.clone());
            }
        }
    }
}

impl Config {
    /// With what an administrator set, which isn't written to config.json
    pub fn under(mut self, install: &Install) -> Config {
        if let Some(policy) = install.updates {
            (self.update_check, self.update_action) = policy.applied(self.update_check);
        }
        self
    }
}

// ─── Files ─────────────────────────────────────────────────────────────────────

/// Directory of the user's config.json. Portable installs keep it next to the executable. If that isn't possible
/// (e.g. installed to Program Files without write access, #117), it lives in `%APPDATA%\Keykind` instead.
pub fn config_dir(exe_dir: &Path, appdata: Option<&Path>, install: &Install) -> io::Result<PathBuf> {
    locate_config_dir(exe_dir, appdata, install).map(|(dir, _)| dir)
}

/// Folder name in `%APPDATA%` (settings) and `%LOCALAPPDATA%` (logs, key records, updates)
pub const APP_DIR: &str = "Keykind";
/// The folder ReNeo, Keykind's old name, used in `%APPDATA%`
pub const OLD_APP_DIR: &str = "ReNeo";

/// Like [`config_dir`], and first copies the settings of ReNeo (Keykind's old name) if there are no Keykind settings
/// yet. Also returns a line for the log if it copied or tried to.
pub fn locate_config_dir(exe_dir: &Path, appdata: Option<&Path>, install: &Install) -> io::Result<(PathBuf, Option<String>)> {
    let note = appdata.and_then(|appdata| migrate_old_settings(exe_dir, appdata));
    let appdata_dir = appdata.unwrap_or(exe_dir).join(APP_DIR);
    if exe_dir.join("config.json").is_file() {
        return Ok((exe_dir.to_path_buf(), note));
    }
    if appdata_dir.join("config.json").is_file() {
        return Ok((appdata_dir, note));
    }
    // An installed copy keeps every account's settings in its own %APPDATA%, also when its folder is writable (a
    // per-user install in %LOCALAPPDATA%\Programs)
    if install.dir.is_none() && portable_install_allowed(exe_dir, &program_files_dirs()) && is_dir_writable(exe_dir) {
        return Ok((exe_dir.to_path_buf(), note));
    }
    fs::create_dir_all(&appdata_dir)?;
    Ok((appdata_dir, note))
}

/// What an installer recorded about the copy of Keykind in a folder (registry values under `Software\Keykind`, see
/// installer/keykind.iss and installer/keykind.wxs), plus the account asking. A portable copy has none of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    /// The program folder of the installed copy; `None` for a portable copy
    pub dir: Option<PathBuf>,
    /// The layout family picked in the installer: families\<family>.json holds its defaults
    pub family: Option<String>,
    /// Whether the installer set up starting at sign-in at all. Without it an account has nothing to switch.
    pub autostart: bool,
    /// Whether Keykind starts at sign-in for accounts that haven't chosen yet
    pub new_accounts: bool,
    /// Accounts (SIDs) the installer switched on, e.g. with "only for me"
    pub enabled_accounts: Vec<String>,
    /// What an administrator set for updates
    pub updates: Option<UpdatePolicy>,
    /// Installed only for this account, not for the whole PC
    pub only_account: bool,
    /// The SID of the account Keykind runs for
    pub account: Option<String>,
}

impl Default for Install {
    fn default() -> Install {
        Install { dir: None, family: None, autostart: false, new_accounts: true, enabled_accounts: Vec::new(), updates: None, only_account: false, account: None }
    }
}

impl Install {
    /// From the values an installer wrote, `value` reading one by name. `None` if they belong to another folder than
    /// `exe_dir` (a portable copy on a PC that also has Keykind installed).
    pub fn from_values(exe_dir: &Path, value: impl Fn(&str) -> Option<String>) -> Option<Install> {
        let dir = PathBuf::from(value("InstallDir")?);
        let lower = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
        if lower(&dir) != lower(exe_dir) {
            return None;
        }
        let accounts = value("EnabledAccounts").unwrap_or_default();
        Some(Install {
            dir: Some(dir),
            family: value("Family").filter(|family| !family.is_empty() && family.chars().all(|c| c.is_ascii_alphanumeric())),
            autostart: !value("Autostart").is_some_and(|autostart| autostart.eq_ignore_ascii_case("off")),
            new_accounts: !value("NewAccounts").is_some_and(|new| new.eq_ignore_ascii_case("off")),
            enabled_accounts: accounts.split(';').map(str::trim).filter(|sid| !sid.is_empty()).map(str::to_string).collect(),
            updates: value("Updates").as_deref().and_then(UpdatePolicy::parse),
            only_account: false,
            account: None,
        })
    }

    /// Whether Keykind starts at sign-in for [`Install::account`] while the account hasn't chosen itself
    pub fn starts_for_account(&self) -> bool {
        let listed = self.account.as_ref().is_some_and(|account| self.enabled_accounts.iter().any(|sid| sid.eq_ignore_ascii_case(account)));
        listed || self.new_accounts
    }

    /// The shipped defaults: config.default.json in a portable copy and an Inno install, the installer's family in
    /// an MSI install (families\<family>.json, Neo if none was picked)
    pub fn defaults_file(&self, exe_dir: &Path) -> PathBuf {
        let single = exe_dir.join("config.default.json");
        if single.is_file() {
            return single;
        }
        exe_dir.join("families").join(format!("{}.json", self.family.as_deref().unwrap_or("Neo")))
    }
}

/// Whether Keykind, started at sign-in, should run for this account: its own choice in config.json, else the
/// installer's default. Only reads (unlike [`locate_config_dir`]), so an account that is off gets no files and still
/// sees the first start when it opens Keykind itself.
pub fn starts_at_sign_in(exe_dir: &Path, appdata: Option<&Path>, install: &Install) -> bool {
    // The same order as in locate_config_dir
    let choice = [Some(exe_dir.join("config.json")), appdata.map(|appdata| appdata.join(APP_DIR).join("config.json"))]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|json| json.get("startAtSignIn")?.as_bool());
    choice.unwrap_or_else(|| install.starts_for_account())
}

/// The Program Files folders of this machine
fn program_files_dirs() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect()
}

/// Whether a fresh install may keep its config.json next to the program (portable mode): not if the program is in
/// Program Files. Being able to write there (elevated, e.g. started by the logon task) doesn't count, so elevated and
/// normal starts use the same folder.
pub fn portable_install_allowed(exe_dir: &Path, program_files: &[PathBuf]) -> bool {
    let lower = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let exe = lower(exe_dir);
    !program_files.iter().map(|p| lower(p)).filter(|p| !p.is_empty()).any(|pf| exe == pf || exe.starts_with(&format!("{pf}\\")))
}

/// Copies config.json, osk-window.json, user-layouts.json and user-compose from `%APPDATA%\ReNeo` to `%APPDATA%\Keykind`, if Keykind
/// has no settings yet (neither next to the program nor in `%APPDATA%`) and ReNeo has. The old folder stays as it is.
/// config.json is copied last, so an interrupted copy is tried again at the next start. `None` if there was nothing
/// to do, else a line for the log.
pub fn migrate_old_settings(exe_dir: &Path, appdata: &Path) -> Option<String> {
    let (old, new) = (appdata.join(OLD_APP_DIR), appdata.join(APP_DIR));
    if exe_dir.join("config.json").is_file() || new.join("config.json").is_file() || !old.join("config.json").is_file() {
        return None;
    }
    let copy = || -> io::Result<()> {
        fs::create_dir_all(&new)?;
        // The on-screen keyboard's window position. update.json isn't copied: it's only a cache of the last check
        if old.join("osk-window.json").is_file() {
            fs::copy(old.join("osk-window.json"), new.join("osk-window.json"))?;
        }
        if old.join(crate::user_layouts::LAYOUTS_FILE).is_file() {
            fs::copy(old.join(crate::user_layouts::LAYOUTS_FILE), new.join(crate::user_layouts::LAYOUTS_FILE))?;
        }
        if old.join(crate::user_layouts::COMPOSE_DIR).is_dir() {
            copy_dir(&old.join(crate::user_layouts::COMPOSE_DIR), &new.join(crate::user_layouts::COMPOSE_DIR))?;
        }
        fs::copy(old.join("config.json"), new.join("config.json")).map(|_| ())
    };
    Some(match copy() {
        Ok(()) => format!("Copied the settings of ReNeo from {} to {} (the old folder is left as it is)", old.display(), new.display()),
        Err(e) => format!("Could not copy the settings of ReNeo from {} to {}: {e}", old.display(), new.display()),
    })
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".keykind_write_test");
    fs::write(&probe, b"").is_ok() && fs::remove_file(&probe).is_ok()
}

#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    /// Directory of config.json
    pub dir: PathBuf,
    /// Writing the combined config.json failed. Not fatal, settings just aren't persisted.
    pub write_error: Option<String>,
    /// There was no config.json yet: Keykind starts for the first time (and shows the onboarding)
    pub first_start: bool,
    /// The settings of ReNeo (Keykind's old name) were copied over, or that failed: a line for the log
    pub migration: Option<String>,
}

/// Key in config.json: which changes to the settings it already has, see [`upgrade`]
pub const VERSION: &str = "settingsVersion";
pub const SETTINGS_VERSION: u64 = 2;

/// Brings the user's settings up to date, once: the version written with them says what is done. Unlike
/// [`current_layout_name`], this is for names that mean something else now.
pub fn upgrade(user: &mut Value) {
    if user.get(VERSION).and_then(Value::as_u64).unwrap_or(1) >= SETTINGS_VERSION || !user.is_object() {
        return;
    }
    // 2: "Mine" is the order of April 2022, which the Neo project's driver has. Whoever used it keeps their letters.
    const MINE: (&str, &str) = ("Mine", "Mine (bis 2022)");
    let rename = |name: &mut Value| {
        if *name == MINE.0 {
            *name = MINE.1.into();
        }
    };
    if let Some(name) = user.get_mut("standaloneLayout") {
        rename(name);
    }
    for device in user.pointer_mut("/keyboards/devices").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(name) = device.get_mut("layout") {
            rename(name);
        }
    }
    if let Some(shortcuts) = user.get_mut("shortcuts").and_then(Value::as_object_mut) {
        if let Some(mode) = shortcuts.remove(MINE.0) {
            shortcuts.insert(MINE.1.into(), mode);
        }
    }
    user[VERSION] = SETTINGS_VERSION.into();
}

/// Reads config.default.json from `exe_dir` and the user's config.json, and writes the combination back
pub fn load(exe_dir: &Path, appdata: Option<&Path>, install: &Install) -> Result<Loaded, String> {
    let (dir, migration) = locate_config_dir(exe_dir, appdata, install).map_err(|e| e.to_string())?;
    let user_path = dir.join("config.json");
    let mut user = if user_path.is_file() { Some(read_json(&user_path, Language::default())?) } else { None };
    // The language for errors before the settings are known
    let language = user
        .as_ref()
        .and_then(|user| user.get("language")?.as_str().and_then(Language::parse))
        .unwrap_or_default();

    let mut json = read_json(&install.defaults_file(exe_dir), language)?;
    if let Some(user) = &mut user {
        upgrade(user);
        merge(user, &mut json);
    }
    json[VERSION] = SETTINGS_VERSION.into();
    let write_error = write_json(&user_path, &json).err().map(|e| e.to_string());
    Ok(Loaded { config: Config::from_json(&json)?.under(install), dir, write_error, first_start: user.is_none(), migration })
}

/// Reads a JSON file, with errors for users
pub fn read_json(path: &Path, language: Language) -> Result<Value, String> {
    let name = path.display();
    let content = fs::read_to_string(path).map_err(|_| text(language, Text::ErrorPathDoesNotExist, &[&name]))?;
    let file_name = path.file_name().map_or(name.to_string(), |n| n.to_string_lossy().into_owned());
    serde_json::from_str(&content).map_err(|e| text(language, Text::ErrorWhileParsing, &[&file_name, &e]))
}

/// Writes JSON indented with four spaces, like the shipped files
pub fn write_json(path: &Path, json: &Value) -> io::Result<()> {
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"    "));
    serde::Serialize::serialize(json, &mut serializer).map_err(io::Error::other)?;
    out.push(b'\n');
    fs::write(path, out)
}
