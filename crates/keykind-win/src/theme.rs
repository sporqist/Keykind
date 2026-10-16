//! Windows appearance settings the tray flyout follows: transparency effects and the accent colour.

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

/// The shades of the user's Windows accent colour, from the AccentPalette Windows keeps for its own flyouts: eight
/// colours of four bytes (red, green, blue, unused), from the lightest to the darkest shade and a spare. `None` when
/// it can't be read.
pub fn accent_palette() -> Option<crate::flyout::AccentShades> {
    use keykind_core::osk::Rgba;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
    let mut bytes = [0u8; 32];
    let mut size = bytes.len() as u32;
    // SAFETY: the buffer has the given size
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result.is_err() || size < 28 {
        return None;
    }
    let shade = |i: usize| Rgba::rgb(bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2]);
    Some(crate::flyout::AccentShades { light3: shade(0), light2: shade(1), light1: shade(2), accent: shade(3), dark1: shade(4), dark2: shade(5), dark3: shade(6) })
}
