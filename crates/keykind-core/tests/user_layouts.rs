//! The user's own layouts: loading user-layouts.json, dead key clashes and adding an imported layout

mod common;

use std::fs;
use std::path::PathBuf;

use common::{keysyms, repo_file};
use keykind_core::compose::Compose;
use keykind_core::import::{self, Imported};
use keykind_core::user_layouts::{self, Clash, Keep};
use serde_json::Value;

/// A dead acute that gives é on e and ´ on space, and a dead diaeresis that gives ä on a
const KLC: &str = "KBD\tkbdmine\t\"Tiny Own\"\nSHIFTSTATE\n0\n1\nLAYOUT\n10\tQ\t1\tq\tQ\n28\tOEM_7\t0\t00b4@\t0022@\nDEADKEY\t00b4\n0065\t00e9\n0020\t00b4\nDEADKEY\t0022\n0061\t00e4\nENDKBD\n";

fn shipped() -> String {
    fs::read_to_string(repo_file("layouts.json")).unwrap()
}

fn imported() -> Imported {
    import::import(KLC.as_bytes(), None, &keysyms()).unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("keykind_user_layouts_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn own_layouts_come_after_the_shipped_ones() {
    let keysyms = keysyms();
    let shipped = shipped();
    let user = r#"{ "layouts": [
        { "name": "Neo", "letters": "Bone", "layersFrom": "Neo" },
        { "name": "Bone mit Neo", "letters": "Bone", "layersFrom": "Neo" }
    ] }"#;
    let loaded = user_layouts::parse(&shipped, Some(user), &keysyms).unwrap();
    assert_eq!(loaded.error, None);
    assert_eq!(loaded.own, ["Neo (2)", "Bone mit Neo"]);
    let names: Vec<&str> = loaded.layouts.iter().map(|layout| layout.name.as_str()).collect();
    assert_eq!(names[0], "Neo");
    assert_eq!(&names[names.len() - 2..], ["Neo (2)", "Bone mit Neo"]);

    // Mistakes in the user's file keep the shipped layouts and say what's wrong
    let broken = r#"{ "layouts": [{ "name": "Broken", "letters": "Nope", "layersFrom": "Neo" }] }"#;
    let loaded = user_layouts::parse(&shipped, Some(broken), &keysyms).unwrap();
    assert!(loaded.error.as_deref().unwrap().contains("Nope"), "{:?}", loaded.error);
    assert!(loaded.own.is_empty());
    assert_eq!(loaded.layouts.len(), user_layouts::parse(&shipped, None, &keysyms).unwrap().layouts.len());
}

#[test]
fn clashes_with_renos_compose_rules_are_listed() {
    let keysyms = keysyms();
    let imported = imported();
    assert_eq!(imported.dead_combinations.len(), 3);
    let ours = Compose::from_modules(&[], &["<dead_acute> <e> : \"é\"\n<dead_acute> <space> : \"'\"\n"], &keysyms);
    let clashes = user_layouts::clashes(&imported.dead_combinations, &ours, &keysyms);
    assert_eq!(clashes, [Clash { index: 1, sequence: "´ ␣".into(), keykind_result: "'".into(), file_result: "´".into() }]);

    let module = user_layouts::chosen_compose_module(&imported, &clashes, &[Keep::Keykind]).unwrap().unwrap();
    assert!(module.contains("<dead_acute> <e> : \"é\"") && module.contains("<dead_diaeresis> <a> : \"ä\""), "{module}");
    assert!(!module.contains("<space>"), "{module}");
    let module = user_layouts::chosen_compose_module(&imported, &clashes, &[Keep::File]).unwrap().unwrap();
    assert!(module.contains("<dead_acute> <space> : \"´\""), "{module}");
    assert!(user_layouts::chosen_compose_module(&imported, &clashes, &[]).is_err());

    // The user's module loads after Keykind's and wins
    let compose = Compose::from_modules(&[], &["<dead_acute> <space> : \"'\"\n", &module], &keysyms);
    let sequence = [keysyms.parse_keysym("dead_acute"), keysyms.parse_keysym("space")];
    assert_eq!(compose.lookup(&sequence), Some("´"));
}

#[test]
fn shipped_compose_rules_are_checked() {
    let keysyms = keysyms();
    let compose = Compose::load(&repo_file("compose"), &keysyms).unwrap();
    let e_acute = [keysyms.parse_keysym("dead_acute"), keysyms.parse_keysym("e")];
    assert_eq!(compose.lookup(&e_acute), Some("é"));
    // ´ e gives é in both: no clash
    let clashes = user_layouts::clashes(&imported().dead_combinations, &compose, &keysyms);
    assert!(clashes.iter().all(|clash| clash.index != 0), "{clashes:?}");
}

#[test]
fn an_imported_layout_is_added_with_its_compose_module() {
    let keysyms = keysyms();
    let dir = temp_dir("add");
    let shipped = shipped();
    let imported = imported();

    let added = user_layouts::add_imported(&dir, &shipped, &imported, &[], &[]).unwrap();
    assert_eq!(added.layouts_file, dir.join("user-layouts.json"));
    let module = added.compose_file.clone().unwrap();
    assert_eq!(module, dir.join("user-compose").join("Tiny_Own.module"));
    assert!(fs::read_to_string(&module).unwrap().contains("<dead_diaeresis> <a> : \"ä\""));
    let written = fs::read_to_string(&added.layouts_file).unwrap();
    assert!(!written.contains('\r'));
    let json: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(json["layouts"][0]["composeModule"], "Tiny_Own.module");
    // No temporary files left behind
    assert!(!dir.join("user-layouts.json.tmp").exists());

    // What Keykind loads at the next start
    let loaded = user_layouts::load(&shipped, &dir, &keysyms).unwrap();
    assert_eq!(loaded.own, ["Tiny Own"]);
    let compose = Compose::load_dirs(&[&repo_file("compose"), &dir.join(user_layouts::COMPOSE_DIR)], &keysyms).unwrap();
    let a_diaeresis = [keysyms.parse_keysym("dead_diaeresis"), keysyms.parse_keysym("a")];
    assert_eq!(compose.lookup(&a_diaeresis), Some("ä"));

    // Taken names are refused, the files stay as they were
    let again = user_layouts::add_imported(&dir, &shipped, &imported, &[], &[]);
    assert!(again.unwrap_err().contains("already"));
    let mut neo = imported.clone();
    neo.layout["name"] = Value::from("Neo");
    assert!(user_layouts::add_imported(&dir, &shipped, &neo, &[], &[]).is_err());
    assert_eq!(fs::read_to_string(&added.layouts_file).unwrap(), written);

    // A second layout gets its own module; a name with odd characters gets a safe file name
    let mut other = imported.clone();
    other.layout["name"] = Value::from("Tiny Own?");
    let added = user_layouts::add_imported(&dir, &shipped, &other, &[], &[]).unwrap();
    assert_eq!(added.compose_file.unwrap(), dir.join("user-compose").join("Tiny_Own_.module"));
    assert_eq!(user_layouts::load(&shipped, &dir, &keysyms).unwrap().own, ["Tiny Own", "Tiny Own?"]);

    // A broken file of the user's isn't overwritten
    fs::write(&added.layouts_file, "{").unwrap();
    other.layout["name"] = Value::from("Third");
    assert!(user_layouts::add_imported(&dir, &shipped, &other, &[], &[]).is_err());
    assert_eq!(fs::read_to_string(&added.layouts_file).unwrap(), "{");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_layout_without_dead_keys_needs_no_module() {
    let dir = temp_dir("plain");
    let klc = "KBD\tplain\t\"Plain\"\nSHIFTSTATE\n0\n1\nLAYOUT\n10\tQ\t1\tq\tQ\nENDKBD\n";
    let imported = import::import(klc.as_bytes(), None, &keysyms()).unwrap();
    let added = user_layouts::add_imported(&dir, &shipped(), &imported, &[], &[]).unwrap();
    assert_eq!(added.compose_file, None);
    assert!(!dir.join("user-compose").exists());
    fs::remove_dir_all(dir).unwrap();
}
