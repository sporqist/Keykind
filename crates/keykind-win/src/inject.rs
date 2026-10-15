//! Input injection: turns the engine's [`Output`] into `SendInput` calls.
//!
//! Every batch becomes one `SendInput` call, so no other input can get in between (e.g. the modifiers and the key of
//! a combination). All events carry [`MARKER`] in `dwExtraInfo`. The hook passes all injected events anyway, the
//! marker only lets logs tell Keykind's own events apart from those of other programs.

use keykind_core::engine::{Input, Output};
use keykind_core::keys::{vk, Scancode};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

/// "ReNe" in ASCII
pub const MARKER: usize = 0x5265_4E65;

/// Sends inputs through a reused buffer, so the hook path doesn't allocate
pub struct Injector {
    buffer: Vec<INPUT>,
}

impl Injector {
    pub fn new() -> Injector {
        Injector { buffer: Vec::with_capacity(128) }
    }

    /// Sends every batch of the output with its own `SendInput` call
    pub fn send(&mut self, out: &Output) {
        for batch in out.batches() {
            self.send_batch(batch);
        }
    }

    /// Sends inputs that aren't produced by the engine (e.g. Numlock on activation) as one batch
    pub fn send_batch(&mut self, inputs: &[Input]) {
        self.buffer.clear();
        for &input in inputs {
            let converted = match input {
                Input::Key { vk, scan, down } => key_input(vk, scan, down),
                Input::Unicode { unit, down } => unicode_input(unit, down),
                Input::MouseLeft { down } => match mouse_input(down) {
                    Some(input) => input,
                    None => continue,
                },
            };
            self.buffer.push(converted);
        }
        if !self.buffer.is_empty() {
            // SAFETY: plain FFI call with a valid slice of initialized INPUT structs
            unsafe { SendInput(&self.buffer, size_of::<INPUT>() as i32) };
        }
    }
}

// ─── Conversion ────────────────────────────────────────────────────────────────

pub fn key_input(vk_code: u16, scan: Scancode, down: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    if scan.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(vk_code), wScan: scan.code, dwFlags: flags, time: 0, dwExtraInfo: MARKER })
}

/// One UTF-16 code unit as Unicode packet (arrives in the hook as `VK_PACKET`)
pub fn unicode_input(unit: u16, down: bool) -> INPUT {
    let flags = if down { KEYEVENTF_UNICODE } else { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP };
    keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: MARKER })
}

fn keyboard(ki: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// A click of the primary mouse button, `None` if the button is already in that state
fn mouse_input(down: bool) -> Option<INPUT> {
    // GetKeyState reports the logical primary button, contrary to its documentation
    // SAFETY: plain FFI calls without pointers
    let pressed = unsafe { GetKeyState(i32::from(vk::LBUTTON)) } < 0;
    if pressed == down {
        return None;
    }
    // Injected clicks aren't swapped by the system, so a swapped primary button needs the right button flags
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let flags = match (down, swapped) {
        (true, false) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (false, true) => MOUSEEVENTF_RIGHTUP,
    };
    let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: MARKER };
    Some(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ki(input: &INPUT) -> KEYBDINPUT {
        assert_eq!(input.r#type, INPUT_KEYBOARD);
        // SAFETY: the type says it's a keyboard input
        unsafe { input.Anonymous.ki }
    }

    #[test]
    fn builds_key_inputs() {
        let down = ki(&key_input(vk::KEY_A, Scancode::new(0x1E, false), true));
        assert_eq!((down.wVk, down.wScan, down.dwFlags, down.dwExtraInfo), (VIRTUAL_KEY(0x41), 0x1E, KEYBD_EVENT_FLAGS(0), MARKER));

        let up = ki(&key_input(vk::RMENU, Scancode::new(0x38, true), false));
        assert_eq!(up.wScan, 0x38);
        assert_eq!(up.dwFlags, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY);
    }

    #[test]
    fn builds_unicode_inputs() {
        let down = ki(&unicode_input(0xD835, true));
        assert_eq!((down.wVk, down.wScan, down.dwFlags, down.dwExtraInfo), (VIRTUAL_KEY(0), 0xD835, KEYEVENTF_UNICODE, MARKER));
        assert_eq!(ki(&unicode_input(0x41, false)).dwFlags, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
}
