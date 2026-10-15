//! Importing layouts from Keyboard Layout Creator and xkb files. The fixtures are small made-up files, not copies of
//! real layouts.

mod common;

use common::keysyms;
use keykind_core::compose::Compose;
use keykind_core::engine::{CharKey, Engine, EngineConfig, Input, KeyEvent, Output, Platform};
use keykind_core::import::{self, Imported};
use keykind_core::keys::{vk, Scancode};
use keykind_core::layout::{parse_layouts, Layout, Shortcuts};
use serde_json::{json, Value};

const KLC: &str = "\
KBD\tkbdtiny\t\"Tiny Test\"

COPYRIGHT\t\"none\"
LOCALEID\t\"00000409\"
VERSION\t1.0

ATTRIBUTES
ALTGR

SHIFTSTATE

0\t//Column 4
1\t//Column 5 : Shft
2\t//Column 6 :       Ctrl
6\t//Column 7 :       Ctrl Alt
7\t//Column 8 : Shft  Ctrl Alt

LAYOUT\t\t;an extra '@' at the end is a dead key

//SC\tVK_\t\tCap\t0\t1\t2\t6\t7
//--\t----\t\t----\t----\t----\t----\t----\t----

10\tQ\t\t1\tq\tQ\t-1\t0040\t-1\t\t// q, Q, @
11\tW\t\t1\tw\tW\t-1\t%%\t-1
12\tE\t\t1\te\tE\t-1\t20ac\t-1
1a\tOEM_4\t\t0\t005b\t007b\t001b\t-1\t-1
28\tOEM_7\t\t0\t00b4@\t0022@\t-1\t-1\t-1
39\tSPACE\t\t0\t0020\t0020\t0020\t-1\t-1

LIGATURE

//VK_\tMod#\tChar0\tChar1
W\t3\t0077\t0077

DEADKEY\t00b4

0065\t00e9\t// e -> é
0020\t00b4\t// space -> ´

DEADKEY\t0022

0061\t00e4\t// a -> ä

KEYNAME

01\tEsc

ENDKBD
";

const XKB: &str = r#"
// A made-up layout with six levels
default partial alphanumeric_keys
xkb_symbols "tiny" {
    include "us(basic)"
    name[Group1]= "Tiny xkb";

    key <AD01> { [ q, Q, at, Greek_OMEGA, Prior, NoSymbol ] };
    key <AC03> { type[Group1] = "EIGHT_LEVEL", [ e, E, EuroSign, dead_acute, Left, Right ] };
    key <CAPS> { [ ISO_Level3_Shift ] };
    key <LSGT> { [ ISO_Level5_Shift ] };
    key <AB01> { [ y, Y ], [ z, Z ] };
    key <FK01> { [ F1 ] };
    modifier_map Mod5 { <LSGT> };
};

xkb_symbols "other" {
    key <AD01> { [ x, X ] };
    /* comments { with braces } are ignored */
};
"#;

fn parse(imported: &Imported) -> Layout {
    let file = json!({ "layouts": [imported.layout.clone()] });
    parse_layouts(&file.to_string(), &keysyms()).unwrap().remove(0)
}

fn key<'a>(imported: &'a Imported, scan: &str, layer: usize) -> &'a Value {
    &imported.layout["map"][scan][layer]
}

fn warned(imported: &Imported, part: &str) -> bool {
    imported.warnings.iter().any(|w| w.contains(part))
}

#[test]
fn klc_becomes_a_layout() {
    let imported = import::import(KLC.as_bytes(), None, &keysyms()).unwrap();
    assert_eq!(imported.layout["name"], "Tiny Test");
    assert_eq!(imported.layout["shortcuts"], "letter");
    assert_eq!(imported.layout["modifiers"]["38+"], "RMod3");
    // Ctrl (shift state 2) isn't a layer
    assert_eq!(imported.layout["layers"].as_array().unwrap().len(), 4);
    assert_eq!(key(&imported, "10", 0), &json!({ "keysym": "q", "vk": "VK_KEY_Q", "label": "q" }));
    assert_eq!(key(&imported, "10", 2)["char"], "@");
    assert_eq!(key(&imported, "12", 2)["char"], "€");
    assert_eq!(key(&imported, "28", 0), &json!({ "keysym": "dead_acute", "char": "´" }));
    assert_eq!(key(&imported, "28", 1)["keysym"], "dead_diaeresis");
    assert_eq!(key(&imported, "39", 0)["vk"], "VK_SPACE");
    assert_eq!(imported.layout["capslockableKeys"], json!(["10", "11", "12"]));
    // Two characters on one key can't be typed by Keykind: said, not dropped silently
    assert_eq!(key(&imported, "11", 2), &json!({}));
    assert!(warned(&imported, "\"ww\""), "{:?}", imported.warnings);
    assert!(!warned(&imported, "Key 39"), "a space with Ctrl is normal: {:?}", imported.warnings);

    let compose = imported.compose.as_deref().unwrap();
    assert!(compose.contains("<dead_acute> <e> : \"é\""), "{compose}");
    assert!(compose.contains("<dead_diaeresis> <a> : \"ä\""), "{compose}");

    let layout = parse(&imported);
    assert_eq!(layout.shortcuts, Shortcuts::Letter);
    assert_eq!(layout.layers.len(), 4);
}

#[test]
fn klc_with_qwerty_shortcuts_follows_the_position() {
    // Dvorak letters on keys that keep their QWERTY virtual keys
    let klc = "KBD\tdvq\t\"Dvorak QWERTY shortcuts\"\nSHIFTSTATE\n0\n1\nLAYOUT\n10\tQ\t1\t0027\t0022\n11\tW\t1\t002c\t003c\n12\tE\t1\t002e\t003e\n13\tR\t1\tp\tP\n14\tT\t1\ty\tY\n15\tY\t1\tf\tF\nENDKBD\n";
    let imported = import::import(klc.as_bytes(), None, &keysyms()).unwrap();
    assert_eq!(imported.layout["shortcuts"], "position");
    // Only Shift: no Mod3 in the layers
    assert_eq!(imported.layout["layers"], json!([{ "Shift": false }, { "Shift": true }]));
}

#[test]
fn klc_files_in_utf16_are_read() {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(KLC.encode_utf16().flat_map(u16::to_le_bytes));
    let imported = import::import(&bytes, None, &keysyms()).unwrap();
    assert_eq!(imported.layout["name"], "Tiny Test");
}

#[test]
fn xkb_becomes_a_layout() {
    let imported = import::import(XKB.as_bytes(), None, &keysyms()).unwrap();
    assert_eq!(imported.layout["name"], "Tiny xkb");
    assert_eq!(imported.layout["modifiers"]["3A"], "LMod3");
    assert_eq!(imported.layout["modifiers"]["56"], "LMod4");
    assert_eq!(imported.layout.get("shortcuts"), None);
    let layers = imported.layout["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 6);
    assert_eq!(layers[4], json!({ "Shift": false, "Mod3": false, "Mod4": true }));
    assert_eq!(key(&imported, "10", 0)["vk"], "VK_KEY_Q");
    assert_eq!(key(&imported, "10", 2)["char"], "@");
    assert_eq!(key(&imported, "10", 3)["char"], "Ω");
    assert_eq!(key(&imported, "10", 4), &json!({ "keysym": "Prior", "vk": "VK_PRIOR" }));
    assert_eq!(key(&imported, "10", 5), &json!({}));
    // <AC03> is scancode 20
    assert_eq!(key(&imported, "20", 3)["keysym"], "dead_acute");
    assert_eq!(key(&imported, "20", 4)["vk"], "VK_LEFT");
    // Level switch keys are modifiers, not mapped keys
    assert!(imported.layout["map"].get("3A").is_none());
    assert_eq!(imported.layout["capslockableKeys"], json!(["10", "20", "2C"]));

    for part in ["us(basic)", "only the first group", "<FK01>", "modifier_map"] {
        assert!(warned(&imported, part), "{part}: {:?}", imported.warnings);
    }
    assert_eq!(parse(&imported).layers.len(), 6);

    let other = import::import(XKB.as_bytes(), Some("other"), &keysyms()).unwrap();
    assert_eq!(other.layout["name"], "other");
    assert_eq!(other.layout["layers"].as_array().unwrap().len(), 2);
    assert!(import::import(XKB.as_bytes(), Some("missing"), &keysyms()).is_err());
}

#[test]
fn other_files_are_refused() {
    assert!(import::import(b"{ \"layouts\": [] }", None, &keysyms()).is_err());
}

// ─── Typing with an imported layout ────────────────────────────────────────────

struct NoNativeKeys;

impl Platform for NoNativeKeys {
    fn capslock(&self) -> bool {
        false
    }
    fn kana(&self) -> bool {
        false
    }
    fn vk_to_scan(&self, _vk: u16) -> u16 {
        0
    }
    fn char_key(&mut self, _c: char, _capslock: bool) -> Option<CharKey> {
        None
    }
}

/// Types the keys in standalone mode and returns what was sent: virtual keys and Unicode characters on key down
fn type_keys(imported: &Imported, keys: &[(u16, bool)]) -> Vec<String> {
    let keysyms = keysyms();
    let compose = Compose::from_modules(&[], &[imported.compose.as_deref().unwrap_or("")], &keysyms);
    let mut engine = Engine::new(vec![parse(imported)], keysyms, compose, EngineConfig::default());
    engine.set_active_layout(Some(0));
    engine.set_standalone(true);
    let mut sent = Vec::new();
    let mut held: Vec<(u16, bool)> = Vec::new();
    let mut press = |engine: &mut Engine, code: u16, extended: bool, down: bool| {
        let mut out = Output::default();
        engine.handle(&KeyEvent { vk: 0, scan: Scancode::new(code, extended), down, injected: false }, &mut NoNativeKeys, &mut out);
        for input in &out.inputs {
            match *input {
                Input::Key { vk: code, down: true, .. } => sent.push(format!("vk {}", vk::name(code).unwrap_or("?"))),
                Input::Unicode { unit, down: true } => sent.push(char::from_u32(u32::from(unit)).unwrap_or('?').to_string()),
                _ => {}
            }
        }
    };
    for &(code, extended) in keys {
        // AltGr is held while the next key is typed
        if (code, extended) == (0x38, true) {
            press(&mut engine, code, extended, true);
            held.push((code, extended));
            continue;
        }
        press(&mut engine, code, extended, true);
        press(&mut engine, code, extended, false);
        for (code, extended) in held.drain(..) {
            press(&mut engine, code, extended, false);
        }
    }
    sent
}

#[test]
fn an_imported_klc_layout_types() {
    let imported = import::import(KLC.as_bytes(), None, &keysyms()).unwrap();
    let altgr = (0x38, true);
    let sent = type_keys(&imported, &[(0x10, false), altgr, (0x12, false), (0x28, false), (0x12, false)]);
    assert_eq!(sent, ["vk KEY_Q", "€", "é"]);
}
