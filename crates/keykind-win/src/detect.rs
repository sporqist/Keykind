//! Layout detection: which native layout the focused window uses, and which Keykind layout goes with it.
//!
//! Ported from `getForegroundInputLocale`, `lookupInputLocaleDllName` and `checkKeyboardLayout` (source/app.d).

use keykind_core::layout::Layout;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutNameW, ACTIVATE_KEYBOARD_LAYOUT_FLAGS, HKL,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO};

// ─── Windows queries ───────────────────────────────────────────────────────────

/// Input locale of the focused window. `None` if Windows doesn't tell, e.g. for console windows (#11).
pub fn foreground_input_locale() -> Option<HKL> {
    // SAFETY: plain FFI calls, GUITHREADINFO is initialized with its size
    unsafe {
        let mut thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        // The input locale belongs to the thread of the focused control. For UWP apps the foreground window belongs
        // to ApplicationFrameHost, so ask for the focused window of the foreground thread.
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            thread = GetWindowThreadProcessId(info.hwndFocus, None);
        }
        let hkl = GetKeyboardLayout(thread);
        (!hkl.is_invalid()).then_some(hkl)
    }
}

/// File name of the layout driver behind an input locale, e.g. "kbdneo2.dll".
///
/// The layout name needed for the registry lookup is only available for the calling thread's active layout
/// (<https://stackoverflow.com/a/19321020/1610421>), so this activates the input locale for the calling thread.
/// Only call it on the hook thread, which has no windows that take text input.
pub fn layout_dll_name(hkl: HKL) -> Option<String> {
    let mut name = [0u16; 9];
    // SAFETY: plain FFI calls with valid buffers
    unsafe {
        ActivateKeyboardLayout(hkl, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)).ok()?;
        GetKeyboardLayoutNameW(&mut name).ok()?;
    }
    let name_len = name.iter().position(|&c| c == 0).unwrap_or(name.len());

    let mut key: Vec<u16> = "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\".encode_utf16().collect();
    key.extend_from_slice(&name[..name_len]);
    key.push(0);

    let mut file = [0u16; 256];
    let mut size = size_of_val(&file) as u32;
    // SAFETY: the key is null terminated, the buffer size is given in bytes
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            w!("Layout File"),
            RRF_RT_REG_SZ,
            None,
            Some(file.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result.is_err() {
        return None;
    }
    let file_len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..file_len]))
}

// ─── Choosing the Keykind layout ─────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Current {
    /// Index of the engine's active layout
    pub layout: Option<usize>,
    pub standalone: bool,
    /// The hook currently remaps keys (enabled and not bypassed)
    pub remapping: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Layout to activate, `None` bypasses the hook (the engine keeps its previous layout, like the D version)
    pub layout: Option<usize>,
    pub standalone: bool,
}

/// Decides which layout to use for the native layout of the focused window.
///
/// `native` is `None` if the input locale is unknown (console windows), else the driver's file name if known.
/// A native Neo driver means extension mode, any other native layout standalone mode (if configured).
pub fn choose_layout(
    layouts: &[Layout],
    native: Option<Option<&str>>,
    standalone_mode: bool,
    standalone_layout: Option<usize>,
    current: Current,
) -> Choice {
    let Some(dll_name) = native else {
        // Keep whatever is active, so typing in a console window keeps working
        return match current.layout {
            Some(layout) if current.remapping => Choice { layout: Some(layout), standalone: current.standalone },
            _ => Choice { layout: None, standalone: false },
        };
    };

    // Like the D version, the last layout with a matching driver wins. Unlike the D version, the file name is compared
    // ignoring case: the registry has e.g. "KBDGR.DLL".
    let matches = |layout: &Layout, dll: &str| layout.dll_name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(dll));
    let extension = dll_name.and_then(|dll| layouts.iter().rposition(|layout| matches(layout, dll)));
    match extension {
        Some(layout) => Choice { layout: Some(layout), standalone: false },
        None if standalone_mode => Choice { layout: standalone_layout, standalone: true },
        None => Choice { layout: None, standalone: false },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn layout(name: &str, dll_name: Option<&str>) -> Layout {
        Layout {
            name: name.to_string(),
            dll_name: dll_name.map(str::to_string),
            shortcuts: Default::default(),
            modifiers: HashMap::new(),
            layers: Vec::new(),
            map: HashMap::new(),
            layers_from: None,
            own: false,
        }
    }

    #[test]
    fn chooses_layouts() {
        let layouts = [layout("Neo", Some("kbdneo2.dll")), layout("Bone", Some("kbdbone.dll")), layout("QWERTZ", None)];
        let idle = Current { layout: None, standalone: false, remapping: false };
        let choose = |native, standalone_mode, current| choose_layout(&layouts, native, standalone_mode, Some(2), current);

        // A native Neo driver means extension mode, with or without standalone mode
        assert_eq!(choose(Some(Some("kbdbone.dll")), true, idle), Choice { layout: Some(1), standalone: false });
        assert_eq!(choose(Some(Some("kbdneo2.dll")), false, idle), Choice { layout: Some(0), standalone: false });
        assert_eq!(choose(Some(Some("KBDNEO2.DLL")), false, idle), Choice { layout: Some(0), standalone: false });
        // Other native layouts: standalone mode or bypass
        assert_eq!(choose(Some(Some("kbdgr.dll")), true, idle), Choice { layout: Some(2), standalone: true });
        assert_eq!(choose(Some(None), true, idle), Choice { layout: Some(2), standalone: true });
        assert_eq!(choose(Some(Some("kbdgr.dll")), false, idle), Choice { layout: None, standalone: false });

        // Unknown input locale (console): keep the active layout only while remapping
        let active = Current { layout: Some(0), standalone: true, remapping: true };
        assert_eq!(choose(None, true, active), Choice { layout: Some(0), standalone: true });
        assert_eq!(choose(None, true, Current { remapping: false, ..active }), Choice { layout: None, standalone: false });
    }

    #[test]
    fn last_matching_driver_wins() {
        let layouts = [layout("Neo", Some("kbdneo2.dll")), layout("Neo custom", Some("kbdneo2.dll"))];
        let idle = Current { layout: None, standalone: false, remapping: false };
        assert_eq!(choose_layout(&layouts, Some(Some("kbdneo2.dll")), false, None, idle).layout, Some(1));
    }
}
