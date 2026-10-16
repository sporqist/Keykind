//! The user's own layouts: imported layouts (see [`crate::import`]) live next to config.json, so they survive
//! updates and move with the settings.
//!
//! - `user-layouts.json` has the same format as layouts.json. Its layouts come after the shipped ones, so a layer
//!   module there can use a shipped layout (`"letters": "Mein Layout", "layersFrom": "Neo"`). Each imported layout
//!   notes its compose module in `"composeModule"`.
//! - `user-compose/*.module` hold the dead keys of imported layouts. They load after the shipped compose modules, so a
//!   sequence there wins over Keykind's.
//!
//! Names stay unique: adding a layout whose name is already taken is refused, so the import dialog can ask for
//! another name. A name taken twice anyway (a hand-edited file, or a later Keykind shipping a layout with that name)
//! gets a number when loading, "Mein Layout (2)", and nothing is lost.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::compose::{parse_line, Compose};
use crate::import::{self, DeadCombination, Imported};
use crate::keysym::Keysyms;
use crate::layout::{parse_layouts, Layout};

/// File with the user's layouts, in the config directory
pub const LAYOUTS_FILE: &str = "user-layouts.json";
/// Directory with the user's compose modules, in the config directory. Not `compose`: when Keykind keeps its settings in
/// the program folder, that is the shipped one.
pub const COMPOSE_DIR: &str = "user-compose";

// ─── Loading ───────────────────────────────────────────────────────────────────

pub struct LoadedLayouts {
    /// The shipped layouts, then the user's
    pub layouts: Vec<Layout>,
    /// Names of the user's own layouts, to mark them where layouts are listed
    pub own: Vec<String>,
    /// user-layouts.json couldn't be used. The shipped layouts are loaded anyway.
    pub error: Option<String>,
}

/// Loads the shipped layouts (layouts.json's content) and the user's from `config_dir`
pub fn load(shipped: &str, config_dir: &Path, keysyms: &Keysyms) -> Result<LoadedLayouts, String> {
    match read(config_dir) {
        Ok(user) => parse(shipped, user.as_deref(), keysyms),
        Err(error) => Ok(LoadedLayouts { layouts: parse_layouts(shipped, keysyms)?, own: Vec::new(), error: Some(error) }),
    }
}

/// Like [`load`], from the files' contents. Errors in the shipped layouts are fatal, errors in the user's are not.
pub fn parse(shipped: &str, user: Option<&str>, keysyms: &Keysyms) -> Result<LoadedLayouts, String> {
    let Some(user) = user else {
        return Ok(LoadedLayouts { layouts: parse_layouts(shipped, keysyms)?, own: Vec::new(), error: None });
    };
    let mut root: Value = serde_json::from_str(shipped).map_err(|e| format!("layouts.json: {e}"))?;
    let merged = own_entries(&names(&root), user).and_then(|own| {
        let own_names: Vec<String> = own.iter().filter_map(|entry| entry["name"].as_str().map(str::to_string)).collect();
        if let Some(Value::Array(layouts)) = root.get_mut("layouts") {
            layouts.extend(own);
        }
        let mut layouts = parse_layouts(&root.to_string(), keysyms).map_err(|e| format!("{LAYOUTS_FILE}: {e}"))?;
        for layout in &mut layouts {
            layout.own = own_names.contains(&layout.name);
        }
        Ok((layouts, own_names))
    });
    match merged {
        Ok((layouts, own)) => Ok(LoadedLayouts { layouts, own, error: None }),
        Err(error) => Ok(LoadedLayouts { layouts: parse_layouts(shipped, keysyms)?, own: Vec::new(), error: Some(error) }),
    }
}

/// The content of user-layouts.json, `None` if there is none
pub fn read(config_dir: &Path) -> Result<Option<String>, String> {
    let path = config_dir.join(LAYOUTS_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Names of the layouts in a parsed layouts.json
pub fn names(root: &Value) -> Vec<String> {
    let layouts = root.get("layouts").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    layouts.iter().filter_map(|layout| layout["name"].as_str().map(str::to_string)).collect()
}

/// The entries of user-layouts.json, with a number added to names already in `taken` or earlier in the file
pub fn own_entries(taken: &[String], user: &str) -> Result<Vec<Value>, String> {
    let root: Value = serde_json::from_str(user).map_err(|e| format!("{LAYOUTS_FILE}: {e}"))?;
    let mut entries = root.get("layouts").and_then(Value::as_array).cloned().ok_or(format!("{LAYOUTS_FILE}: \"layouts\" must be an array"))?;
    let mut taken: HashSet<String> = taken.iter().cloned().collect();
    for entry in &mut entries {
        let Some(name) = entry.get("name").and_then(Value::as_str).map(str::to_string) else { continue };
        let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|n| !taken.contains(n)).unwrap();
        entry["name"] = Value::from(free.clone());
        taken.insert(free);
    }
    Ok(entries)
}

// ─── Dead key clashes ──────────────────────────────────────────────────────────

/// A dead key combination of the imported file that Keykind's compose rules already use for something else
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    /// Index in [`Imported::dead_combinations`]
    pub index: usize,
    /// The keys as typed, e.g. "´ e"
    pub sequence: String,
    pub keykind_result: String,
    pub file_result: String,
}

/// Which result a clashing combination should give
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Keykind,
    File,
}

/// The combinations that give something else in `compose` (Keykind's compose rules) than in the file
pub fn clashes(combinations: &[DeadCombination], compose: &Compose, keysyms: &Keysyms) -> Vec<Clash> {
    let mut clashes = Vec::new();
    for (index, combination) in combinations.iter().enumerate() {
        let Ok(Some(entry)) = parse_line(&combination.compose_line(), keysyms) else { continue };
        match compose.lookup(&entry.keysyms) {
            Some(ours) if ours != combination.result => clashes.push(Clash {
                index,
                sequence: combination.sequence(),
                keykind_result: ours.to_string(),
                file_result: combination.result.clone(),
            }),
            _ => {}
        }
    }
    clashes
}

/// The compose module for an imported layout: all combinations of the file, except the clashes where the user keeps
/// Keykind's result. `choices` has one entry per clash. `None` if nothing is left.
pub fn chosen_compose_module(imported: &Imported, clashes: &[Clash], choices: &[Keep]) -> Result<Option<String>, String> {
    if clashes.len() != choices.len() {
        return Err(format!("{} clashes but {} choices", clashes.len(), choices.len()));
    }
    let keep_keykind: HashSet<usize> = clashes.iter().zip(choices).filter(|(_, &keep)| keep == Keep::Keykind).map(|(clash, _)| clash.index).collect();
    let kept: Vec<&DeadCombination> =
        imported.dead_combinations.iter().enumerate().filter(|(i, _)| !keep_keykind.contains(i)).map(|(_, c)| c).collect();
    Ok((!kept.is_empty()).then(|| import::compose_module(&layout_name(imported), kept)))
}

fn layout_name(imported: &Imported) -> String {
    imported.layout["name"].as_str().unwrap_or_default().to_string()
}

// ─── Adding ────────────────────────────────────────────────────────────────────

/// Files written by [`add_imported`]
#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    pub layouts_file: PathBuf,
    pub compose_file: Option<PathBuf>,
}

/// Adds an imported layout to the user's layouts in `config_dir`, with its compose module from the user's choices
/// (see [`chosen_compose_module`]). `shipped` is layouts.json's content, for the names already taken. Both files are
/// written whole and then renamed into place, so a failure leaves the old ones.
pub fn add_imported(config_dir: &Path, shipped: &str, imported: &Imported, clashes: &[Clash], choices: &[Keep]) -> Result<Added, String> {
    let name = layout_name(imported);
    if name.trim().is_empty() {
        return Err("The layout needs a name".into());
    }
    let shipped: Value = serde_json::from_str(shipped).map_err(|e| format!("layouts.json: {e}"))?;
    let mut root = match read(config_dir)? {
        Some(text) => serde_json::from_str(&text).map_err(|e| format!("{LAYOUTS_FILE} can't be read, nothing was added: {e}"))?,
        None => json!({ "layouts": [] }),
    };
    let Some(Value::Array(own)) = root.get_mut("layouts") else {
        return Err(format!("{LAYOUTS_FILE}: \"layouts\" must be an array, nothing was added"));
    };
    if names(&shipped).contains(&name) || own.iter().any(|entry| entry["name"] == name.as_str()) {
        return Err(format!("There is already a layout called \"{name}\". Please choose another name."));
    }

    let mut entry = imported.layout.clone();
    let module = chosen_compose_module(imported, clashes, choices)?;
    let compose_file = match &module {
        Some(module) => {
            let dir = config_dir.join(COMPOSE_DIR);
            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = free_module_path(&dir, &name);
            write_atomically(&path, module.as_bytes())?;
            entry["composeModule"] = Value::from(path.file_name().and_then(|n| n.to_str()).unwrap_or_default());
            Some(path)
        }
        None => None,
    };
    own.push(entry);

    let layouts_file = config_dir.join(LAYOUTS_FILE);
    let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n";
    if let Err(error) = write_atomically(&layouts_file, text.as_bytes()) {
        if let Some(path) = &compose_file {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(Added { layouts_file, compose_file })
}

/// `<name>.module` with only letters, digits, `-` and `_`, and a number if that file exists already
fn free_module_path(dir: &Path, name: &str) -> PathBuf {
    let base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{base}.module") } else { format!("{base}-{n}.module") }))
        .find(|path| !path.exists())
        .unwrap()
}

/// Writes a temporary file next to `path` and renames it over `path`
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    let result = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| format!("{}: {e}", path.display()))
}
