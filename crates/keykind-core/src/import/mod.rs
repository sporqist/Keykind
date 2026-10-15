//! Imports layouts from other tools into Keykind's format: Microsoft Keyboard Layout Creator (`.klc`) and Linux xkb
//! symbols files.
//!
//! The result is one entry for layouts.json, plus a compose module with the file's dead key combinations (Keykind types
//! dead keys through its compose rules, see `compose/*.module`). Whatever the importer can't carry over is listed in
//! the warnings instead of being dropped silently.

use serde_json::{json, Map, Value};

use crate::keys::{vk, Scancode};
use crate::keysym::{Keysyms, KEYSYM_VOID};

pub mod klc;
pub mod xkb;

/// An imported layout
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// One entry of the "layouts" array in layouts.json
    pub layout: Value,
    /// Lines for a compose module with all of the file's dead key combinations, if it has any. When some of them
    /// clash with Keykind's compose rules, [`crate::user_layouts::chosen_compose_module`] writes the module from the
    /// user's choices instead.
    pub compose: Option<String>,
    /// The file's dead key combinations, in file order
    pub dead_combinations: Vec<DeadCombination>,
    /// What couldn't be carried over, in plain words
    pub warnings: Vec<String>,
}

/// A dead key followed by a base character, e.g. ´ then e gives é
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadCombination {
    /// X keysym name of the dead key ("dead_acute")
    pub dead: &'static str,
    pub base: char,
    pub result: String,
}

impl DeadCombination {
    /// The line in a compose module: `<dead_acute> <e> : "é"`
    pub fn compose_line(&self) -> String {
        let escaped: String = self.result.chars().flat_map(|c| if c == '"' || c == '\\' { vec!['\\', c] } else { vec![c] }).collect();
        format!("<{}> <{}> : \"{escaped}\"", self.dead, keysym_name(self.base))
    }

    /// The keys as the user sees them, e.g. "´ e"
    pub fn sequence(&self) -> String {
        let dead = dead_key_char(self.dead).unwrap_or('?');
        let base = if self.base == ' ' { '␣' } else { self.base };
        format!("{dead} {base}")
    }
}

/// A compose module with the given dead key combinations
pub fn compose_module<'a>(layout_name: &str, combinations: impl IntoIterator<Item = &'a DeadCombination>) -> String {
    let mut text = format!("# Dead keys of the imported layout \"{layout_name}\"\n");
    for combination in combinations {
        text.push_str(&combination.compose_line());
        text.push('\n');
    }
    text
}

/// Imports a layout file by its content: KLC files start with `KBD`, xkb files contain `xkb_symbols`. `variant` picks
/// the xkb section (the one marked `default`, or the first, if not given).
pub fn import(bytes: &[u8], variant: Option<&str>, keysyms: &Keysyms) -> Result<Imported, String> {
    let text = decode(bytes);
    if text.contains("xkb_symbols") {
        xkb::import(&text, variant, keysyms)
    } else if text.lines().any(|line| line.trim_start().starts_with("KBD")) {
        klc::import(&text, keysyms)
    } else {
        Err("Neither a Keyboard Layout Creator file (.klc) nor an xkb symbols file".into())
    }
}

/// Text of a file: UTF-16 with byte order mark (KLC files are saved like that), else UTF-8
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], little: bool| {
        let units: Vec<u16> =
            bytes.chunks_exact(2).map(|pair| if little { u16::from_le_bytes([pair[0], pair[1]]) } else { u16::from_be_bytes([pair[0], pair[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// What one key produces on one layer
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Output {
    Nothing,
    Char(char),
    /// A dead key, by its X keysym name (e.g. "dead_acute")
    Dead(&'static str),
    /// A keysym without a character, e.g. "Left" or "KP_Enter"
    Keysym(String),
}

/// Dead keysyms and the characters files use for them. The first character of each is the one shown and sent.
pub(crate) const DEAD_KEYS: &[(&str, &[char])] = &[
    ("dead_grave", &['`', 'ˋ']),
    ("dead_acute", &['´', '\'', 'ˊ']),
    ("dead_circumflex", &['^', 'ˆ']),
    ("dead_tilde", &['~', '˜']),
    ("dead_macron", &['¯', 'ˉ']),
    ("dead_breve", &['˘']),
    ("dead_abovedot", &['˙']),
    ("dead_diaeresis", &['¨', '"']),
    ("dead_abovering", &['˚', '°']),
    ("dead_doubleacute", &['˝']),
    ("dead_caron", &['ˇ']),
    ("dead_cedilla", &['¸']),
    ("dead_ogonek", &['˛']),
    ("dead_belowdot", &['.']),
    ("dead_stroke", &['/']),
];

/// The character shown for a dead keysym ("dead_acute" is ´)
pub fn dead_key_char(dead: &str) -> Option<char> {
    DEAD_KEYS.iter().find(|(name, _)| *name == dead).map(|(_, chars)| chars[0])
}

/// The dead keysym for a character a file marks as dead key
pub(crate) fn dead_keysym(c: char) -> Option<&'static str> {
    DEAD_KEYS.iter().find(|(_, chars)| chars.contains(&c)).map(|(name, _)| *name)
}

/// Keysyms of keys that send a virtual key rather than a character
const VK_KEYSYMS: &[(&str, &str)] = &[
    ("BackSpace", "VK_BACK"), ("Tab", "VK_TAB"), ("ISO_Left_Tab", "VK_TAB"), ("Return", "VK_RETURN"), ("Escape", "VK_ESCAPE"),
    ("Delete", "VK_DELETE"), ("Insert", "VK_INSERT"), ("Home", "VK_HOME"), ("End", "VK_END"), ("Prior", "VK_PRIOR"),
    ("Page_Up", "VK_PRIOR"), ("Next", "VK_NEXT"), ("Page_Down", "VK_NEXT"), ("Left", "VK_LEFT"), ("Right", "VK_RIGHT"),
    ("Up", "VK_UP"), ("Down", "VK_DOWN"), ("KP_Enter", "VK_RETURN"), ("KP_Home", "VK_HOME"), ("KP_End", "VK_END"),
    ("KP_Prior", "VK_PRIOR"), ("KP_Next", "VK_NEXT"), ("KP_Left", "VK_LEFT"), ("KP_Right", "VK_RIGHT"), ("KP_Up", "VK_UP"),
    ("KP_Down", "VK_DOWN"), ("KP_Insert", "VK_INSERT"), ("KP_Delete", "VK_DELETE"), ("KP_0", "VK_NUMPAD0"), ("KP_1", "VK_NUMPAD1"),
    ("KP_2", "VK_NUMPAD2"), ("KP_3", "VK_NUMPAD3"), ("KP_4", "VK_NUMPAD4"), ("KP_5", "VK_NUMPAD5"), ("KP_6", "VK_NUMPAD6"),
    ("KP_7", "VK_NUMPAD7"), ("KP_8", "VK_NUMPAD8"), ("KP_9", "VK_NUMPAD9"), ("KP_Add", "VK_ADD"), ("KP_Subtract", "VK_SUBTRACT"),
    ("KP_Multiply", "VK_MULTIPLY"), ("KP_Divide", "VK_DIVIDE"), ("KP_Decimal", "VK_DECIMAL"),
];

/// Keysyms Keykind sends as virtual keys (navigation, numpad)
pub(crate) fn is_vk_keysym(name: &str) -> bool {
    VK_KEYSYMS.iter().any(|(k, _)| *k == name)
}

/// Collects the parts of a layouts.json entry
pub(crate) struct Builder {
    pub name: String,
    /// Scancode text ("38+") and modifier name ("RMod3"), in order
    pub modifiers: Vec<(String, String)>,
    /// Required modifier state per layer
    pub layers: Vec<Vec<(&'static str, bool)>>,
    /// Scancode and the output per layer
    pub keys: Vec<(Scancode, Vec<Output>)>,
    pub capslockable: Vec<Scancode>,
    /// "letter" or "position" (layouts.json "shortcuts"); `None` leaves Keykind's default
    pub shortcuts: Option<&'static str>,
    /// (dead keysym, base character, result)
    pub dead_combinations: Vec<(&'static str, char, String)>,
    pub warnings: Vec<String>,
}

impl Builder {
    pub fn new(name: String) -> Builder {
        let modifiers = [("2A", "LShift"), ("36+", "RShift"), ("1D", "LCtrl"), ("1D+", "RCtrl"), ("38", "LAlt")];
        Builder {
            name,
            modifiers: modifiers.iter().map(|(s, m)| (s.to_string(), m.to_string())).collect(),
            layers: Vec::new(),
            keys: Vec::new(),
            capslockable: Vec::new(),
            shortcuts: None,
            dead_combinations: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Adds a modifier key, replacing what the scancode did before
    pub fn modifier(&mut self, scan: Scancode, name: &str) {
        let text = scan.to_string();
        self.modifiers.retain(|(s, _)| *s != text);
        self.modifiers.push((text, name.to_string()));
        self.keys.retain(|(s, _)| *s != scan);
    }

    pub fn finish(self, keysyms: &Keysyms) -> Imported {
        let Builder { name, modifiers, layers, keys, capslockable, shortcuts, dead_combinations, mut warnings } = self;
        let modifier_scans: Vec<String> = modifiers.iter().map(|(s, _)| s.clone()).collect();

        let mut map = Map::new();
        for (scan, outputs) in &keys {
            if modifier_scans.contains(&scan.to_string()) {
                continue;
            }
            let entries: Vec<Value> = (0..layers.len())
                .map(|layer| {
                    let output = outputs.get(layer).unwrap_or(&Output::Nothing);
                    key_json(output, layer, keysyms, &mut warnings, *scan)
                })
                .collect();
            map.insert(scan.to_string(), Value::Array(entries));
        }

        let mut layout = Map::new();
        layout.insert("name".into(), Value::from(name.clone()));
        if let Some(shortcuts) = shortcuts {
            layout.insert("shortcuts".into(), Value::from(shortcuts));
        }
        layout.insert("modifiers".into(), modifiers.iter().map(|(s, m)| (s.clone(), Value::from(m.clone()))).collect::<Map<_, _>>().into());
        let layers: Vec<Value> =
            layers.iter().map(|req| req.iter().map(|(m, held)| (m.to_string(), Value::from(*held))).collect::<Map<_, _>>().into()).collect();
        layout.insert("layers".into(), layers.into());
        let capslockable: Vec<Value> = capslockable.iter().filter(|s| map.contains_key(&s.to_string())).map(|s| Value::from(s.to_string())).collect();
        layout.insert("capslockableKeys".into(), capslockable.into());
        layout.insert("map".into(), map.into());
        let layout = Value::Object(layout);

        let dead_combinations: Vec<DeadCombination> =
            dead_combinations.into_iter().map(|(dead, base, result)| DeadCombination { dead, base, result }).collect();
        let compose = (!dead_combinations.is_empty()).then(|| compose_module(&name, &dead_combinations));
        Imported { layout, compose, dead_combinations, warnings }
    }
}

/// The JSON of one key on one layer (layer 0 = first)
fn key_json(output: &Output, layer: usize, keysyms: &Keysyms, warnings: &mut Vec<String>, scan: Scancode) -> Value {
    match output {
        Output::Nothing => json!({}),
        // Letters on the first two layers send the letter's virtual key, like Neo, so shortcuts follow the letter
        Output::Char(c) if layer < 2 && c.is_ascii_alphabetic() => {
            json!({ "keysym": c.to_string(), "vk": format!("VK_KEY_{}", c.to_ascii_uppercase()), "label": c.to_string() })
        }
        Output::Char(' ') if layer < 2 => json!({ "keysym": "space", "vk": "VK_SPACE", "label": "␣" }),
        Output::Char(c) => json!({ "keysym": keysym_name(*c), "char": c.to_string() }),
        Output::Dead(name) => {
            let c = dead_key_char(name).unwrap_or(' ');
            json!({ "keysym": name, "char": c.to_string() })
        }
        Output::Keysym(name) => {
            if let Some((_, code)) = VK_KEYSYMS.iter().find(|(k, _)| k == name) {
                debug_assert!(vk::parse(code).is_some());
                return json!({ "keysym": name, "vk": code });
            }
            let keysym = keysyms.parse_keysym(name);
            match keysyms.to_char(keysym) {
                Some(c) => json!({ "keysym": name, "char": c.to_string() }),
                None => {
                    if keysym == KEYSYM_VOID {
                        warnings.push(format!("Key {scan}, layer {}: unknown keysym \"{name}\", left empty", layer + 1));
                        json!({})
                    } else {
                        warnings.push(format!("Key {scan}, layer {}: \"{name}\" has no character or key Keykind can send, kept for compose only", layer + 1));
                        json!({ "keysym": name })
                    }
                }
            }
        }
    }
}

/// Keysym name for a character: the character itself for letters and digits, else its Unicode form ("U00E9")
fn keysym_name(c: char) -> String {
    match c {
        ' ' => "space".into(),
        c if c.is_ascii_alphanumeric() => c.to_string(),
        c => format!("U{:04X}", c as u32),
    }
}
