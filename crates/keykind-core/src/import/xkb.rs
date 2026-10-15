//! Linux xkb symbols files: one `xkb_symbols "<variant>" { ... }` section with `key <AC01> { [ a, A, ... ] };` lines.
//!
//! Levels become Keykind layers: levels 1 to 4 are Shift and level 3 (Mod3), levels 5 to 8 add level 5 (Mod4), like Neo's
//! own xkb files. Keys that switch levels (`ISO_Level3_Shift`, `ISO_Level5_Shift`) become Keykind's modifiers. Included
//! files can't be read, except the common level switches; everything else they would add is listed as a warning.

use super::{is_vk_keysym, Builder, Imported, Output, DEAD_KEYS};
use crate::keys::Scancode;
use crate::keysym::Keysyms;

/// xkb key names and their scancodes
const KEYS: &[(&str, u16, bool)] = &[
    ("TLDE", 0x29, false), ("AE01", 0x02, false), ("AE02", 0x03, false), ("AE03", 0x04, false), ("AE04", 0x05, false),
    ("AE05", 0x06, false), ("AE06", 0x07, false), ("AE07", 0x08, false), ("AE08", 0x09, false), ("AE09", 0x0A, false),
    ("AE10", 0x0B, false), ("AE11", 0x0C, false), ("AE12", 0x0D, false), ("AD01", 0x10, false), ("AD02", 0x11, false),
    ("AD03", 0x12, false), ("AD04", 0x13, false), ("AD05", 0x14, false), ("AD06", 0x15, false), ("AD07", 0x16, false),
    ("AD08", 0x17, false), ("AD09", 0x18, false), ("AD10", 0x19, false), ("AD11", 0x1A, false), ("AD12", 0x1B, false),
    ("AC01", 0x1E, false), ("AC02", 0x1F, false), ("AC03", 0x20, false), ("AC04", 0x21, false), ("AC05", 0x22, false),
    ("AC06", 0x23, false), ("AC07", 0x24, false), ("AC08", 0x25, false), ("AC09", 0x26, false), ("AC10", 0x27, false),
    ("AC11", 0x28, false), ("AC12", 0x2B, false), ("BKSL", 0x2B, false), ("LSGT", 0x56, false), ("AB01", 0x2C, false),
    ("AB02", 0x2D, false), ("AB03", 0x2E, false), ("AB04", 0x2F, false), ("AB05", 0x30, false), ("AB06", 0x31, false),
    ("AB07", 0x32, false), ("AB08", 0x33, false), ("AB09", 0x34, false), ("AB10", 0x35, false), ("SPCE", 0x39, false),
    ("CAPS", 0x3A, false), ("RALT", 0x38, true), ("TAB", 0x0F, false), ("BKSP", 0x0E, false), ("RTRN", 0x1C, false),
    ("KP7", 0x47, false), ("KP8", 0x48, false), ("KP9", 0x49, false), ("KPSU", 0x4A, false), ("KP4", 0x4B, false),
    ("KP5", 0x4C, false), ("KP6", 0x4D, false), ("KPAD", 0x4E, false), ("KP1", 0x4F, false), ("KP2", 0x50, false),
    ("KP3", 0x51, false), ("KP0", 0x52, false), ("KPDL", 0x53, false), ("KPDV", 0x35, true), ("KPMU", 0x37, false),
];

/// Keys on the right side get "R" modifiers, the others "L"
fn side(name: &str) -> &'static str {
    if matches!(name, "RALT" | "BKSL" | "AC12" | "RTSH" | "RCTL") { "R" } else { "L" }
}

/// Includes that only place a level switch, and what they mean for Keykind
const LEVEL_INCLUDES: &[(&str, &str, &str)] = &[
    ("level3(ralt_switch)", "RALT", "Mod3"),
    ("level3(caps_switch)", "CAPS", "Mod3"),
    ("level3(bksl_switch)", "BKSL", "Mod3"),
    ("level3(lsgt_switch)", "LSGT", "Mod3"),
    ("level5(lsgt_switch)", "LSGT", "Mod4"),
    ("level5(lsgt_switch_lock)", "LSGT", "Mod4"),
    ("level5(ralt_switch)", "RALT", "Mod4"),
    ("level5(ralt_switch_lock)", "RALT", "Mod4"),
];

fn scancode(name: &str) -> Option<Scancode> {
    KEYS.iter().find(|(n, ..)| *n == name).map(|&(_, code, extended)| Scancode::new(code, extended))
}

/// Removes `//` and `/* */` comments (`#` is also a comment in xkb files)
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let line_comment = rest.find("//").into_iter().chain(rest.find('#')).min();
        let block_comment = rest.find("/*");
        match (line_comment, block_comment) {
            (Some(l), b) if b.is_none_or(|b| l < b) => {
                out.push_str(&rest[..l]);
                rest = rest[l..].find('\n').map_or("", |n| &rest[l + n..]);
            }
            (_, Some(b)) => {
                out.push_str(&rest[..b]);
                rest = rest[b..].find("*/").map_or("", |e| &rest[b + e + 2..]);
            }
            _ => {
                out.push_str(rest);
                rest = "";
            }
        }
    }
    out
}

/// Splits at `separator` outside brackets, braces and quotes
fn split_top(text: &str, separator: char) -> Vec<&str> {
    let (mut parts, mut depth, mut quoted, mut start) = (Vec::new(), 0i32, false, 0);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '{' | '(' if !quoted => depth += 1,
            ']' | '}' | ')' if !quoted => depth -= 1,
            c if c == separator && depth == 0 && !quoted => {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The sections of a file: (variant name, marked default, body)
fn sections(text: &str) -> Vec<(String, bool, &str)> {
    let mut found = Vec::new();
    let mut rest = text;
    let mut offset = 0;
    while let Some(at) = rest.find("xkb_symbols") {
        let before = &text[..offset + at];
        let flags = before.rsplit(['}', ';']).next().unwrap_or("");
        let after = &rest[at..];
        let Some(open) = after.find('{') else { break };
        let header = &after[..open];
        let name = header.split('"').nth(1).unwrap_or("").to_string();
        // The matching closing brace
        let mut depth = 0;
        let mut end = None;
        for (i, c) in after[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        found.push((name, flags.split_whitespace().any(|w| w == "default"), &after[open + 1..end]));
        offset += at + end + 1;
        rest = &text[offset..];
    }
    found
}

pub fn import(text: &str, variant: Option<&str>, keysyms: &Keysyms) -> Result<Imported, String> {
    let text = strip_comments(text);
    let sections = sections(&text);
    let (variant_name, _, body) = match variant {
        Some(wanted) => sections.iter().find(|(name, ..)| name == wanted).ok_or_else(|| format!("No xkb_symbols \"{wanted}\" in the file"))?,
        None => sections.iter().find(|(_, default, _)| *default).or(sections.first()).ok_or("No xkb_symbols section in the file")?,
    };
    let mut warnings = Vec::new();
    let mut builder = Builder::new(variant_name.clone());
    let mut keys: Vec<(String, Vec<String>)> = Vec::new();
    let mut switches: Vec<(String, &'static str)> = Vec::new();

    // Includes have no semicolon, so they're taken out of the body first
    let mut statements = String::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = ["include", "augment", "replace", "override"].iter().find_map(|w| trimmed.strip_prefix(w)) {
            let included = rest.trim().trim_matches('"');
            for part in included.split('+').filter(|p| !p.is_empty()) {
                match LEVEL_INCLUDES.iter().find(|(name, ..)| *name == part) {
                    Some(&(_, key, kind)) => switches.push((key.to_string(), kind)),
                    None => warnings.push(format!("Included \"{part}\" can't be read; keys only defined there are missing")),
                }
            }
        } else {
            statements.push_str(line);
            statements.push('\n');
        }
    }

    let mut ignored_modifier_map = false;
    for statement in split_top(&statements, ';') {
        let statement = statement.trim();
        if let Some(name_part) = statement.strip_prefix("name[") {
            if let Some(value) = name_part.split('"').nth(1) {
                builder.name = value.to_string();
            }
        } else if let Some(rest) = statement.strip_prefix("key") {
            let rest = rest.trim();
            let Some(key_name) = rest.strip_prefix('<').and_then(|r| r.split('>').next()) else { continue };
            let inner = rest[rest.find('{').map_or(rest.len(), |i| i + 1)..rest.rfind('}').unwrap_or(rest.len())].trim();
            let mut groups = 0;
            for part in split_top(inner, ',') {
                let part = part.trim();
                let list = if part.starts_with('[') {
                    Some(part)
                } else if let Some(symbols) = part.strip_prefix("symbols[") {
                    symbols.split_once('=').map(|(_, list)| list.trim())
                } else {
                    if part.starts_with("actions") {
                        warnings.push(format!("Key <{key_name}>: actions aren't supported and were left out"));
                    }
                    None
                };
                let Some(list) = list else { continue };
                groups += 1;
                if groups > 1 {
                    warnings.push(format!("Key <{key_name}>: only the first group is imported"));
                    continue;
                }
                let symbols: Vec<String> = list.trim_matches(['[', ']']).split(',').map(|s| s.trim().to_string()).collect();
                keys.push((key_name.to_string(), symbols));
            }
        } else if statement.starts_with("modifier_map") {
            ignored_modifier_map = true;
        }
    }
    if ignored_modifier_map {
        warnings.push("modifier_map lines were ignored; Keykind takes its modifiers from the level switch keys".into());
    }

    // Level switch keys inside the section
    for (name, symbols) in &keys {
        match symbols.first().map(String::as_str) {
            Some("ISO_Level3_Shift" | "ISO_Level3_Latch" | "ISO_Level3_Lock") => switches.push((name.clone(), "Mod3")),
            Some("ISO_Level5_Shift" | "ISO_Level5_Latch" | "ISO_Level5_Lock") => switches.push((name.clone(), "Mod4")),
            _ => {}
        }
    }

    let levels = keys.iter().map(|(_, s)| s.len()).max().unwrap_or(0).min(8);
    if keys.iter().any(|(_, s)| s.len() > 8) {
        warnings.push("Levels above 8 were left out".into());
    }
    if levels >= 3 && !switches.iter().any(|(_, kind)| *kind == "Mod3") {
        warnings.push("No level 3 key found; right Alt (AltGr) is used".into());
        switches.push(("RALT".into(), "Mod3"));
    }
    if levels >= 5 && !switches.iter().any(|(_, kind)| *kind == "Mod4") {
        warnings.push("No level 5 key found; the key left of Y/Z (ISO key) is used".into());
        switches.push(("LSGT".into(), "Mod4"));
    }
    for (name, kind) in &switches {
        match scancode(name) {
            Some(scan) => builder.modifier(scan, &format!("{}{kind}", side(name))),
            None => warnings.push(format!("Level switch key <{name}> is unknown to Keykind")),
        }
    }

    // Level n is layer n; requirements only name the modifiers the layout has
    for level in 0..levels {
        let mut requirement = vec![("Shift", level % 2 == 1)];
        if levels >= 3 {
            requirement.push(("Mod3", level % 4 >= 2));
        }
        if levels >= 5 {
            requirement.push(("Mod4", level >= 4));
        }
        builder.layers.push(requirement);
    }

    let switch_scans: Vec<Scancode> = switches.iter().filter_map(|(name, _)| scancode(name)).collect();
    for (name, symbols) in keys {
        let Some(scan) = scancode(&name) else {
            warnings.push(format!("Key <{name}> is unknown to Keykind and was left out"));
            continue;
        };
        if switch_scans.contains(&scan) {
            continue;
        }
        let outputs: Vec<Output> = symbols.iter().take(levels).map(|symbol| output(symbol, keysyms)).collect();
        // Letters whose second level is the capital: Caps Lock applies
        if let (Some(Output::Char(lower)), Some(Output::Char(upper))) = (outputs.first(), outputs.get(1)) {
            if lower.is_lowercase() && lower.to_uppercase().eq([*upper]) {
                builder.capslockable.push(scan);
            }
        }
        builder.keys.push((scan, outputs));
    }

    let mut imported = builder.finish(keysyms);
    warnings.append(&mut imported.warnings);
    imported.warnings = warnings;
    Ok(imported)
}

/// A keysym of the file: a character where it has one (so letters behave like Neo's), else the keysym itself
fn output(symbol: &str, keysyms: &Keysyms) -> Output {
    match symbol {
        "" | "NoSymbol" | "VoidSymbol" => Output::Nothing,
        dead if dead.starts_with("dead_") => match DEAD_KEYS.iter().find(|(name, _)| *name == dead) {
            Some((name, _)) => Output::Dead(name),
            None => Output::Keysym(dead.to_string()),
        },
        name if is_vk_keysym(name) => Output::Keysym(name.to_string()),
        name => match keysyms.to_char(keysyms.parse_keysym(name)) {
            Some(c) if !c.is_control() => Output::Char(c),
            _ => Output::Keysym(name.to_string()),
        },
    }
}
