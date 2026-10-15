//! Windows appearance settings the tray flyout follows.

use windows::core::w;

/// Are transparency effects on? (Windows setting "Transparency effects".) When they're off, Windows draws Acrylic as
/// a plain grey that is brighter than the taskbar, so the flyout paints its own background instead.
pub fn transparency_enabled() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut value = 1u32;
    let mut size = 4u32;
    // SAFETY: the buffer is a DWORD of the given size
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    result.is_err() || value != 0
}
