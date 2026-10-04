//! Dark tray menus.
//!
//! Win32 popup menus follow Windows' dark mode only through undocumented uxtheme.dll functions, exported by ordinal
//! only, which Windows' own programs (Explorer, Notepad) use: `SetPreferredAppMode` (135), `AllowDarkModeForWindow`
//! (133) and `FlushMenuThemes` (136). They exist since Windows 10 1903 (build 18362) and are only called from there
//! on; `"darkMenus": false` in config.json switches them off. The DLL is loaded explicitly from System32.

use windows::core::{s, w, BOOL, PCSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// `SetPreferredAppMode` values
const APP_MODE_DEFAULT: i32 = 0;
const APP_MODE_ALLOW_DARK: i32 = 1;

/// First build with the functions (Windows 10 1903)
const FIRST_BUILD: u32 = 18362;

type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
type AllowDarkModeForWindow = unsafe extern "system" fn(HWND, BOOL) -> BOOL;
type FlushMenuThemes = unsafe extern "system" fn();
type RtlGetNtVersionNumbers = unsafe extern "system" fn(*mut u32, *mut u32, *mut u32);

fn windows_build() -> u32 {
    // SAFETY: ntdll is always loaded; the function type matches its signature
    unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else { return 0 };
        let Some(function) = GetProcAddress(ntdll, s!("RtlGetNtVersionNumbers")) else { return 0 };
        let function: RtlGetNtVersionNumbers = std::mem::transmute(function);
        let (mut major, mut minor, mut build) = (0, 0, 0);
        function(&mut major, &mut minor, &mut build);
        build & 0x0FFF_FFFF
    }
}

/// Makes the window's popup menus follow Windows' dark mode (`dark`), or always light
pub fn apply_menu_theme(hwnd: HWND, dark: bool) {
    if windows_build() < FIRST_BUILD {
        return;
    }
    // SAFETY: the ordinals have these signatures on every build since 18362
    unsafe {
        let Ok(uxtheme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let ordinal = |n: usize| GetProcAddress(uxtheme, PCSTR(n as *const u8));
        let (Some(set_mode), Some(allow), Some(flush)) = (ordinal(135), ordinal(133), ordinal(136)) else {
            debug_log!("Dark menus: uxtheme functions not found");
            return;
        };
        let set_mode: SetPreferredAppMode = std::mem::transmute(set_mode);
        let allow: AllowDarkModeForWindow = std::mem::transmute(allow);
        let flush: FlushMenuThemes = std::mem::transmute(flush);
        set_mode(if dark { APP_MODE_ALLOW_DARK } else { APP_MODE_DEFAULT });
        let _ = allow(hwnd, dark.into());
        flush();
    }
}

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
