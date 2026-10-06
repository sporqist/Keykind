//! A Windows keyboard layout as data, and typing with it (reneo-docs keyboards/SPEC.md, "Reading as another
//! layout").
//!
//! The Windows side reads a layout file's tables (`KbdLayerDescriptor`) into a [`NativeLayout`]; [`Translator`] then
//! turns a keyboard's keystrokes into what that layout would type, with modifiers, Caps Lock and dead keys, the way
//! Windows does. A keyboard whose firmware does Neo on top of US-International is read with US-International's
//! tables, whatever layout Windows itself uses.

use std::collections::HashMap;

use crate::keys::Scancode;

/// Virtual keys the translator needs to know
pub mod vk {
    pub const SHIFT: u8 = 0x10;
    pub const CONTROL: u8 = 0x11;
    pub const MENU: u8 = 0x12;
    pub const CAPITAL: u8 = 0x14;
    pub const LSHIFT: u8 = 0xA0;
    pub const RSHIFT: u8 = 0xA1;
    pub const LCONTROL: u8 = 0xA2;
    pub const RCONTROL: u8 = 0xA3;
    pub const LMENU: u8 = 0xA4;
    pub const RMENU: u8 = 0xA5;
    pub const LWIN: u8 = 0x5B;
    pub const RWIN: u8 = 0x5C;
}

/// Modifier bits as in Windows' kbd.h
pub const KBDSHIFT: u8 = 1;
pub const KBDCTRL: u8 = 2;
pub const KBDALT: u8 = 4;

/// What one key produces in one modifier column
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Produce {
    Char(char),
    /// A dead key: the accent, waiting for the next key
    Dead(char),
    /// Several characters (Windows calls it a ligature)
    Ligature(usize),
}

/// One key of the layout: what it produces per modifier column, and whether Caps Lock acts like Shift on it
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeKey {
    pub columns: Vec<Option<Produce>>,
    /// CAPLOK
    pub caps_lock: bool,
    /// CAPLOKALTGR: Caps Lock also shifts the AltGr column
    pub caps_lock_altgr: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeLayout {
    /// Scancode to virtual key (low byte of Windows' table entries)
    pub vk: HashMap<Scancode, u8>,
    /// Which modifier bits each modifier key sets (VK_SHIFT → KBDSHIFT and so on)
    pub modifier_bits: Vec<(u8, u8)>,
    /// Modifier bits to column index; `None` for combinations the layout doesn't define
    pub column_of: Vec<Option<usize>>,
    pub keys: HashMap<u8, NativeKey>,
    /// (accent, base) to the composed character
    pub dead: HashMap<(char, char), char>,
    pub ligatures: Vec<String>,
    /// KLLF_ALTGR: right Alt is AltGr (Ctrl+Alt)
    pub altgr: bool,
}

impl NativeLayout {
    pub fn column(&self, bits: u8) -> Option<usize> {
        self.column_of.get(usize::from(bits)).copied().flatten()
    }

    /// What `vk` produces with these modifier bits and Caps Lock state
    pub fn produce(&self, vk: u8, bits: u8, caps_lock: bool) -> Option<Produce> {
        let key = self.keys.get(&vk)?;
        let altgr = bits & (KBDCTRL | KBDALT) == KBDCTRL | KBDALT;
        let shifted_by_caps = caps_lock && if altgr { key.caps_lock_altgr } else { key.caps_lock };
        let bits = if shifted_by_caps { bits ^ KBDSHIFT } else { bits };
        key.columns.get(self.column(bits)?).copied().flatten()
    }
}

/// What a keystroke on a keyboard read with a [`NativeLayout`] should do
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Type these characters
    Text(String),
    /// A dead key went down: nothing to type yet
    Dead,
    /// A shortcut (Ctrl, Alt without AltGr, or Win held): the layout's unshifted character on this key, so the host
    /// layout's key for the same letter can be pressed (Ctrl+Z stays undo)
    Shortcut(char),
    /// Not a character key (modifiers, arrows, F keys, key releases): pass it on as it is
    Pass,
}

/// Typing state of one keyboard read with a layout
#[derive(Debug, Default)]
pub struct Translator {
    held: Vec<u8>,
    caps_lock: bool,
    dead: Option<char>,
}

impl Translator {
    pub fn key(&mut self, layout: &NativeLayout, scan: Scancode, down: bool) -> Action {
        let Some(&vk) = layout.vk.get(&scan) else { return Action::Pass };
        if is_modifier(vk) {
            self.held.retain(|held| *held != vk);
            if down {
                self.held.push(vk);
            }
            return Action::Pass;
        }
        if vk == vk::CAPITAL {
            if down {
                self.caps_lock = !self.caps_lock;
            }
            return Action::Pass;
        }
        if !down {
            return Action::Pass;
        }
        let bits = self.bits(layout);
        let altgr = layout.altgr && self.held.contains(&vk::RMENU);
        let shortcut = self.held.iter().any(|v| matches!(*v, vk::LWIN | vk::RWIN)) || (bits & (KBDCTRL | KBDALT) != 0 && !altgr);
        if shortcut {
            return match layout.produce(vk, 0, false) {
                Some(Produce::Char(c) | Produce::Dead(c)) => Action::Shortcut(c),
                _ => Action::Pass,
            };
        }
        let produced = layout.produce(vk, bits, self.caps_lock);
        match (produced, self.dead.take()) {
            (Some(Produce::Dead(accent)), None) => {
                self.dead = Some(accent);
                Action::Dead
            }
            // Two dead keys: Windows looks for a combination, else types both accents
            (Some(Produce::Dead(second)), Some(accent)) => Action::Text(compose(layout, accent, second)),
            (Some(Produce::Char(c)), Some(accent)) => Action::Text(compose(layout, accent, c)),
            (Some(Produce::Char(c)), None) => Action::Text(c.to_string()),
            (Some(Produce::Ligature(i)), accent) => {
                let mut text: String = accent.map(String::from).unwrap_or_default();
                text.push_str(layout.ligatures.get(i).map_or("", String::as_str));
                Action::Text(text)
            }
            // A key without a character ends a waiting dead key (it's already taken) and passes
            (None, _) => Action::Pass,
        }
    }

    fn bits(&self, layout: &NativeLayout) -> u8 {
        self.held.iter().fold(0, |bits, held| {
            let generic = match *held {
                vk::LSHIFT | vk::RSHIFT => vk::SHIFT,
                vk::LCONTROL | vk::RCONTROL => vk::CONTROL,
                vk::LMENU | vk::RMENU => vk::MENU,
                other => other,
            };
            let mut add = layout.modifier_bits.iter().filter(|(v, _)| *v == generic || *v == *held).fold(0, |b, (_, m)| b | m);
            // AltGr is Ctrl+Alt on layouts that have it
            if layout.altgr && *held == vk::RMENU {
                add |= KBDCTRL | KBDALT;
            }
            bits | add
        })
    }
}

fn is_modifier(vk: u8) -> bool {
    matches!(vk, vk::SHIFT | vk::CONTROL | vk::MENU | vk::LSHIFT | vk::RSHIFT | vk::LCONTROL | vk::RCONTROL | vk::LMENU | vk::RMENU | vk::LWIN | vk::RWIN)
}

/// The accent combined with the next character, or both side by side like Windows does when there's no combination
fn compose(layout: &NativeLayout, accent: char, next: char) -> String {
    match layout.dead.get(&(accent, next)) {
        Some(composed) => composed.to_string(),
        None => [accent, next].iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny US-International: ' is dead, a/e/space, AltGr+q = ä
    fn us_intl() -> NativeLayout {
        let sc = |code| Scancode::new(code, false);
        let key = |cols: &[Option<Produce>], caps: bool| NativeKey { columns: cols.to_vec(), caps_lock: caps, caps_lock_altgr: false };
        let mut layout = NativeLayout {
            modifier_bits: vec![(vk::SHIFT, KBDSHIFT), (vk::CONTROL, KBDCTRL), (vk::MENU, KBDALT)],
            // bits 0..=7: plain, shift, ctrl, shift+ctrl, alt (none), shift+alt (none), altgr, shift+altgr
            column_of: vec![Some(0), Some(1), Some(2), None, None, None, Some(3), Some(4)],
            altgr: true,
            ..NativeLayout::default()
        };
        for (code, v) in [(0x2A, vk::LSHIFT), (0x1D, vk::LCONTROL), (0x3A, vk::CAPITAL), (0x48, 0x26)] {
            layout.vk.insert(sc(code), v);
        }
        layout.vk.insert(Scancode::new(0x38, true), vk::RMENU);
        layout.vk.insert(sc(0x1E), b'A');
        layout.vk.insert(sc(0x12), b'E');
        layout.vk.insert(sc(0x10), b'Q');
        layout.vk.insert(sc(0x28), 0xDE);
        layout.vk.insert(sc(0x39), b' ');
        layout.keys.insert(b'A', key(&[Some(Produce::Char('a')), Some(Produce::Char('A')), None, Some(Produce::Char('á')), Some(Produce::Char('Á'))], true));
        layout.keys.insert(b'E', key(&[Some(Produce::Char('e')), Some(Produce::Char('E')), None, Some(Produce::Char('é')), Some(Produce::Char('É'))], true));
        layout.keys.insert(b'Q', key(&[Some(Produce::Char('q')), Some(Produce::Char('Q')), None, Some(Produce::Char('ä')), Some(Produce::Char('Ä'))], true));
        layout.keys.insert(0xDE, key(&[Some(Produce::Dead('\'')), Some(Produce::Dead('"')), None, None, None], false));
        layout.keys.insert(b' ', key(&[Some(Produce::Char(' ')), Some(Produce::Char(' ')), None, None, None], false));
        layout.dead.insert(('\'', 'e'), 'é');
        layout.dead.insert(('\'', ' '), '\'');
        layout.dead.insert(('"', 'a'), 'ä');
        layout
    }

    fn press(t: &mut Translator, layout: &NativeLayout, code: u16, extended: bool) -> Action {
        let scan = Scancode::new(code, extended);
        let action = t.key(layout, scan, true);
        t.key(layout, scan, false);
        action
    }

    fn text(s: &str) -> Action {
        Action::Text(s.to_string())
    }

    #[test]
    fn letters_shift_and_caps_lock() {
        let layout = us_intl();
        let mut t = Translator::default();
        assert_eq!(press(&mut t, &layout, 0x1E, false), text("a"));
        t.key(&layout, Scancode::new(0x2A, false), true);
        assert_eq!(press(&mut t, &layout, 0x1E, false), text("A"));
        t.key(&layout, Scancode::new(0x2A, false), false);
        press(&mut t, &layout, 0x3A, false);
        assert_eq!(press(&mut t, &layout, 0x12, false), text("E"));
        // Caps Lock doesn't shift keys without CAPLOK
        assert_eq!(press(&mut t, &layout, 0x28, false), Action::Dead);
    }

    #[test]
    fn dead_keys_compose_like_windows() {
        let layout = us_intl();
        let mut t = Translator::default();
        assert_eq!(press(&mut t, &layout, 0x28, false), Action::Dead);
        assert_eq!(press(&mut t, &layout, 0x12, false), text("é"));
        // Accent + space: the accent itself
        press(&mut t, &layout, 0x28, false);
        assert_eq!(press(&mut t, &layout, 0x39, false), text("'"));
        // No combination: both
        press(&mut t, &layout, 0x28, false);
        assert_eq!(press(&mut t, &layout, 0x10, false), text("'q"));
        // Shifted dead key
        t.key(&layout, Scancode::new(0x2A, false), true);
        assert_eq!(press(&mut t, &layout, 0x28, false), Action::Dead);
        t.key(&layout, Scancode::new(0x2A, false), false);
        assert_eq!(press(&mut t, &layout, 0x1E, false), text("ä"));
    }

    #[test]
    fn altgr_types_and_ctrl_is_a_shortcut() {
        let layout = us_intl();
        let mut t = Translator::default();
        let altgr = Scancode::new(0x38, true);
        t.key(&layout, altgr, true);
        assert_eq!(press(&mut t, &layout, 0x10, false), text("ä"));
        t.key(&layout, altgr, false);
        let ctrl = Scancode::new(0x1D, false);
        t.key(&layout, ctrl, true);
        assert_eq!(press(&mut t, &layout, 0x10, false), Action::Shortcut('q'));
        t.key(&layout, ctrl, false);
        // Arrow keys and unknown keys pass
        assert_eq!(press(&mut t, &layout, 0x48, false), Action::Pass);
        assert_eq!(press(&mut t, &layout, 0x01, false), Action::Pass);
    }
}
