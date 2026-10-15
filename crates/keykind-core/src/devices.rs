//! Which keyboard a keystroke came from (docs: reneo-docs keyboards/SPEC.md).
//!
//! The low-level hook doesn't name the device; raw input does, but arrives as a separate message. [`Pairing`] matches
//! the two by scancode and direction, in whichever order they come. Platform independent, so it can be tested with
//! made-up sequences; the Windows side feeds it.

use std::collections::VecDeque;

use crate::keys::Scancode;

/// USB vendor and product ID from a device path, e.g. `\\?\HID#VID_8D1D&PID_343A&MI_00#…` or, for Bluetooth,
/// `\\?\HID#{00001124-…}_VID&0002046d_PID&b342#…` (the first four hex digits after `VID&` are the source).
pub fn usb_ids(path: &str) -> Option<(u16, u16)> {
    let upper = path.to_ascii_uppercase();
    let hex = |s: &str| u16::from_str_radix(s.get(..4)?, 16).ok();
    if let (Some(v), Some(p)) = (upper.find("VID_"), upper.find("PID_")) {
        return Some((hex(&upper[v + 4..])?, hex(&upper[p + 4..])?));
    }
    if let (Some(v), Some(p)) = (upper.find("_VID&"), upper.find("_PID&")) {
        // Bluetooth: "_VID&0002046D": two digits of ID source, then the vendor
        return Some((hex(upper.get(v + 9..)?)?, hex(&upper[p + 5..])?));
    }
    None
}

/// One keystroke as raw input reports it, with the device it came from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawKey {
    pub device: isize,
    pub scan: Scancode,
    pub down: bool,
    /// Milliseconds, same clock as the hook's events
    pub time: u32,
}

/// One keystroke as the low-level hook sees it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HookKey {
    pub scan: Scancode,
    pub down: bool,
    pub time: u32,
}

/// The result for a hook event
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paired {
    /// Raw input was already there
    Device(isize),
    /// Not yet: raw input may still follow (see [`Pairing::raw`])
    Pending,
}

/// Raw and hook events older than this are given up on
pub const PAIRING_WINDOW_MS: u32 = 500;
/// At most this many waiting events of each kind; typing never gets close
const QUEUE: usize = 64;

#[derive(Default)]
pub struct Pairing {
    raw: VecDeque<RawKey>,
    hook: VecDeque<HookKey>,
    /// Waiting events that were given up on: (raw, hook)
    pub dropped: (u64, u64),
}

impl Pairing {
    /// A hook event: pairs it with the oldest waiting raw event of the same key and direction
    pub fn hook(&mut self, key: HookKey) -> Paired {
        self.expire(key.time);
        match self.raw.iter().position(|raw| raw.scan == key.scan && raw.down == key.down) {
            Some(i) => {
                // Raw events before the match had no hook event (another program ate them): give them up
                self.dropped.0 += i as u64;
                let device = self.raw[i].device;
                self.raw.drain(..=i);
                Paired::Device(device)
            }
            None => {
                if self.hook.len() == QUEUE {
                    self.hook.pop_front();
                    self.dropped.1 += 1;
                }
                self.hook.push_back(key);
                Paired::Pending
            }
        }
    }

    /// A raw event: if a hook event is waiting for it, returns that one with the device (late pairing), otherwise
    /// keeps it for the hook event to come
    pub fn raw(&mut self, key: RawKey) -> Option<(HookKey, isize)> {
        self.expire(key.time);
        if let Some(i) = self.hook.iter().position(|hook| hook.scan == key.scan && hook.down == key.down) {
            self.dropped.1 += i as u64;
            let hook = self.hook[i];
            self.hook.drain(..=i);
            return Some((hook, key.device));
        }
        if self.raw.len() == QUEUE {
            self.raw.pop_front();
            self.dropped.0 += 1;
        }
        self.raw.push_back(key);
        None
    }

    fn expire(&mut self, now: u32) {
        let old = |time: u32| now.wrapping_sub(time) > PAIRING_WINDOW_MS && now.wrapping_sub(time) < u32::MAX / 2;
        while self.raw.front().is_some_and(|k| old(k.time)) {
            self.raw.pop_front();
            self.dropped.0 += 1;
        }
        while self.hook.front().is_some_and(|k| old(k.time)) {
            self.hook.pop_front();
            self.dropped.1 += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Scancode = Scancode::new(0x1E, false);
    const B: Scancode = Scancode::new(0x30, false);

    fn raw(device: isize, scan: Scancode, down: bool, time: u32) -> RawKey {
        RawKey { device, scan, down, time }
    }

    fn hook(scan: Scancode, down: bool, time: u32) -> HookKey {
        HookKey { scan, down, time }
    }

    #[test]
    fn reads_usb_and_bluetooth_ids() {
        assert_eq!(usb_ids(r"\\?\HID#VID_8D1D&PID_343A&MI_00#8&1a2b#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}"), Some((0x8D1D, 0x343A)));
        assert_eq!(usb_ids(r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002046d_PID&b342&Col01#9&2"), Some((0x046D, 0xB342)));
        assert_eq!(usb_ids(r"\\?\ACPI#MSFT0001#4&285c03e6&0#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}"), None);
    }

    #[test]
    fn raw_first_pairs_right_away() {
        let mut pairing = Pairing::default();
        assert_eq!(pairing.raw(raw(7, A, true, 10)), None);
        assert_eq!(pairing.hook(hook(A, true, 10)), Paired::Device(7));
        assert_eq!(pairing.dropped, (0, 0));
    }

    #[test]
    fn hook_first_pairs_when_raw_arrives() {
        let mut pairing = Pairing::default();
        assert_eq!(pairing.hook(hook(A, true, 10)), Paired::Pending);
        assert_eq!(pairing.raw(raw(3, A, true, 11)), Some((hook(A, true, 10), 3)));
    }

    #[test]
    fn two_keyboards_typing_at_once() {
        let mut pairing = Pairing::default();
        pairing.raw(raw(1, A, true, 10));
        pairing.raw(raw(2, B, true, 10));
        assert_eq!(pairing.hook(hook(A, true, 10)), Paired::Device(1));
        assert_eq!(pairing.hook(hook(B, true, 11)), Paired::Device(2));
        // Same key on both: first come, first paired
        pairing.raw(raw(2, A, false, 20));
        pairing.raw(raw(1, A, false, 21));
        assert_eq!(pairing.hook(hook(A, false, 21)), Paired::Device(2));
        assert_eq!(pairing.hook(hook(A, false, 22)), Paired::Device(1));
    }

    #[test]
    fn unanswered_events_expire() {
        let mut pairing = Pairing::default();
        pairing.raw(raw(1, A, true, 10));
        pairing.hook(hook(B, true, 20));
        assert_eq!(pairing.hook(hook(A, true, 10 + PAIRING_WINDOW_MS + 50)), Paired::Pending);
        assert_eq!(pairing.dropped, (1, 1));
    }
}
