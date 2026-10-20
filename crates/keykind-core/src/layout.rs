//! Keyboard layouts from layouts.json: which modifier sits where, which modifier combination selects which
//! layer, and what every key produces on every layer.

use std::collections::HashMap;

use serde_json::Value;

use crate::keys::{vk, ForcedModifiers, ModKind, Modifier, Scancode};
use crate::keysym::{Keysyms, KEYSYM_VOID};

// ─── Types ─────────────────────────────────────────────────────────────────────

/// What a key does on one layer
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    /// Send a virtual key (navigation keys, special keys), optionally forcing native modifiers
    Vk { vk: u16, mods: ForcedModifiers },
    /// Produce a character
    Char(char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NeoKey {
    pub keysym: u32,
    pub action: KeyAction,
    /// Label for the on-screen keyboard
    pub label: String,
}

impl NeoKey {
    /// Unmapped keys
    pub fn void() -> NeoKey {
        NeoKey { keysym: KEYSYM_VOID, action: KeyAction::Vk { vk: vk::VOID, mods: ForcedModifiers::NONE }, label: String::new() }
    }
}

#[derive(Clone, Debug)]
pub struct MapEntry {
    /// One entry per layer
    pub layers: Vec<NeoKey>,
    /// Is this key affected by Capslock (usually letters)
    pub capslockable: bool,
}

/// Required modifier state of a layer: kinds that must be held (`true`) or must not be held (`false`).
/// Kinds that aren't listed don't matter.
pub type LayerRequirement = Vec<(ModKind, bool)>;

/// What Ctrl, Alt and Win shortcuts follow in standalone mode
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shortcuts {
    /// The layout's letter: Ctrl+C is where the layout has C (like the Neo driver)
    #[default]
    Letter,
    /// The key position: Ctrl+C is where the Windows layout has C, the key goes to Windows unchanged
    Position,
}

impl Shortcuts {
    pub fn parse(text: &str) -> Option<Shortcuts> {
        match text {
            "letter" => Some(Shortcuts::Letter),
            "position" => Some(Shortcuts::Position),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub name: String,
    /// Name of the native driver DLL, if the layout has one (e.g. "kbdneo2.dll")
    pub dll_name: Option<String>,
    /// Optional "shortcuts" in layouts.json; config.json can override it per layout
    pub shortcuts: Shortcuts,
    pub modifiers: HashMap<Scancode, Modifier>,
    pub layers: Vec<LayerRequirement>,
    pub map: HashMap<Scancode, MapEntry>,
    /// The layout whose layers a module takes (`"layersFrom"` in layouts.json), e.g. "Neo" for "Colemak + Neo-Ebenen"
    pub layers_from: Option<String>,
    /// One of the user's own layouts (user-layouts.json)
    pub own: bool,
}

/// Where the quick menu lists a layout
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutGroup {
    /// Layouts with Neo's layer scheme of their own: a layer table with Mod4 that isn't taken from another layout
    NeoFamily,
    /// Everything else that ships with Keykind: other layouts, and modules that borrow Neo's layers
    Other,
    /// The user's own layouts
    Own,
}

impl Layout {
    /// The rule for the quick menu's groups: own layouts first, then a layer table of its own that uses Mod4 (Neo,
    /// Bone, KOY, ...), everything else is "other" (Colemak, Dvorak, "Colemak + Neo-Ebenen", ...)
    pub fn group(&self) -> LayoutGroup {
        if self.own {
            LayoutGroup::Own
        } else if self.layers_from.is_none() && self.layers.iter().any(|layer| layer.contains(&(ModKind::Mod4, true))) {
            LayoutGroup::NeoFamily
        } else {
            LayoutGroup::Other
        }
    }

    /// The key on the given layer (1-based, like everywhere else in Keykind)
    pub fn key(&self, scan: Scancode, layer: usize) -> Option<&NeoKey> {
        self.map.get(&scan).and_then(|entry| entry.layers.get(layer - 1))
    }

    pub fn is_capslockable(&self, scan: Scancode) -> bool {
        self.map.get(&scan).is_some_and(|entry| entry.capslockable)
    }
}

// ─── Loading ───────────────────────────────────────────────────────────────────

/// Shipped layouts that got a new name, as (old, new). config.json may still name them the old way.
pub const RENAMED_LAYOUTS: &[(&str, &str)] = &[("Colemak-DH ISO + Neo-Ebenen (Mod4 rechts)", "Colemak-DH ISO + Neo-Ebenen")];

/// The current name of a layout that config.json names, which may be an old one (see [`RENAMED_LAYOUTS`])
pub fn current_layout_name(name: &str) -> &str {
    RENAMED_LAYOUTS.iter().find(|(old, _)| *old == name).map_or(name, |(_, new)| new)
}

/// Loads all layouts from the content of layouts.json. Errors name the layout and key, so users can find mistakes
/// in their custom layouts.
pub fn parse_layouts(json: &str, keysyms: &Keysyms) -> Result<Vec<Layout>, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("layouts.json: {e}"))?;
    let array = root
        .get("layouts")
        .and_then(Value::as_array)
        .ok_or("layouts.json: \"layouts\" must be an array")?;
    let mut layouts: Vec<Layout> = Vec::with_capacity(array.len());
    for json in array {
        let layout = if json.get("layersFrom").is_some() { parse_module(json, &layouts)? } else { parse_layout(json, keysyms)? };
        layouts.push(layout);
    }
    Ok(layouts)
}

/// A layer module: the letters (layers 1 and 2) of one layout with the other layers and the modifiers of another,
/// e.g. Colemak letters with Neo's layers 3 and 4.
///
/// ```json
/// { "name": "Colemak + Neo-Ebenen", "letters": "Colemak", "layersFrom": "Neo", "byLetter": [5, 6] }
/// ```
///
/// Layers listed in `byLetter` follow the letter (Neo's Greek layers: ξ stays on x), all others the key position
/// (Neo's symbol and navigation layers). Both layouts must come earlier in the file.
///
/// `keepLetters` lists modifier keys of the module that keep the letter layout's key instead, e.g. `["56"]` for
/// Colemak-DH ISO, whose z sits on the ISO key where Neo has left Mod4. That modifier is then only on its other key.
fn parse_module(json: &Value, earlier: &[Layout]) -> Result<Layout, String> {
    let name = json.get("name").and_then(Value::as_str).ok_or("Every layout needs a \"name\"")?.to_string();
    parse_module_content(json, earlier, name.clone()).map_err(|e| format!("Layout '{name}': {e}"))
}

fn parse_module_content(json: &Value, earlier: &[Layout], name: String) -> Result<Layout, String> {
    let find = |field: &str| -> Result<&Layout, String> {
        let wanted = json.get(field).and_then(Value::as_str).ok_or_else(|| format!("\"{field}\" must name a layout"))?;
        earlier.iter().find(|layout| layout.name == wanted).ok_or_else(|| format!("\"{field}\": no layout '{wanted}' before this one"))
    };
    let letters = find("letters")?;
    let module = find("layersFrom")?;
    let mut by_letter = Vec::new();
    if let Some(list) = json.get("byLetter") {
        for layer in list.as_array().ok_or("\"byLetter\" must be an array")? {
            match layer.as_u64() {
                Some(layer @ 3..) if (layer as usize) <= module.layers.len() => by_letter.push(layer as usize),
                _ => return Err(format!("\"byLetter\" takes layer numbers from 3 to {}", module.layers.len())),
            }
        }
    }
    let mut modifiers = module.modifiers.clone();
    if let Some(list) = json.get("keepLetters") {
        for scan in list.as_array().ok_or("\"keepLetters\" must be an array of scancodes")? {
            let text = scan.as_str().ok_or("\"keepLetters\" must be an array of scancodes")?;
            let scan = Scancode::parse(text)?;
            if modifiers.remove(&scan).is_none() {
                return Err(format!("\"keepLetters\": {text} is not a modifier of '{}'", module.name));
            }
            if !letters.map.contains_key(&scan) {
                return Err(format!("\"keepLetters\": '{}' has no key {text}", letters.name));
            }
        }
    }
    let shortcuts = match json.get("shortcuts") {
        None => letters.shortcuts,
        Some(value) => value.as_str().and_then(Shortcuts::parse).ok_or("\"shortcuts\" must be \"letter\" or \"position\"")?,
    };

    // The module's key with the same letter on layer 1, for the layers that follow the letter. The same position
    // wins, for keys that exist twice (Tab on the main block and on the numpad).
    let same_letter = |scan: Scancode, key: &NeoKey| {
        let has_letter = |entry: &&MapEntry| entry.layers.first().is_some_and(|first| first.keysym == key.keysym);
        module.map.get(&scan).filter(has_letter).or_else(|| module.map.values().find(has_letter))
    };

    let mut map = HashMap::new();
    for (&scan, entry) in &module.map {
        map.insert(scan, entry.clone());
    }
    for (&scan, entry) in &letters.map {
        // The module's modifiers win: Caps Lock and the ISO keys become Mod3 and Mod4
        if modifiers.contains_key(&scan) {
            continue;
        }
        let Some(first) = entry.layers.first() else { continue };
        let lettered = same_letter(scan, first);
        let positional = module.map.get(&scan);
        let layers = (1..=module.layers.len())
            .map(|layer| match layer {
                1 | 2 => entry.layers.get(layer - 1).cloned().unwrap_or_else(NeoKey::void),
                _ => {
                    let source = if by_letter.contains(&layer) { lettered } else { positional };
                    source.and_then(|e| e.layers.get(layer - 1)).cloned().unwrap_or_else(NeoKey::void)
                }
            })
            .collect();
        map.insert(scan, MapEntry { layers, capslockable: entry.capslockable });
    }

    Ok(Layout { name, dll_name: None, shortcuts, modifiers, layers: module.layers.clone(), map, layers_from: Some(module.name.clone()), own: false })
}

fn parse_layout(json: &Value, keysyms: &Keysyms) -> Result<Layout, String> {
    let name = json.get("name").and_then(Value::as_str).ok_or("Every layout needs a \"name\"")?.to_string();
    parse_layout_content(json, keysyms, name.clone()).map_err(|e| format!("Layout '{name}': {e}"))
}

fn parse_layout_content(json: &Value, keysyms: &Keysyms, name: String) -> Result<Layout, String> {
    let dll_name = match json.get("dllName") {
        None => None,
        Some(value) => Some(value.as_str().ok_or("\"dllName\" must be a string")?.to_string()),
    };

    let shortcuts = match json.get("shortcuts") {
        None => Shortcuts::default(),
        Some(value) => value.as_str().and_then(Shortcuts::parse).ok_or("\"shortcuts\" must be \"letter\" or \"position\"")?,
    };

    let mut modifiers = HashMap::new();
    for (scancode, modifier) in object(json, "modifiers")? {
        let modifier = modifier.as_str().ok_or_else(|| format!("Modifier of key {scancode} must be a string"))?;
        modifiers.insert(Scancode::parse(scancode)?, Modifier::parse(modifier)?);
    }

    let mut layers = Vec::new();
    for layer in array(json, "layers")? {
        let layer = layer.as_object().ok_or("Every layer must be an object")?;
        let mut requirement = LayerRequirement::new();
        for (modifier, held) in layer {
            let held = held.as_bool().ok_or_else(|| format!("Layer modifier {modifier} must be true or false"))?;
            requirement.push((Modifier::parse(modifier)?.kind, held));
        }
        layers.push(requirement);
    }

    let mut map = HashMap::new();
    for (scancode_text, keys) in object(json, "map")? {
        let scancode = Scancode::parse(scancode_text)?;
        if map.contains_key(&scancode) {
            return Err(format!("Key {scancode_text} is mapped more than once"));
        }
        let keys = keys.as_array().ok_or_else(|| format!("Key {scancode_text} must be an array"))?;
        if keys.len() < layers.len() {
            return Err(format!(
                "Key {scancode_text} has {} entries, but the layout defines {} layers",
                keys.len(),
                layers.len()
            ));
        }
        let layer_keys = keys[..layers.len()]
            .iter()
            .enumerate()
            .map(|(i, key)| parse_key(key, keysyms).map_err(|e| format!("Key {scancode_text}, layer {}: {e}", i + 1)))
            .collect::<Result<Vec<_>, _>>()?;
        map.insert(scancode, MapEntry { layers: layer_keys, capslockable: false });
    }

    for scancode in array(json, "capslockableKeys")? {
        let text = scancode.as_str().ok_or("Capslockable keys must be strings")?;
        let entry = map
            .get_mut(&Scancode::parse(text)?)
            .ok_or_else(|| format!("Capslockable key {text} is not mapped"))?;
        entry.capslockable = true;
    }

    Ok(Layout { name, dll_name, shortcuts, modifiers, layers, map, layers_from: None, own: false })
}

fn parse_key(json: &Value, keysyms: &Keysyms) -> Result<NeoKey, String> {
    let text = |field: &str| -> Result<Option<&str>, String> {
        match json.get(field) {
            None => Ok(None),
            Some(value) => value.as_str().map(Some).ok_or_else(|| format!("\"{field}\" must be a string")),
        }
    };

    let keysym = text("keysym")?.map_or(KEYSYM_VOID, |name| keysyms.parse_keysym(name));

    let action = if let Some(name) = text("vk")? {
        let code = vk::parse(name).ok_or_else(|| format!("Unknown virtual key '{name}'"))?;
        let mut mods = ForcedModifiers::NONE;
        if let Some(object) = json.get("mods") {
            let object = object.as_object().ok_or("\"mods\" must be an object")?;
            for (modifier, pressed) in object {
                let pressed = pressed.as_bool().ok_or_else(|| format!("Modifier {modifier} must be true or false"))?;
                // Only native modifiers can be forced, others are ignored (like the D version)
                mods.set(Modifier::parse(modifier)?, pressed);
            }
        }
        KeyAction::Vk { vk: code, mods }
    } else if let Some(chars) = text("char")? {
        let mut iter = chars.chars();
        match (iter.next(), iter.next()) {
            (Some(c), None) => KeyAction::Char(c),
            _ => return Err(format!("\"char\" must be exactly one character, got \"{chars}\"")),
        }
    } else {
        NeoKey::void().action
    };

    let label = match (text("label")?, &action) {
        (Some(label), _) => label.to_string(),
        (None, KeyAction::Char(c)) => c.to_string(),
        (None, _) => String::new(),
    };

    Ok(NeoKey { keysym, action, label })
}

fn object<'a>(json: &'a Value, field: &str) -> Result<&'a serde_json::Map<String, Value>, String> {
    json.get(field).and_then(Value::as_object).ok_or_else(|| format!("\"{field}\" must be an object"))
}

fn array<'a>(json: &'a Value, field: &str) -> Result<&'a Vec<Value>, String> {
    json.get(field).and_then(Value::as_array).ok_or_else(|| format!("\"{field}\" must be an array"))
}
