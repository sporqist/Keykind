//! Reads a Windows keyboard layout file (`KBDUSX.DLL` and so on) into a [`NativeLayout`], the same tables Windows
//! types with, without adding the layout to the language list. Used for keyboards whose firmware assumes another
//! layout (reneo-docs keyboards/SPEC.md, "Lesen als").
//!
//! Only files from System32 are loaded, by plain file name. The structures follow kbd.h of the Windows SDK; this
//! reads them for the architecture Keykind runs as (64-bit pointers on x64 and ARM64).

use std::ffi::c_void;

use keykind_core::keys::Scancode;
use keykind_core::native_layout::{NativeKey, NativeLayout, Produce};
use windows::core::{s, HSTRING};
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_FLAGS, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Special characters in the tables
const WCH_NONE: u16 = 0xF000;
const WCH_DEAD: u16 = 0xF001;
const WCH_LGTR: u16 = 0xF002;
/// Column index for undefined modifier combinations
const SHFT_INVALID: u8 = 0x0F;
/// VK_TO_WCHARS attributes
const CAPLOK: u8 = 0x01;
const CAPLOKALTGR: u8 = 0x04;
/// fLocaleFlags
const KLLF_ALTGR: u32 = 0x0001;

/// Mirrors kbd.h completely, including fields Keykind doesn't read
#[allow(dead_code)]
#[repr(C)]
struct KbdTables {
    char_modifiers: *const Modifiers,
    vk_to_wchar_table: *const VkToWcharTable,
    dead_key: *const DeadKey,
    key_names: *const c_void,
    key_names_ext: *const c_void,
    key_names_dead: *const c_void,
    vsc_to_vk: *const u16,
    max_vsc_to_vk: u8,
    vsc_to_vk_e0: *const VscVk,
    vsc_to_vk_e1: *const VscVk,
    locale_flags: u32,
    lg_max: u8,
    lg_entry_size: u8,
    ligature: *const u8,
    kbd_type: u32,
    kbd_sub_type: u32,
}

#[repr(C)]
struct Modifiers {
    vk_to_bit: *const VkToBit,
    max_mod_bits: u16,
    // ModNumber[max_mod_bits + 1] follows
    mod_number: [u8; 1],
}

#[repr(C)]
struct VkToBit {
    vk: u8,
    mod_bits: u8,
}

#[repr(C)]
struct VkToWcharTable {
    rows: *const u8,
    modifications: u8,
    row_size: u8,
}

#[allow(dead_code)]
#[repr(C)]
struct DeadKey {
    both: u32,
    composed: u16,
    flags: u16,
}

#[repr(C)]
struct VscVk {
    vsc: u8,
    vk: u16,
}

type KbdLayerDescriptor = unsafe extern "system" fn() -> *const KbdTables;

/// The layout file of a layout ID like "00020409" (US-International), from the registry
pub fn file_of(klid: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    if klid.len() != 8 || !klid.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let key = HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{klid}"));
    let mut buffer = [0u16; 64];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the buffer and its size match
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, windows::core::w!("Layout File"), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Loads a layout file from System32, e.g. "KBDUSX.DLL"
pub fn load(file: &str) -> Result<NativeLayout, String> {
    let lower = file.to_ascii_lowercase();
    if !lower.starts_with("kbd") || !lower.ends_with(".dll") || file.contains(['\\', '/', ':']) {
        return Err(format!("{file}: not a keyboard layout file name"));
    }
    load_from(file, LOAD_LIBRARY_SEARCH_SYSTEM32)
}

/// Loads a layout file; `flags` say where Windows looks for it
fn load_from(file: &str, flags: LOAD_LIBRARY_FLAGS) -> Result<NativeLayout, String> {
    // SAFETY: a keyboard layout file (from System32, or one of our own builds in tests); its descriptor function returns
    // a pointer into the file's static tables, which are read before the library is freed
    unsafe {
        let module = LoadLibraryExW(&HSTRING::from(file), None, flags).map_err(|e| format!("{file}: {e}"))?;
        let result = match GetProcAddress(module, s!("KbdLayerDescriptor")) {
            Some(function) => {
                let descriptor: KbdLayerDescriptor = std::mem::transmute(function);
                let tables = descriptor();
                if tables.is_null() { Err(format!("{file}: no tables")) } else { Ok(read(&*tables)) }
            }
            None => Err(format!("{file}: not a keyboard layout")),
        };
        let _ = FreeLibrary(module);
        result
    }
}

/// SAFETY (for the caller): `tables` comes from a loaded layout file and follows kbd.h
unsafe fn read(tables: &KbdTables) -> NativeLayout {
    let mut layout = NativeLayout { altgr: tables.locale_flags & KLLF_ALTGR != 0, ..NativeLayout::default() };
    // SAFETY: all pointers point into the layout file's tables; lists end as kbd.h says
    unsafe {
        // Scancodes
        for code in 0..u16::from(tables.max_vsc_to_vk) {
            let vk = (*tables.vsc_to_vk.add(usize::from(code)) & 0xFF) as u8;
            if vk != 0 && vk != 0xFF {
                layout.vk.insert(Scancode::new(code, false), vk);
            }
        }
        let mut e0 = tables.vsc_to_vk_e0;
        while !e0.is_null() && (*e0).vsc != 0 {
            layout.vk.insert(Scancode::new(u16::from((*e0).vsc), true), ((*e0).vk & 0xFF) as u8);
            e0 = e0.add(1);
        }

        // Modifiers
        let modifiers = &*tables.char_modifiers;
        let mut bit = modifiers.vk_to_bit;
        while (*bit).vk != 0 {
            layout.modifier_bits.push(((*bit).vk, (*bit).mod_bits));
            bit = bit.add(1);
        }
        let numbers = modifiers.mod_number.as_ptr();
        for bits in 0..=usize::from(modifiers.max_mod_bits) {
            let column = *numbers.add(bits);
            layout.column_of.push((column != SHFT_INVALID).then_some(usize::from(column)));
        }

        // Characters, one table per number of columns
        let mut table = tables.vk_to_wchar_table;
        while !(*table).rows.is_null() {
            let (columns, size) = (usize::from((*table).modifications), usize::from((*table).row_size));
            let mut row = (*table).rows;
            let mut previous: Option<u8> = None;
            while *row != 0 {
                let vk = *row;
                let attributes = *row.add(1);
                let chars: Vec<u16> = (0..columns).map(|i| u16::from_le_bytes([*row.add(2 + 2 * i), *row.add(3 + 2 * i)])).collect();
                if vk == 0xFF {
                    // The dead characters of the key in the row before
                    if let Some(key) = previous.and_then(|v| layout.keys.get_mut(&v)) {
                        for (column, ch) in chars.iter().enumerate() {
                            if let (Some(Some(Produce::Dead(_))), Some(c)) = (key.columns.get(column), char::from_u32(u32::from(*ch))) {
                                key.columns[column] = Some(Produce::Dead(c));
                            }
                        }
                    }
                } else {
                    let produce = |ch: u16| match ch {
                        WCH_NONE => None,
                        WCH_DEAD => Some(Produce::Dead('\0')),
                        WCH_LGTR => None,
                        ch => char::from_u32(u32::from(ch)).map(Produce::Char),
                    };
                    let key = NativeKey { columns: chars.iter().map(|c| produce(*c)).collect(), caps_lock: attributes & CAPLOK != 0, caps_lock_altgr: attributes & CAPLOKALTGR != 0 };
                    layout.keys.insert(vk, key);
                    previous = Some(vk);
                }
                row = row.add(size);
            }
            table = table.add(1);
        }

        // Ligatures: several characters for one key and column
        if !tables.ligature.is_null() && tables.lg_entry_size > 0 {
            let mut entry = tables.ligature;
            while *entry != 0 {
                let vk = *entry;
                let column = usize::from(u16::from_le_bytes([*entry.add(2), *entry.add(3)]));
                let text: String = (0..usize::from(tables.lg_max))
                    .map(|i| u16::from_le_bytes([*entry.add(4 + 2 * i), *entry.add(5 + 2 * i)]))
                    .take_while(|c| *c != WCH_NONE && *c != 0)
                    .filter_map(|c| char::from_u32(u32::from(c)))
                    .collect();
                if let Some(slot) = layout.keys.get_mut(&vk).and_then(|key| key.columns.get_mut(column)) {
                    *slot = Some(Produce::Ligature(layout.ligatures.len()));
                    layout.ligatures.push(text);
                }
                entry = entry.add(usize::from(tables.lg_entry_size));
            }
        }

        // Dead key combinations: low word the base character, high word the accent
        let mut dead = tables.dead_key;
        while !dead.is_null() && (*dead).both != 0 {
            let (base, accent) = ((*dead).both & 0xFFFF, (*dead).both >> 16);
            if let (Some(base), Some(accent), Some(composed)) = (char::from_u32(base), char::from_u32(accent), char::from_u32(u32::from((*dead).composed))) {
                layout.dead.insert((accent, base), composed);
            }
            dead = dead.add(1);
        }
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::*;
    use keykind_core::native_layout::{Action, Translator};

    fn type_keys(layout: &NativeLayout, keys: &[(u16, bool)]) -> String {
        let mut t = Translator::default();
        let mut out = String::new();
        for &(code, extended) in keys {
            let scan = Scancode::new(code, extended);
            if let Action::Text(text) = t.key(layout, scan, true) {
                out.push_str(&text);
            }
            t.key(layout, scan, false);
        }
        out
    }

    #[test]
    fn reads_us_international() {
        let file = file_of("00020409").expect("US-International is registered on every Windows");
        let layout = load(&file).unwrap();
        assert!(layout.altgr);
        // Q W E on the top row
        assert_eq!(layout.vk.get(&Scancode::new(0x10, false)), Some(&b'Q'));
        assert_eq!(type_keys(&layout, &[(0x10, false), (0x11, false), (0x12, false)]), "qwe");
        // ' is dead: ' e = é, ' space = '
        assert_eq!(type_keys(&layout, &[(0x28, false), (0x12, false), (0x28, false), (0x39, false)]), "é'");
        // AltGr+q = ä, AltGr+s = ß
        let mut t = Translator::default();
        let altgr = Scancode::new(0x38, true);
        t.key(&layout, altgr, true);
        assert_eq!(t.key(&layout, Scancode::new(0x10, false), true), Action::Text("ä".into()));
        assert_eq!(t.key(&layout, Scancode::new(0x1F, false), true), Action::Text("ß".into()));
    }

    #[test]
    fn reads_german_qwertz() {
        let layout = load(&file_of("00000407").unwrap()).unwrap();
        // Y and Z swapped, ^ is dead
        assert_eq!(layout.vk.get(&Scancode::new(0x15, false)), Some(&b'Z'));
        assert_eq!(type_keys(&layout, &[(0x15, false), (0x2C, false)]), "zy");
        assert_eq!(type_keys(&layout, &[(0x29, false), (0x18, false)]), "ô");
    }

    #[test]
    fn refuses_paths_and_other_files() {
        assert!(load(r"C:\temp\kbdus.dll").is_err());
        assert!(load("user32.dll").is_err());
        assert!(file_of("..\\x").is_none());
    }

    /// What a key of layouts.json types, in the driver's terms. `None`: nothing, or something a driver can't do
    /// (arrows, Page Up, undo and so on, on layer 4)
    fn expected(key: &keykind_core::layout::NeoKey) -> Option<Produce> {
        use keykind_core::layout::KeyAction;
        let digit = |k: u32, first: u32| char::from_digit(k - first, 10).unwrap();
        match (key.keysym, &key.action) {
            // The number pad's keys, also used on layer 4
            (k @ 0xFFB0..=0xFFB9, _) => Some(Produce::Char(digit(k, 0xFFB0))),
            (k @ 0xFFAA..=0xFFAF, _) => Some(Produce::Char(['*', '+', ',', '-', '.', '/'][(k - 0xFFAA) as usize])),
            (0xFF1B, _) => Some(Produce::Char('\u{1b}')),
            (0xFF09, _) => Some(Produce::Char('\t')),
            (0xFF0D, _) => Some(Produce::Char('\r')),
            (0xFF08, _) => None,
            (k @ 0x20..=0xFF, KeyAction::Vk { .. }) => char::from_u32(k).map(Produce::Char),
            // Compose (Multi_key) and the dead_* keysyms
            (0xFF20 | 0xFE50..=0xFE9F, KeyAction::Char(c)) => Some(Produce::Dead(*c)),
            (_, KeyAction::Char(c)) => Some(Produce::Char(*c)),
            (_, KeyAction::Vk { .. }) => None,
        }
    }

    /// Why a driver may differ from layouts.json on a key
    fn known_difference(scan: Scancode, layer: usize, driver: Option<Produce>, layout: Option<Produce>) -> Option<&'static str> {
        // The keypad, with ÷ and Num Lock
        let keypad = matches!((scan.code, scan.extended), (0x47..=0x53 | 0x37, false) | (0x45 | 0x35, true));
        match (driver, layout) {
            (Some(Produce::Dead('-')), Some(Produce::Dead('/'))) => Some("the stroke dead key stands for itself as - in the driver and as / in layouts.json"),
            (Some(Produce::Dead(a)), Some(Produce::Char(b))) if a == b && "↻˞".contains(a) => Some("a dead key in the driver, the start of compose sequences in Keykind"),
            (None, Some(_)) if keypad => Some("the drivers' keypad has fewer layers"),
            (None, Some(Produce::Char('\t' | '\r' | '\u{1b}'))) if layer == 4 => Some("Tab, Enter and Esc on layer 4 need Keykind, like the arrows"),
            (Some(Produce::Char(_)), None) if keypad && layer == 4 => Some("the keypad's layer 4 navigates in Keykind, the drivers type a symbol"),
            (Some(Produce::Char('⊗')), Some(Produce::Char('\u{20d7}'))) if keypad => Some("the keypad's 9 on layer 3 is another symbol"),
            (Some(Produce::Char('\t')), None) if layer >= 5 => Some("Tab isn't used on layers 5 and 6 in Keykind"),
            _ => None,
        }
    }

    /// Every key on every layer of every driver we build, against layouts.json (reneo-docs, drivers S8). Reads the
    /// drivers in `KEYKIND_DRIVERS`, which CI sets, or in dist\drivers if it's there.
    #[test]
    fn drivers_type_what_the_layouts_say() {
        use keykind_core::keys::ModKind;
        use keykind_core::keysym::Keysyms;
        use keykind_core::layout::parse_layouts;
        use keykind_core::native_layout::vk;
        use windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR;

        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let folder = match std::env::var_os("KEYKIND_DRIVERS") {
            Some(folder) => folder.into(),
            None if repo.join("dist/drivers").is_dir() => repo.join("dist/drivers"),
            None => return println!("No drivers built, nothing checked"),
        };
        let folder = std::path::absolute(folder.join(if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" })).unwrap();
        let keysyms = Keysyms::parse(&std::fs::read_to_string(repo.join("keysymdef.h")).unwrap());
        let layouts = parse_layouts(&std::fs::read_to_string(repo.join("layouts.json")).unwrap(), &keysyms).unwrap();
        let mut wrong = Vec::new();
        for spec in keykind_core::driver::DRIVERS {
            let driver = load_from(folder.join(spec.file).to_str().unwrap(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR).unwrap();
            let layout = layouts.iter().find(|l| l.name == spec.layout).unwrap();
            assert_eq!(layout.dll_name.as_deref(), Some(spec.file));
            // The driver's bit for a modifier, from the key layouts.json has it on
            let bit = |kind: ModKind| {
                let keys: Vec<u8> = match kind {
                    ModKind::Shift => vec![vk::SHIFT],
                    _ => layout.modifiers.iter().filter(|(_, m)| m.kind == kind).filter_map(|(scan, _)| driver.vk.get(scan).copied()).collect(),
                };
                driver.modifier_bits.iter().find(|(v, _)| keys.contains(v)).unwrap_or_else(|| panic!("{}: no {kind:?}", spec.file)).1
            };
            let mut seen = std::collections::BTreeSet::new();
            let mut same = 0;
            for (scan, entry) in &layout.map {
                for (i, key) in entry.layers.iter().enumerate() {
                    let bits = layout.layers[i].iter().filter(|(_, on)| *on).fold(0, |bits, (kind, _)| bits | bit(*kind));
                    // With Num Lock on, as Windows does it: the keypad's Home key is its 7
                    let vk = driver.vk.get(scan).map(|v| match (scan.extended, *v) {
                        (false, 0x24) => 0x67,
                        (false, 0x26) => 0x68,
                        (false, 0x21) => 0x69,
                        (false, 0x25) => 0x64,
                        (false, 0x0C) => 0x65,
                        (false, 0x27) => 0x66,
                        (false, 0x23) => 0x61,
                        (false, 0x28) => 0x62,
                        (false, 0x22) => 0x63,
                        (false, 0x2D) => 0x60,
                        (false, 0x2E) => 0x6E,
                        (_, v) => v,
                    });
                    let (driver, layout) = (vk.and_then(|vk| driver.produce(vk, bits, false)), expected(key));
                    if driver == layout {
                        same += 1;
                    } else if let Some(reason) = known_difference(*scan, i + 1, driver, layout) {
                        seen.insert(reason);
                    } else {
                        wrong.push(format!("{}: {scan:?}, layer {}: the driver has {driver:?}, layouts.json {layout:?}", spec.layout, i + 1));
                    }
                }
            }
            // A check that compares nothing would pass too, and a reason that no longer applies has to go
            assert!(same > 250, "{}: only {same} keys agree", spec.layout);
            assert_eq!(seen.len(), 7, "{}: only these differences are left: {seen:?}", spec.layout);
        }
        wrong.sort();
        assert!(wrong.is_empty(), "{} keys differ:\n{}", wrong.len(), wrong.join("\n"));
    }
}
