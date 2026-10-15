//! Microsoft Keyboard Layout Creator files (`.klc`): the `SHIFTSTATE`, `LAYOUT`, `DEADKEY` and `LIGATURE` sections.
//!
//! Shift states become Keykind layers: 0 (none), 1 (Shift), 6 (AltGr) and 7 (Shift+AltGr). AltGr becomes Keykind's Mod3
//! on right Alt, the way Windows layouts use it. Ctrl columns only hold control characters in practice and are left
//! out.

use std::collections::HashMap;

use super::{dead_keysym, Builder, Imported, Output};
use crate::keys::Scancode;
use crate::keysym::Keysyms;

/// A cell of the LAYOUT or DEADKEY tables
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    None,
    Char(char),
    Dead(char),
    Ligature,
}

fn cell(text: &str) -> Result<Cell, String> {
    if text == "-1" {
        return Ok(Cell::None);
    }
    if text == "%%" {
        return Ok(Cell::Ligature);
    }
    let (value, dead) = match text.strip_suffix('@') {
        Some(value) => (value, true),
        None => (text, false),
    };
    let mut chars = value.chars();
    let c = match (chars.next(), chars.next()) {
        // A single character is written as itself ("q", "1")
        (Some(c), None) => c,
        _ => u32::from_str_radix(value, 16).ok().and_then(char::from_u32).ok_or_else(|| format!("\"{text}\" is not a character"))?,
    };
    Ok(if dead { Cell::Dead(c) } else { Cell::Char(c) })
}

/// KLC scancodes: two hex digits, `e0` before them for extended keys
fn scancode(text: &str) -> Option<Scancode> {
    let lower = text.to_ascii_lowercase();
    let (hex, extended) = match lower.strip_prefix("e0") {
        Some(hex) if hex.len() == 2 => (hex.to_string(), true),
        _ => (lower, false),
    };
    (hex.len() == 2).then(|| u16::from_str_radix(&hex, 16).ok()).flatten().map(|code| Scancode::new(code, extended))
}

/// The meaningful part of a line: without comments, split at tabs and spaces
fn fields(line: &str) -> Vec<&str> {
    line.split("//").next().unwrap_or("").split_whitespace().collect()
}

const SECTIONS: &[&str] = &[
    "KBD", "COPYRIGHT", "COMPANY", "LOCALENAME", "LOCALEID", "VERSION", "ATTRIBUTES", "SHIFTSTATE", "LAYOUT", "DEADKEY",
    "LIGATURE", "KEYNAME", "KEYNAME_EXT", "KEYNAME_DEAD", "DESCRIPTIONS", "LANGUAGENAMES", "ENDKBD",
];

pub fn import(text: &str, keysyms: &Keysyms) -> Result<Imported, String> {
    let mut name = String::from("Imported layout");
    let mut shift_states: Vec<u8> = Vec::new();
    // Scancode, virtual key name, Caps Lock attribute, cells per shift state
    let mut rows: Vec<(Scancode, String, String, Vec<Cell>)> = Vec::new();
    let mut dead_tables: Vec<(char, Vec<(char, Cell)>)> = Vec::new();
    // (virtual key name, column) → characters
    let mut ligatures: HashMap<(String, usize), Vec<char>> = HashMap::new();
    let mut warnings = Vec::new();
    let mut section = "";

    for line in text.lines() {
        let f = fields(line);
        let Some(&first) = f.first() else { continue };
        if let Some(&keyword) = SECTIONS.iter().find(|s| **s == first) {
            section = keyword;
            match keyword {
                "KBD" => {
                    // KBD <file name> "<description>"
                    if let Some(start) = line.find('"') {
                        let rest = &line[start + 1..];
                        name = rest[..rest.find('"').unwrap_or(rest.len())].to_string();
                    } else if let Some(file) = f.get(1) {
                        name = file.to_string();
                    }
                }
                "DEADKEY" => {
                    let accent = f.get(1).map(|v| cell(v)).transpose()?;
                    match accent {
                        Some(Cell::Char(c)) => dead_tables.push((c, Vec::new())),
                        _ => return Err(format!("DEADKEY without a character: {line}")),
                    }
                }
                _ => {}
            }
            continue;
        }
        match section {
            "SHIFTSTATE" => shift_states.push(first.parse().map_err(|_| format!("Invalid shift state: {line}"))?),
            "LAYOUT" => {
                if first == "-1" {
                    // The second row of an SGCap key (other characters with Caps Lock); warned about at the key
                    continue;
                }
                let scan = scancode(first).ok_or_else(|| format!("Invalid scancode in LAYOUT: {line}"))?;
                if f.len() < 3 {
                    return Err(format!("LAYOUT line too short: {line}"));
                }
                let cells = f[3..].iter().map(|c| cell(c)).collect::<Result<Vec<_>, _>>()?;
                rows.push((scan, f[1].to_string(), f[2].to_string(), cells));
            }
            "DEADKEY" if f.len() >= 2 => {
                let (base, result) = (cell(f[0])?, cell(f[1])?);
                if let (Cell::Char(base), Some((_, table))) = (base, dead_tables.last_mut()) {
                    table.push((base, result));
                }
            }
            "LIGATURE" if f.len() >= 3 => {
                let column: usize = f[1].parse().map_err(|_| format!("Invalid LIGATURE line: {line}"))?;
                let chars = f[2..].iter().filter_map(|c| match cell(c) {
                    Ok(Cell::Char(c)) => Some(c),
                    _ => None,
                });
                ligatures.insert((f[0].to_string(), column), chars.collect());
            }
            _ => {}
        }
    }
    if shift_states.is_empty() || rows.is_empty() {
        return Err("The file has no SHIFTSTATE or LAYOUT section".into());
    }

    // Shift states Keykind can represent, in layer order
    let mut builder = Builder::new(name);
    const LAYERS: [(u8, bool, bool); 4] = [(0, false, false), (1, true, false), (6, false, true), (7, true, true)];
    let uses_altgr = shift_states.iter().any(|s| *s == 6 || *s == 7);
    let used: Vec<(u8, bool, bool)> = LAYERS.iter().copied().filter(|(state, ..)| shift_states.contains(state)).collect();
    for &(_, shift, altgr) in &used {
        builder.layers.push(if uses_altgr { vec![("Shift", shift), ("Mod3", altgr)] } else { vec![("Shift", shift)] });
    }
    if uses_altgr {
        builder.modifier(Scancode::new(0x38, true), "RMod3");
    }
    for state in &shift_states {
        if !LAYERS.iter().any(|(s, ..)| s == state) && !matches!(state, 2 | 3) {
            warnings.push(format!("Shift state {state} (with Alt or Ctrl) has no Keykind layer and was left out"));
        }
    }

    // Per letter on layer 1: is the key's virtual key that letter
    let mut letter_vks: Vec<bool> = Vec::new();
    for (scan, vk_name, caps, cells) in rows {
        let mut outputs = Vec::new();
        for &(state, ..) in &used {
            let column = shift_states.iter().position(|s| *s == state).expect("from shift_states");
            let output = match cells.get(column).copied().unwrap_or(Cell::None) {
                Cell::None => Output::Nothing,
                Cell::Char(c) if c.is_control() => Output::Nothing,
                Cell::Char(c) => Output::Char(c),
                Cell::Dead(c) => match dead_keysym(c) {
                    Some(name) => Output::Dead(name),
                    None => {
                        warnings.push(format!("Key {scan}: dead key \"{c}\" has no counterpart in Keykind, it types \"{c}\" directly"));
                        Output::Char(c)
                    }
                },
                Cell::Ligature => match ligatures.get(&(vk_name.clone(), column)).map(Vec::as_slice) {
                    Some([c]) => Output::Char(*c),
                    Some(chars) => {
                        let text: String = chars.iter().collect();
                        warnings.push(format!("Key {scan}: \"{text}\" (several characters on one key) isn't supported, left empty"));
                        Output::Nothing
                    }
                    None => {
                        warnings.push(format!("Key {scan}: ligature without a LIGATURE entry, left empty"));
                        Output::Nothing
                    }
                },
            };
            outputs.push(output);
        }
        let ctrl_text = shift_states.iter().enumerate().filter(|(_, s)| matches!(s, 2 | 3)).any(|(column, _)| {
            matches!(cells.get(column), Some(Cell::Char(c)) if !c.is_control() && *c != ' ') || matches!(cells.get(column), Some(Cell::Dead(_)))
        });
        if ctrl_text {
            warnings.push(format!("Key {scan}: characters with Ctrl aren't supported, Ctrl keeps its shortcuts"));
        }
        match caps.as_str() {
            "SGCap" => {
                warnings.push(format!("Key {scan}: other characters with Caps Lock (SGCap) aren't supported, Caps Lock acts like Shift"));
                builder.capslockable.push(scan);
            }
            value => {
                if value.parse::<u8>().is_ok_and(|v| v & 1 != 0) {
                    builder.capslockable.push(scan);
                }
            }
        }
        // Windows sends a layout's virtual keys with Ctrl: letters on keys whose virtual key is another letter mean
        // the layout keeps its shortcuts in place (like "Dvorak - QWERTY ⌘")
        if let Some(Output::Char(c)) = outputs.first() {
            if c.is_ascii_alphabetic() && vk_name.len() == 1 {
                letter_vks.push(vk_name.eq_ignore_ascii_case(&c.to_string()));
            }
        }
        builder.keys.push((scan, outputs));
    }
    builder.shortcuts = Some(if letter_vks.iter().filter(|same| !**same).count() > letter_vks.len() / 2 { "position" } else { "letter" });

    for (accent, table) in dead_tables {
        let Some(dead) = dead_keysym(accent) else {
            warnings.push(format!("Dead key \"{accent}\" has no counterpart in Keykind; its {} combinations were left out", table.len()));
            continue;
        };
        for (base, result) in table {
            match result {
                Cell::Char(c) => builder.dead_combinations.push((dead, base, c.to_string())),
                Cell::Dead(c) => warnings.push(format!("Dead key \"{accent}\" + \"{base}\" gives another dead key (\"{c}\"), which isn't supported")),
                _ => {}
            }
        }
    }
    let mut imported = builder.finish(keysyms);
    warnings.append(&mut imported.warnings);
    imported.warnings = warnings;
    Ok(imported)
}
