//! Loads everything the hook thread needs: settings, keysyms, compose and layouts.
//!
//! Ported from `initialize` (source/app.d). Used at start and, from port/07 on, by the tray's "Reload".

use std::fs;
use std::path::{Path, PathBuf};

use keykind_core::compose::Compose;
use keykind_core::config::{self, Config};
use keykind_core::engine::{Engine, EngineConfig};
use keykind_core::keysym::Keysyms;
use keykind_core::localization::{text, Text};
use keykind_core::user_layouts;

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
    let loaded = config::load(data_dir, appdata.as_deref(), &crate::install::read(data_dir))?;
    if let Some(note) = &loaded.migration {
        debug_log!("{note}");
    }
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
    // The user's compose modules (imported layouts' dead keys) after the shipped ones
    let compose_dirs = [data_dir.join("compose"), loaded.dir.join(user_layouts::COMPOSE_DIR)];
    let compose = Compose::load_dirs(&[&compose_dirs[0], &compose_dirs[1]], &keysyms).map_err(|e| e.to_string())?;
    let own = user_layouts::load(&read("layouts.json")?, &loaded.dir, &keysyms)?;
    if let Some(error) = &own.error {
        debug_log!("Own layouts not loaded: {error}");
    }
    let mut layouts = own.layouts;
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
        let dir = std::env::temp_dir().join(format!("keykind_setup_test_{}", std::process::id()));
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

        // The user's own layouts come after the shipped ones; a taken name gets a number
        let own = r#"{ "layouts": [{ "name": "Bone", "letters": "Neo", "layersFrom": "Neo" }] }"#;
        fs::write(dir.join(user_layouts::LAYOUTS_FILE), own).unwrap();
        let setup = load(&dir).unwrap();
        assert_eq!(setup.engine.layouts().last().unwrap().name, "Bone (2)");
        assert_eq!(setup.engine.layouts().last().unwrap().group(), keykind_core::layout::LayoutGroup::Own);
        assert_eq!(setup.hook.standalone_layout, bone);
        // A broken file of the user's doesn't stop Keykind
        fs::write(dir.join(user_layouts::LAYOUTS_FILE), "{").unwrap();
        assert!(load(&dir).is_ok());

        fs::remove_file(dir.join("layouts.json")).unwrap();
        // German is the default language
        assert!(load(&dir).err().unwrap().contains("wurde nicht gefunden"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
