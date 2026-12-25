//! Keysyms and layouts against the shipped data files, ported from the D version's source/tests.d

mod common;

use common::{keysyms, repo_file};
use keykind_core::keys::{Modifier, Scancode};
use keykind_core::keysym::KEYSYM_VOID;
use keykind_core::layout::{parse_layouts, KeyAction, Layout, LayoutGroup, Shortcuts};

// ─── Keysyms ───────────────────────────────────────────────────────────────────

#[test]
fn keysyms_from_keysymdef() {
    let keysyms = keysyms();
    assert_eq!(keysyms.parse_keysym("a"), 0x61);
    assert_eq!(keysyms.parse_keysym("Multi_key"), 0xFF20);
    assert_eq!(keysyms.parse_keysym("U20AC"), 0x20AC);
    assert_eq!(keysyms.parse_keysym("U1F574"), 0x0101_F574);
    assert_eq!(keysyms.parse_keysym("does_not_exist"), KEYSYM_VOID);
}

// ─── Layouts ───────────────────────────────────────────────────────────────────

#[test]
fn shipped_layouts_load() {
    let keysyms = keysyms();
    let layouts = parse_layouts(&std::fs::read_to_string(repo_file("layouts.json")).unwrap(), &keysyms).unwrap();
    let names: Vec<_> = layouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Neo", "Bone", "NeoQwertz", "AdNW", "Mine", "Mine (bis 2022)", "KOY", "VOU", "3l", "Noted",
            "Colemak", "Colemak-DH", "Colemak-DH ISO", "Dvorak", "Graphite", "Canary", "APTv3", "Ergo-L",
            "Colemak + Neo-Ebenen", "Colemak-DH + Neo-Ebenen", "Dvorak + Neo-Ebenen", "Graphite + Neo-Ebenen",
            "Canary + Neo-Ebenen", "APTv3 + Neo-Ebenen", "Colemak-DH ISO + Neo-Ebenen",
        ]
    );

    // The quick menu's groups: Neo's own layer scheme first, then the rest
    let family: Vec<_> = layouts.iter().filter(|l| l.group() == LayoutGroup::NeoFamily).map(|l| l.name.as_str()).collect();
    assert_eq!(family, names[..10]);
    assert!(layouts[10..].iter().all(|l| l.group() == LayoutGroup::Other));

    for layout in &layouts {
        for entry in layout.map.values() {
            assert_eq!(entry.layers.len(), layout.layers.len(), "{}", layout.name);
        }
    }

    let neo = &layouts[0];
    assert_eq!(neo.dll_name.as_deref(), Some("kbdneo2.dll"));
    assert_eq!(neo.modifiers[&Scancode::new(0x38, true)], Modifier::RMOD4);
    assert!(neo.is_capslockable(Scancode::new(0x10, false)));
    // Neo layer 4 on the i key is the left arrow
    assert_eq!(neo.key(Scancode::new(0x1F, false), 4).unwrap().action, KeyAction::Vk { vk: 0x25, mods: Default::default() });
    assert_eq!(neo.key(Scancode::new(0x20, false), 3).unwrap().action, KeyAction::Char('{'));

    // Noted puts Mod3 on Ä and Mod4 left of Y as well
    let noted = layouts.iter().find(|l| l.name == "Noted").unwrap();
    assert_eq!(noted.dll_name.as_deref(), Some("kbdnoted.dll"));
    assert_eq!(noted.modifiers[&Scancode::new(0x28, false)], Modifier::RMOD3);
    assert_eq!(noted.modifiers[&Scancode::new(0x56, false)], Modifier::LMOD4);
}

#[test]
fn every_shipped_keysym_is_known() {
    let keysyms = keysyms();
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo_file("layouts.json")).unwrap()).unwrap();
    let mut unknown = Vec::new();
    // Layer modules have no map of their own
    for layout in json["layouts"].as_array().unwrap().iter().filter(|layout| layout.get("map").is_some()) {
        for (scancode, keys) in layout["map"].as_object().unwrap() {
            for key in keys.as_array().unwrap() {
                if let Some(name) = key.get("keysym").and_then(|k| k.as_str()) {
                    if name != "VoidSymbol" && keysyms.parse_keysym(name) == KEYSYM_VOID {
                        unknown.push(format!("{}/{scancode}: {name}", layout["name"]));
                    }
                }
            }
        }
    }
    assert!(unknown.is_empty(), "{unknown:?}");
}

#[test]
fn invalid_layouts_give_helpful_errors() {
    let keysyms = keysyms();
    let error = parse_layouts(r#"{"layouts": [{
        "name": "Broken",
        "modifiers": {"2A": "LShift"},
        "layers": [{"Shift": false}, {"Shift": true}],
        "capslockableKeys": ["10", "11"],
        "map": {"10": [{"keysym": "x", "char": "x"}, {"keysym": "X", "char": "X"}]}
    }]}"#, &keysyms).unwrap_err();
    assert!(error.contains("Broken") && error.contains("11"), "{error}");

    let error = parse_layouts(r#"{"layouts": [{
        "name": "Short",
        "modifiers": {},
        "layers": [{"Shift": false}, {"Shift": true}],
        "capslockableKeys": [],
        "map": {"10": [{"keysym": "x", "char": "x"}]}
    }]}"#, &keysyms).unwrap_err();
    assert!(error.contains("Short"), "{error}");

    let layouts = parse_layouts(r#"{"layouts": [{
        "name": "Emoji",
        "modifiers": {},
        "layers": [{}],
        "capslockableKeys": [],
        "map": {"10": [{"keysym": "U1F574", "char": "🕴"}]}
    }]}"#, &keysyms).unwrap();
    assert_eq!(layouts[0].key(Scancode::new(0x10, false), 1).unwrap().action, KeyAction::Char('🕴'));
}

// ─── Alternative layouts and layer modules ─────────────────────────────────────

/// The labels a layout's layer gives for these scancodes
fn typed(layout: &Layout, layer: usize, scancodes: &[u16]) -> String {
    scancodes.iter().map(|&code| layout.key(Scancode::new(code, false), layer).unwrap().label.clone()).collect()
}

fn shipped() -> Vec<Layout> {
    parse_layouts(&std::fs::read_to_string(repo_file("layouts.json")).unwrap(), &keysyms()).unwrap()
}

fn find<'a>(layouts: &'a [Layout], name: &str) -> &'a Layout {
    layouts.iter().find(|layout| layout.name == name).unwrap()
}

// "hello" and "world" typed on the keys QWERTY has them on
const QWERTY_HELLO: [u16; 5] = [0x23, 0x12, 0x26, 0x26, 0x18];
const QWERTY_WORLD: [u16; 5] = [0x11, 0x18, 0x13, 0x26, 0x20];

#[test]
fn alternative_layouts_put_letters_where_their_authors_do() {
    let layouts = shipped();
    // Home rows, left pinky to right pinky (scancodes 1E to 27)
    let home: Vec<u16> = (0x1E..=0x27).collect();
    assert_eq!(typed(find(&layouts, "Colemak"), 1, &home), "arstdhneio");
    assert_eq!(typed(find(&layouts, "Colemak-DH"), 1, &home), "arstgmneio");
    assert_eq!(typed(find(&layouts, "Colemak-DH ISO"), 1, &home), "arstgmneio");
    assert_eq!(typed(find(&layouts, "Dvorak"), 1, &home), "aoeuidhtns");
    assert_eq!(typed(find(&layouts, "Graphite"), 1, &home), "nrtsgyhaei");
    assert_eq!(typed(find(&layouts, "Canary"), 1, &home), "crstbfneia");
    assert_eq!(typed(find(&layouts, "APTv3"), 1, &home), "rsthkjneai");
    assert_eq!(typed(find(&layouts, "Ergo-L"), 1, &home), "asenflrtiu");

    // The same physical keystrokes type different words
    assert_eq!(typed(find(&layouts, "Colemak"), 1, &QWERTY_HELLO), "hfiiy");
    assert_eq!(typed(find(&layouts, "Dvorak"), 1, &QWERTY_HELLO), "d.nnr");
    assert_eq!(typed(find(&layouts, "Colemak"), 2, &QWERTY_WORLD), "WYPIS");
    assert_eq!(typed(find(&layouts, "Canary"), 1, &[0x32, 0x25, 0x11, 0x11, 0x17]), "hello");
    assert_eq!(typed(find(&layouts, "APTv3"), 1, &[0x21, 0x25, 0x16, 0x16, 0x18]), "hello");
    assert_eq!(typed(find(&layouts, "Ergo-L"), 1, &[0x30, 0x12, 0x21, 0x15, 0x12, 0x27, 0x24]), "bonjour");

    // Colemak-DH moves the bottom row (angle mod): ANSI puts z on the B key, ISO on the extra key left of it
    let dh = find(&layouts, "Colemak-DH");
    let dh_iso = find(&layouts, "Colemak-DH ISO");
    assert_eq!(typed(dh, 1, &[0x2C, 0x2D, 0x2E, 0x2F, 0x30]), "xcdvz");
    assert_eq!(typed(dh_iso, 1, &[0x56, 0x2C, 0x2D, 0x2E, 0x2F]), "zxcdv");
    // Canary has the angle mod built in (ANSI: j on the Z key, q on the B key), APTv3 doesn't
    assert_eq!(typed(find(&layouts, "Canary"), 1, &[0x2C, 0x2D, 0x2E, 0x2F, 0x30]), "jvdgq");
    assert_eq!(typed(find(&layouts, "APTv3"), 1, &[0x2C, 0x2D, 0x2E, 0x2F, 0x30]), "xcmpv");

    // Letters are capslockable, punctuation isn't; shortcuts follow the letter where the convention is clear
    let colemak = find(&layouts, "Colemak");
    assert!(colemak.is_capslockable(Scancode::new(0x1E, false)) && !colemak.is_capslockable(Scancode::new(0x33, false)));
    assert_eq!(colemak.shortcuts, Shortcuts::Letter);
}

#[test]
fn colemak_altgr_layer_has_its_accents() {
    let layouts = shipped();
    let colemak = find(&layouts, "Colemak");
    let keysyms = keysyms();
    // AltGr+q = ä, AltGr+Shift+q = Ä, AltGr+t = dead acute
    assert_eq!(colemak.key(Scancode::new(0x10, false), 3).unwrap().action, KeyAction::Char('ä'));
    assert_eq!(colemak.key(Scancode::new(0x10, false), 4).unwrap().action, KeyAction::Char('Ä'));
    assert_eq!(colemak.key(Scancode::new(0x21, false), 3).unwrap().keysym, keysyms.parse_keysym("dead_acute"));
    // AltGr is right Alt
    assert_eq!(colemak.modifiers[&Scancode::new(0x38, true)], Modifier::parse("RMod3").unwrap());
}

/// "NeoQwertz letters with Neo's layers" is exactly NeoQwertz: layers 3 and 4 follow the position, Neo's Greek and
/// math layers 5 and 6 follow the letter
#[test]
fn layer_module_rebuilds_neo_qwertz() {
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo_file("layouts.json")).unwrap()).unwrap();
    json["layouts"].as_array_mut().unwrap().push(serde_json::json!({
        "name": "Rebuilt", "letters": "NeoQwertz", "layersFrom": "Neo", "byLetter": [5, 6]
    }));
    let layouts = parse_layouts(&json.to_string(), &keysyms()).unwrap();
    let (original, rebuilt) = (find(&layouts, "NeoQwertz"), find(&layouts, "Rebuilt"));
    assert_eq!(rebuilt.modifiers, original.modifiers);
    assert_eq!(rebuilt.layers, original.layers);
    assert_eq!(rebuilt.dll_name, None);
    let mut scans: Vec<_> = original.map.keys().chain(rebuilt.map.keys()).copied().collect();
    scans.sort_by_key(|scan| (scan.code, scan.extended));
    scans.dedup();
    for scan in scans {
        let (a, b) = (&original.map[&scan], &rebuilt.map[&scan]);
        assert_eq!(a.layers, b.layers, "{scan:?}");
        assert_eq!(a.capslockable, b.capslockable, "{scan:?}");
    }
}

#[test]
fn colemak_with_neo_layers() {
    let layouts = shipped();
    let module = find(&layouts, "Colemak-DH + Neo-Ebenen");
    let neo = find(&layouts, "Neo");
    // Letters from Colemak-DH; Caps Lock, the ISO keys and right Alt become Mod3 and Mod4 like in Neo
    assert_eq!(typed(module, 1, &(0x1E..=0x27).collect::<Vec<_>>()), "arstgmneio");
    assert_eq!(module.modifiers, neo.modifiers);
    assert_eq!(module.layers.len(), 6);
    // Neo's layers 3 and 4 stay where they are in Neo: symbols and navigation
    for scan in [0x1E, 0x1F, 0x20, 0x21, 0x22, 0x10, 0x11] {
        let scan = Scancode::new(scan, false);
        assert_eq!(module.key(scan, 3), neo.key(scan, 3), "{scan:?}");
        assert_eq!(module.key(scan, 4), neo.key(scan, 4), "{scan:?}");
    }
    // Greek follows the letter: Colemak-DH's t gives τ like Neo's t
    let tau = keysyms().parse_keysym("Greek_tau");
    assert_eq!(module.key(Scancode::new(0x21, false), 5).unwrap().keysym, tau);
    // The ISO key is a modifier now, not a letter
    assert!(!module.map.contains_key(&Scancode::new(0x56, false)));
    assert!(module.is_capslockable(Scancode::new(0x1E, false)));
}

/// The optional ISO variant keeps Colemak-DH's z on the ISO key, so Mod4 is only on right Alt
#[test]
fn colemak_dh_iso_with_neo_layers_keeps_z() {
    let layouts = shipped();
    let module = find(&layouts, "Colemak-DH ISO + Neo-Ebenen");
    let neo = find(&layouts, "Neo");
    assert_eq!(typed(module, 1, &[0x56, 0x2C, 0x2D, 0x2E, 0x2F]), "zxcdv");
    assert_eq!(typed(module, 2, &[0x56]), "Z");
    assert!(module.is_capslockable(Scancode::new(0x56, false)));
    // Every Neo modifier but left Mod4
    let mut expected = neo.modifiers.clone();
    expected.remove(&Scancode::new(0x56, false));
    assert_eq!(module.modifiers, expected);
    assert_eq!(module.modifiers[&Scancode::new(0x38, true)], Modifier::RMOD4);
    assert!(!module.modifiers.values().any(|&modifier| modifier == Modifier::LMOD4));
    // Neo's layers 3 and 4 by position, Greek by letter: z gives ζ
    for scan in [0x1E, 0x10, 0x11] {
        let scan = Scancode::new(scan, false);
        assert_eq!(module.key(scan, 3), neo.key(scan, 3), "{scan:?}");
        assert_eq!(module.key(scan, 4), neo.key(scan, 4), "{scan:?}");
    }
    assert_eq!(module.key(Scancode::new(0x56, false), 5).unwrap().keysym, keysyms().parse_keysym("Greek_zeta"));
    // The default module still has Mod4 on both sides
    assert_eq!(find(&layouts, "Colemak-DH + Neo-Ebenen").modifiers, neo.modifiers);
}

#[test]
fn keep_letters_only_takes_modifiers_the_letters_have() {
    let keysyms = keysyms();
    let base: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo_file("layouts.json")).unwrap()).unwrap();
    let error_with = |keep: serde_json::Value| {
        let mut json = base.clone();
        json["layouts"].as_array_mut().unwrap().push(serde_json::json!({
            "name": "Bad", "letters": "Colemak-DH ISO", "layersFrom": "Neo", "keepLetters": keep
        }));
        parse_layouts(&json.to_string(), &keysyms).unwrap_err()
    };
    // a is a letter in Neo, not a modifier
    let error = error_with(serde_json::json!(["1E"]));
    assert!(error.contains("Bad") && error.contains("not a modifier"), "{error}");
    // Right Ctrl is a modifier in Neo, but Colemak-DH ISO has no key there to keep
    let error = error_with(serde_json::json!(["1D+"]));
    assert!(error.contains("Bad") && error.contains("has no key"), "{error}");
    let error = error_with(serde_json::json!("56"));
    assert!(error.contains("keepLetters") && error.contains("array"), "{error}");
}

struct NoNativeKeys;

impl keykind_core::engine::Platform for NoNativeKeys {
    fn capslock(&self) -> bool {
        false
    }
    fn kana(&self) -> bool {
        false
    }
    fn vk_to_scan(&self, _vk: u16) -> u16 {
        0
    }
    fn char_key(&mut self, _c: char, _capslock: bool) -> Option<keykind_core::engine::CharKey> {
        None
    }
}

/// Typing through the engine in standalone mode: Colemak's AltGr+t is a dead acute, then e gives é
#[test]
fn colemak_dead_key_through_the_engine() {
    use keykind_core::engine::{Engine, EngineConfig, Input, KeyEvent, Output};
    let keysyms = keysyms();
    let layouts = shipped();
    let colemak = layouts.iter().position(|layout| layout.name == "Colemak").unwrap();
    let compose = keykind_core::compose::Compose::load(&repo_file("compose"), &keysyms).unwrap();
    let mut engine = Engine::new(layouts, keysyms, compose, EngineConfig::default());
    engine.set_active_layout(Some(colemak));
    engine.set_standalone(true);
    let mut out = Output::default();
    let mut typed = String::new();
    let mut key = |code: u16, extended: bool, down: bool| {
        out.clear();
        engine.handle(&KeyEvent { vk: 0, scan: Scancode::new(code, extended), down, injected: false }, &mut NoNativeKeys, &mut out);
        for input in &out.inputs {
            if let Input::Unicode { unit, down: true } = input {
                typed.extend(char::from_u32(u32::from(*unit)));
            }
        }
    };
    key(0x38, true, true);
    key(0x21, false, true);
    key(0x21, false, false);
    key(0x38, true, false);
    key(0x25, false, true);
    key(0x25, false, false);
    assert_eq!(typed, "é");
}

/// Ergo-L's AltGr layer: symbols for programming, dead keys on AltGr+Shift. Its own dead key (1DK, where QWERTY has
/// o) has an own keysym, see `ergo_l_own_dead_key`.
#[test]
fn ergo_l_symbols_and_dead_keys() {
    use keykind_core::engine::{Engine, EngineConfig, Input, KeyEvent, Output};
    let keysyms = keysyms();
    let layouts = shipped();
    let ergol = find(&layouts, "Ergo-L");
    assert_eq!(typed(ergol, 3, &[0x1E, 0x1F, 0x20, 0x21, 0x22]), "{()}=");
    assert_eq!(typed(ergol, 2, &[0x2E, 0x31, 0x34]), "?:;");
    assert_eq!(ergol.key(Scancode::new(0x18, false), 1).unwrap().keysym, keysyms.parse_keysym("own_ergol_1dk"));
    assert_eq!(ergol.key(Scancode::new(0x18, false), 4).unwrap().keysym, keysyms.parse_keysym("dead_acute"));
    assert_eq!(ergol.key(Scancode::new(0x33, false), 4).unwrap().keysym, keysyms.parse_keysym("dead_cedilla"));
    assert_eq!(ergol.key(Scancode::new(0x56, false), 1).unwrap().action, KeyAction::Char('<'));

    let index = layouts.iter().position(|layout| layout.name == "Ergo-L").unwrap();
    let compose = keykind_core::compose::Compose::load(&repo_file("compose"), &keysyms).unwrap();
    let mut engine = Engine::new(layouts, keysyms, compose, EngineConfig::default());
    engine.set_active_layout(Some(index));
    engine.set_standalone(true);
    let mut out = Output::default();
    let mut text = String::new();
    let mut key = |code: u16, extended: bool, down: bool| {
        out.clear();
        engine.handle(&KeyEvent { vk: 0, scan: Scancode::new(code, extended), down, injected: false }, &mut NoNativeKeys, &mut out);
        for input in &out.inputs {
            if let Input::Unicode { unit, down: true } = input {
                text.extend(char::from_u32(u32::from(*unit)));
            }
        }
    };
    // AltGr+Shift+(o key) = dead acute, then e; AltGr+Shift+(, key) = dead cedilla, then c
    for (dead, letter) in [(0x18, 0x20), (0x33, 0x11)] {
        key(0x38, true, true);
        key(0x2A, false, true);
        key(dead, false, true);
        key(dead, false, false);
        key(0x2A, false, false);
        key(0x38, true, false);
        key(letter, false, true);
        key(letter, false, false);
    }
    assert_eq!(text, "éç");
}

/// Typing through the engine on Ergo-L in standalone mode
fn ergo_l_typed(keys: &[(u16, bool)]) -> String {
    use keykind_core::engine::{Engine, EngineConfig, Input, KeyEvent, Output};
    let keysyms = keysyms();
    let layouts = shipped();
    let index = layouts.iter().position(|layout| layout.name == "Ergo-L").unwrap();
    let compose = keykind_core::compose::Compose::load(&repo_file("compose"), &keysyms).unwrap();
    let mut engine = Engine::new(layouts, keysyms, compose, EngineConfig::default());
    engine.set_active_layout(Some(index));
    engine.set_standalone(true);
    let mut out = Output::default();
    let mut text = String::new();
    for &(code, down) in keys {
        out.clear();
        engine.handle(&KeyEvent { vk: 0, scan: Scancode::new(code, false), down, injected: false }, &mut NoNativeKeys, &mut out);
        for input in &out.inputs {
            if let Input::Unicode { unit, down: true } = input {
                text.extend(char::from_u32(u32::from(*unit)));
            }
        }
    }
    text
}

/// Ergo-L's own dead key (★, where QWERTY has o) through compose/ergol.module
#[test]
fn ergo_l_own_dead_key() {
    const STAR: u16 = 0x18;
    let tap = |code: u16| [(code, true), (code, false)];
    let star_then = |code: u16| ergo_l_typed(&[tap(STAR), tap(code)].concat());
    // ★ s = é, ★ a = à, ★ o = œ, ★ Space = ’
    assert_eq!(star_then(0x1F), "é");
    assert_eq!(star_then(0x1E), "à");
    assert_eq!(star_then(0x12), "œ");
    assert_eq!(star_then(0x39), "’");
    // ★ ★ is the dead diaeresis: ★ ★ e = ë
    assert_eq!(ergo_l_typed(&[tap(STAR), tap(STAR), tap(0x20)].concat()), "ë");
    // With Shift: ★ Shift+s = É
    assert_eq!(ergo_l_typed(&[tap(STAR).as_slice(), &[(0x2A, true)], &tap(0x1F), &[(0x2A, false)]].concat()), "É");
}

/// Every sequence of compose/ergol.module can be typed on Ergo-L, and no other layout types its own keysym
#[test]
fn ergo_l_dead_key_sequences_are_on_its_keys() {
    let keysyms = keysyms();
    let layouts = shipped();
    let ergol = find(&layouts, "Ergo-L");
    let own = keysyms.parse_keysym("own_ergol_1dk");
    let module = std::fs::read_to_string(repo_file("compose").join("ergol.module")).unwrap();
    let mut count = 0;
    for line in module.lines() {
        let Some(entry) = keykind_core::compose::parse_line(line, &keysyms).unwrap() else { continue };
        assert_eq!(entry.keysyms[0], own, "{line}");
        for keysym in &entry.keysyms {
            assert!(ergol.map.values().any(|key| key.layers.iter().any(|k| k.keysym == *keysym)), "{line}");
        }
        count += 1;
    }
    assert!(count > 100, "{count}");
    for layout in layouts.iter().filter(|layout| layout.name != "Ergo-L") {
        assert!(layout.map.values().all(|key| key.layers.iter().all(|k| k.keysym != own)), "{}", layout.name);
    }
}

/// Canary, APTv3 and Ergo-L take shortcuts by letter, like Colemak and Dvorak, and so do their Neo-Ebenen variants
#[test]
fn alternative_layouts_take_shortcuts_by_letter() {
    let layouts = shipped();
    for name in ["Canary", "APTv3", "Ergo-L", "Canary + Neo-Ebenen", "APTv3 + Neo-Ebenen"] {
        assert_eq!(find(&layouts, name).shortcuts, keykind_core::layout::Shortcuts::Letter, "{name}");
    }
}

#[test]
fn canary_and_apt_with_neo_layers() {
    let layouts = shipped();
    let neo = find(&layouts, "Neo");
    for (name, home) in [("Canary + Neo-Ebenen", "crstbfneia"), ("APTv3 + Neo-Ebenen", "rsthkjneai")] {
        let module = find(&layouts, name);
        assert_eq!(typed(module, 1, &(0x1E..=0x27).collect::<Vec<_>>()), home, "{name}");
        assert_eq!(module.modifiers, neo.modifiers, "{name}");
        let scan = Scancode::new(0x20, false);
        assert_eq!(module.key(scan, 3), neo.key(scan, 3), "{name}");
    }
}

#[test]
fn layer_modules_need_earlier_layouts() {
    let keysyms = keysyms();
    let error = parse_layouts(r#"{"layouts": [{"name": "Early", "letters": "Later", "layersFrom": "Neo"}]}"#, &keysyms).unwrap_err();
    assert!(error.contains("Early") && error.contains("Later"), "{error}");
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo_file("layouts.json")).unwrap()).unwrap();
    json["layouts"].as_array_mut().unwrap().push(serde_json::json!({
        "name": "Bad", "letters": "Colemak", "layersFrom": "Neo", "byLetter": [2]
    }));
    let error = parse_layouts(&json.to_string(), &keysyms).unwrap_err();
    assert!(error.contains("Bad") && error.contains("byLetter"), "{error}");
}
