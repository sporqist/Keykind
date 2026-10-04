//! The settings shown in the window, read from and written to config.json.
//!
//! Plain Rust without WinUI, so it can be tested and later shared with the macOS settings window. Like ReNeo itself,
//! it works on config.default.json with the user's config.json merged on top, and writes the combination back.

use std::path::{Path, PathBuf};

use reneo_core::config::{self, Config};
use reneo_core::localization::Language;
use serde_json::Value;

pub struct Settings {
    /// The combined settings as written to config.json
    json: Value,
    path: PathBuf,
    /// Names of the layouts in layouts.json, for the layout choice
    pub layouts: Vec<String>,
}

impl Settings {
    /// Loads the settings like ReNeo does: defaults from `data_dir`, the user's config.json from the config folder
    pub fn load(data_dir: &Path, appdata: Option<&Path>) -> Result<Settings, String> {
        let dir = config::config_dir(data_dir, appdata).map_err(|e| e.to_string())?;
        let path = dir.join("config.json");
        let language = Language::default();
        let mut json = config::read_json(&data_dir.join("config.default.json"), language)?;
        if path.is_file() {
            config::merge(&config::read_json(&path, language)?, &mut json);
        }
        // Only valid settings are shown and edited
        Config::from_json(&json)?;
        let layouts_json = config::read_json(&data_dir.join("layouts.json"), language)?;
        let layouts = layouts_json["layouts"]
            .as_array()
            .map(|layouts| layouts.iter().filter_map(|layout| layout["name"].as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        Ok(Settings { json, path, layouts })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn flag(&self, key: &str) -> bool {
        self.json[key].as_bool().unwrap_or(false)
    }

    pub fn standalone_layout(&self) -> Option<usize> {
        let name = self.json["standaloneLayout"].as_str()?;
        self.layouts.iter().position(|layout| layout == name)
    }

    pub fn set_flag(&mut self, key: &str, on: bool) -> Result<(), String> {
        self.json[key] = Value::Bool(on);
        self.save()
    }

    pub fn set_standalone_layout(&mut self, index: usize) -> Result<(), String> {
        let name = self.layouts.get(index).ok_or("unknown layout")?.clone();
        self.json["standaloneLayout"] = Value::String(name);
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        config::write_json(&self.path, &self.json).map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn program_folder(name: &str) -> PathBuf {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("reneo_settings_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for file in ["config.default.json", "layouts.json"] {
            fs::copy(repo.join(file), dir.join(file)).unwrap();
        }
        dir
    }

    #[test]
    fn changes_are_written_to_config_json() {
        let dir = program_folder("write");
        fs::write(dir.join("config.json"), r#"{ "standaloneLayout": "Bone" }"#).unwrap();

        let mut settings = Settings::load(&dir, None).unwrap();
        assert!(settings.layouts.contains(&"Neo".to_string()));
        assert_eq!(settings.standalone_layout().map(|i| settings.layouts[i].as_str()), Some("Bone"));
        assert!(settings.flag("autoNumlock"));

        settings.set_flag("autoNumlock", false).unwrap();
        let neo = settings.layouts.iter().position(|layout| layout == "Neo").unwrap();
        settings.set_standalone_layout(neo).unwrap();

        // What ReNeo reads at its next start or reload
        let config = config::load(&dir, None).unwrap().config;
        assert!(!config.auto_numlock);
        assert_eq!(config.standalone_layout, "Neo");
        assert!(settings.set_standalone_layout(999).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_settings_are_not_shown() {
        let dir = program_folder("invalid");
        fs::write(dir.join("config.json"), r#"{ "autoNumlock": "yes" }"#).unwrap();
        assert!(Settings::load(&dir, None).err().unwrap().contains("autoNumlock"));
        fs::remove_dir_all(dir).unwrap();
    }
}
