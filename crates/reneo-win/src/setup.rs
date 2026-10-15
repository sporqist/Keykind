//! Loads everything the hook thread needs: settings, keysyms, compose and layouts.
//!
//! Ported from `initialize` (source/app.d). Used at start and, from port/07 on, by the tray's "Reload".

use std::fs;
use std::path::{Path, PathBuf};

use reneo_core::compose::Compose;
use reneo_core::config::{self, Config};
use reneo_core::engine::{Engine, EngineConfig};
use reneo_core::keysym::Keysyms;
use reneo_core::layout::parse_layouts;
use reneo_core::localization::{text, Text};

use crate::hook::HookConfig;

pub struct Setup {
    pub config: Config,
    /// Directory of the user's config.json
    pub config_dir: PathBuf,
    pub engine: Engine,
    pub hook: HookConfig,
    /// No config.json existed before this start
    pub first_start: bool,
}

/// Loads the data files from `data_dir` (the program folder) and the user's settings
pub fn load(data_dir: &Path) -> Result<Setup, String> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let loaded = config::load(data_dir, appdata.as_deref())?;
    debug_log!("Using config directory {}", loaded.dir.display());
    if let Some(error) = &loaded.write_error {
        debug_log!("Could not write config: {error}");
    }
    let config = loaded.config;

    let read = |name: &str| {
        let path = data_dir.join(name);
        fs::read_to_string(&path).map_err(|_| text(config.language, Text::ErrorPathDoesNotExist, &[&path.display()]))
    };
    let keysyms = Keysyms::parse(&read("keysymdef.h")?);
    let compose = Compose::load(&data_dir.join("compose"), &keysyms).map_err(|e| e.to_string())?;
    let mut layouts = parse_layouts(&read("layouts.json")?, &keysyms)?;
    for layout in &mut layouts {
        if let Some(&shortcuts) = config.shortcuts.get(&layout.name) {
            layout.shortcuts = shortcuts;
        }
    }

    let standalone_layout = layouts.iter().position(|layout| layout.name == config.standalone_layout);
    if config.standalone_mode && standalone_layout.is_none() {
        debug_log!("Standalone layout '{}' not found!", config.standalone_layout);
    }

    let engine_config = EngineConfig {
        filter_neo_modifiers: config.filter_neo_modifiers,
        enable_mod4_lock: config.enable_mod4_lock,
        mirror_key: config.mirror_key,
        mirror_map: config.mirror_map.clone(),
    };
    let hook = HookConfig {
        standalone_mode: config.standalone_mode,
        standalone_layout,
        auto_numlock: config.auto_numlock,
        blacklist: config.blacklist.clone(),
    };
    debug_log!("Initialization complete");
    Ok(Setup { engine: Engine::new(layouts, keysyms, compose, engine_config), hook, config, config_dir: loaded.dir, first_start: loaded.first_start })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }

    /// A program folder with the shipped data files and a user config.json
    #[test]
    fn loads_the_shipped_files_with_user_settings() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("reneo_setup_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        copy_dir(&repo.join("compose"), &dir.join("compose"));
        for name in ["keysymdef.h", "layouts.json", "config.default.json"] {
            fs::copy(repo.join(name), dir.join(name)).unwrap();
        }
        let user = r#"{ "standaloneLayout": "Bone", "filterNeoModifiers": false, "blacklist": [{ "windowTitle": "VirtualBox" }] }"#;
        fs::write(dir.join("config.json"), user).unwrap();

        let setup = load(&dir).unwrap();
        assert_eq!(setup.config_dir, dir);
        let bone = setup.engine.layouts().iter().position(|layout| layout.name == "Bone");
        assert!(bone.is_some());
        assert_eq!(setup.hook.standalone_layout, bone);
        assert!(setup.hook.standalone_mode && setup.hook.auto_numlock);
        assert!(setup.hook.blacklist[0].is_match("Ubuntu - Oracle VirtualBox"));
        assert!(!setup.engine.config.filter_neo_modifiers);
        assert_eq!(setup.engine.config.mirror_map.len(), setup.config.mirror_map.len());

        fs::remove_file(dir.join("layouts.json")).unwrap();
        // German is the default language
        assert!(load(&dir).err().unwrap().contains("wurde nicht gefunden"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
