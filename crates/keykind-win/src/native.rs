//! Native layout tables: what the Windows keyboard layout of the focused window produces.
//!
//! In standalone mode characters are sent as native key combinations where possible, because some programs (games,
//! remote desktops) don't understand Unicode packets. The D version asked `VkKeyScanEx` and `ToUnicodeEx` on every key
//! press (`sendUTF16OrKeyCombo` in source/reneo.d). Here the same questions are asked once per layout, so the hook
//! only reads tables. `ToUnicodeEx` is called with the flag that leaves the keyboard state alone, so looking up dead
//! keys no longer needs the D version's second call to clear them.

use std::collections::HashMap;

use keykind_core::engine::{CharKey, Platform};
use keykind_core::keys::vk;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayoutList, MapVirtualKeyExW, ToUnicodeEx, VkKeyScanExW, HKL, MAPVK_VK_TO_VSC,
};

use crate::detect;

/// `ToUnicodeEx` flag: don't change the keyboard state (Windows 10 1607 and later)
const TO_UNICODE_KEEP_STATE: u32 = 0x4;

// ─── Tables ────────────────────────────────────────────────────────────────────

pub struct NativeTable {
    vk_to_scan: [u16; 256],
    /// Characters that have a native key combination, with Capslock off (0) and on (1)
    chars: [HashMap<u16, CharKey>; 2],
}

impl NativeTable {
    pub fn build(hkl: HKL) -> NativeTable {
        let mut vk_to_scan = [0u16; 256];
        for (code, scan) in vk_to_scan.iter_mut().enumerate() {
            // SAFETY: plain FFI call without pointers
            *scan = unsafe { MapVirtualKeyExW(code as u32, MAPVK_VK_TO_VSC, Some(hkl)) } as u16;
        }

        // Every character the layout produces with Shift, Ctrl and Alt in any combination is a candidate
        let mut candidates = Vec::with_capacity(512);
        for code in 1..=0xFE {
            for state in 0..8 {
                for capslock in [false, true] {
                    let mut buffer = [0u16; 4];
                    let count = to_unicode(hkl, code, state & 1 != 0, state & 2 != 0, state & 4 != 0, capslock, &mut buffer);
                    if count > 0 {
                        candidates.extend_from_slice(&buffer[..count as usize]);
                    }
                }
            }
        }
        candidates.sort_unstable();
        candidates.dedup();

        // Then ask Windows for the canonical combination of each candidate, and check it like the D version did
        let mut chars = [HashMap::new(), HashMap::new()];
        for unit in candidates.into_iter().filter(|u| !(0xD800..=0xDFFF).contains(u)) {
            // SAFETY: plain FFI call without pointers
            let result = unsafe { VkKeyScanExW(unit, hkl) } as u16;
            let (code, high) = (result & 0xFF, result >> 8);
            let (shift, ctrl, alt) = (high & 1 != 0, high & 2 != 0, high & 4 != 0);
            // Kana, Mod5 and Mod6 are too exotic to send. Ctrl alone (control characters like U+007F from
            // Ctrl+Backspace) can't be sent either: only Shift and AltGr are forced. The D version sent the key without
            // Ctrl then, which produced the wrong character.
            if code == 0xFF || high & 0x38 != 0 || (ctrl && !alt) {
                continue;
            }
            for capslock in [false, true] {
                let mut buffer = [0u16; 4];
                // Dead keys (-1) and combinations that produce something else (e.g. because of Capslock) are sent as
                // Unicode packets instead
                if to_unicode(hkl, code, shift, ctrl, alt, capslock, &mut buffer) > 0 && buffer[0] == unit {
                    let key = CharKey { vk: code, scan: vk_to_scan[usize::from(code)], shift, altgr: alt };
                    chars[usize::from(capslock)].insert(unit, key);
                }
            }
        }

        NativeTable { vk_to_scan, chars }
    }

    pub fn vk_to_scan(&self, code: u16) -> u16 {
        self.vk_to_scan.get(usize::from(code)).copied().unwrap_or(0)
    }

    pub fn char_key(&self, c: char, capslock: bool) -> Option<CharKey> {
        let unit = u16::try_from(u32::from(c)).ok()?;
        self.chars[usize::from(capslock)].get(&unit).copied()
    }
}

/// `ToUnicodeEx` for a hypothetical keyboard state in which only the given modifiers are held
fn to_unicode(hkl: HKL, code: u16, shift: bool, ctrl: bool, alt: bool, capslock: bool, buffer: &mut [u16]) -> i32 {
    let mut state = [0u8; 256];
    if shift {
        state[usize::from(vk::SHIFT)] = 0x80;
    }
    if ctrl {
        state[usize::from(vk::CONTROL)] = 0x80;
    }
    if alt {
        state[usize::from(vk::MENU)] = 0x80;
    }
    if capslock {
        state[usize::from(vk::CAPITAL)] = 0x01;
    }
    // SAFETY: the state array and buffer are valid for the duration of the call
    unsafe { ToUnicodeEx(u32::from(code), 0, &state, buffer, TO_UNICODE_KEEP_STATE, Some(hkl)) }
}

// ─── Cache per input locale ────────────────────────────────────────────────────

pub struct NativeLayout {
    pub hkl: HKL,
    /// File name of the layout's driver, e.g. "kbdneo2.dll". `None` if the registry doesn't know it.
    pub dll_name: Option<String>,
    pub table: NativeTable,
}

/// Registry lookups and table building are too slow for the hook, so they happen once per input locale
#[derive(Default)]
pub struct NativeLayouts {
    entries: Vec<NativeLayout>,
}

impl NativeLayouts {
    /// Loads all installed input locales, so the hook usually finds everything prepared
    pub fn load_installed() -> NativeLayouts {
        let mut layouts = NativeLayouts::default();
        // SAFETY: first call asks for the count, second fills a buffer of that size
        let count = unsafe { GetKeyboardLayoutList(None) };
        let mut list = vec![HKL::default(); count.max(0) as usize];
        let filled = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
        list.truncate(filled.max(0) as usize);
        for hkl in list {
            layouts.get_or_load(hkl);
        }
        layouts
    }

    pub fn find(&self, hkl: HKL) -> Option<usize> {
        self.entries.iter().position(|entry| entry.hkl == hkl)
    }

    /// Index of the input locale's entry. Loads it if it's new: that only happens in the hook for a layout that was
    /// installed while Keykind runs, and takes a few milliseconds, far below `LowLevelHooksTimeout`.
    pub fn get_or_load(&mut self, hkl: HKL) -> usize {
        if let Some(index) = self.find(hkl) {
            return index;
        }
        self.entries.push(NativeLayout { hkl, dll_name: detect::layout_dll_name(hkl), table: NativeTable::build(hkl) });
        self.entries.len() - 1
    }

    pub fn get(&self, index: usize) -> &NativeLayout {
        &self.entries[index]
    }
}

// ─── Platform ──────────────────────────────────────────────────────────────────

/// What the engine asks Windows, answered from the native table of the current input locale
pub struct NativePlatform<'a> {
    pub table: Option<&'a NativeTable>,
}

impl Platform for NativePlatform<'_> {
    fn capslock(&self) -> bool {
        toggled(vk::CAPITAL)
    }

    fn kana(&self) -> bool {
        toggled(vk::KANA)
    }

    fn vk_to_scan(&self, code: u16) -> u16 {
        self.table.map_or(0, |table| table.vk_to_scan(code))
    }

    fn char_key(&mut self, c: char, capslock: bool) -> Option<CharKey> {
        self.table.and_then(|table| table.char_key(c, capslock))
    }
}

pub fn toggled(code: u16) -> bool {
    // SAFETY: plain FFI call without pointers
    unsafe { GetKeyState(i32::from(code)) & 1 != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Input locales are per user, so these tests only check the ones that happen to be installed
    fn installed(hkl: isize) -> Option<NativeLayout> {
        let mut layouts = NativeLayouts::load_installed();
        let index = layouts.find(HKL(hkl as _))?;
        Some(layouts.entries.swap_remove(index))
    }

    #[test]
    fn every_entry_produces_its_character() {
        let layouts = NativeLayouts::load_installed();
        assert!(!layouts.entries.is_empty());
        for layout in &layouts.entries {
            for (capslock, chars) in layout.table.chars.iter().enumerate() {
                for (&unit, key) in chars {
                    let mut buffer = [0u16; 4];
                    // AltGr is Ctrl+Alt
                    let count = to_unicode(layout.hkl, key.vk, key.shift, key.altgr, key.altgr, capslock == 1, &mut buffer);
                    assert!(count > 0 && buffer[0] == unit, "{:?}: U+{unit:04X} from {key:?}", layout.hkl);
                }
            }
        }
    }

    #[test]
    fn us_layout() {
        let Some(us) = installed(0x0409_0409) else { return };
        let key = |c, capslock| us.table.char_key(c, capslock);
        assert_eq!(key('a', false), Some(CharKey { vk: 0x41, scan: 0x1E, shift: false, altgr: false }));
        assert_eq!(key('A', false), Some(CharKey { vk: 0x41, scan: 0x1E, shift: true, altgr: false }));
        assert_eq!(key('@', false), Some(CharKey { vk: 0x32, scan: 0x03, shift: true, altgr: false }));
        // With Capslock the letter keys produce the other case, like the D version they're sent as Unicode then
        assert_eq!(key('a', true), None);
        assert!(key('1', true).is_some());
        assert_eq!(key('ä', false), None);
        assert_eq!(key('𝔸', false), None);
        assert_eq!(us.table.vk_to_scan(vk::LEFT), 0x4B);
        assert_eq!(us.dll_name.as_deref().map(str::to_ascii_lowercase).as_deref(), Some("kbdus.dll"));
    }

    #[test]
    fn german_layout() {
        let Some(de) = installed(0x0407_0407) else { return };
        let key = |c| de.table.char_key(c, false);
        assert_eq!(key('z'), Some(CharKey { vk: 0x5A, scan: 0x15, shift: false, altgr: false }));
        assert_eq!(key('@'), Some(CharKey { vk: 0x51, scan: 0x10, shift: false, altgr: true }));
        assert_eq!(key('ß').map(|k| k.scan), Some(0x0C));
        // Dead keys
        assert_eq!(key('^'), None);
        assert_eq!(key('´'), None);
        assert_eq!(de.dll_name.as_deref().map(str::to_ascii_lowercase).as_deref(), Some("kbdgr.dll"));
    }
}
