//! The notification area icon, ported from source/trayicon.d and the icon handling in source/app.d.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIIF_LARGE_ICON, NIIF_USER, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICONDATAW, NOTIFYICONDATAW_0, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, FindWindowW, GetSystemMetrics, LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenuEx, HICON,
    HMENU, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXSMICON, SM_MENUDROPALIGNMENT, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_WORKAREA, WM_NULL, WM_USER,
};

/// Sent by the shell to the owner window. With version 4 the event is in the low word of `LPARAM` and the icon's
/// anchor point in `WPARAM`.
pub const WM_TRAYICON: u32 = WM_USER + 10;
/// The icon was selected with the keyboard (Win+B, arrow keys, Enter or Space)
pub const NIN_KEYSELECT: u32 = WM_USER + 1;
/// The icon was clicked with the left mouse button
pub const NIN_SELECT: u32 = WM_USER;
/// The user clicked a notification of the icon
pub const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;

// ─── Icons ─────────────────────────────────────────────────────────────────────

/// Tray icon states (design option A), in the order of [`ICON_RESOURCES`]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    Active,
    Paused,
    Bypassed,
    Mod4Lock,
}

/// Resource names from res/reneo.rc
const ICON_RESOURCES: [PCWSTR; 4] = [w!("trayactive"), w!("traypaused"), w!("traybypassed"), w!("traylock")];

pub struct TrayIcons([HICON; 4]);

impl TrayIcons {
    /// Loads the icons at the small icon size of the taskbar's DPI. Loading them at the default (large) size makes
    /// Windows scale them down and ignores the small sizes that are drawn separately in the icon file.
    pub fn load() -> Option<TrayIcons> {
        let size = icon_size();
        let mut icons = [HICON::default(); 4];
        // SAFETY: resources of our own module; partially loaded icons are destroyed on failure
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            for (icon, name) in icons.iter_mut().zip(ICON_RESOURCES) {
                match LoadImageW(Some(instance.into()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) {
                    Ok(handle) => *icon = HICON(handle.0),
                    Err(_) => {
                        debug_log!("Could not load the tray icons");
                        drop(TrayIcons(icons));
                        return None;
                    }
                }
            }
        }
        Some(TrayIcons(icons))
    }

    pub fn get(&self, state: TrayState) -> HICON {
        self.0[state as usize]
    }
}

impl Drop for TrayIcons {
    fn drop(&mut self) {
        for icon in self.0.iter().filter(|icon| !icon.is_invalid()) {
            // SAFETY: icons loaded by us
            let _ = unsafe { DestroyIcon(*icon) };
        }
    }
}

fn icon_size() -> i32 {
    // SAFETY: plain FFI calls
    unsafe {
        if let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let dpi = GetDpiForWindow(taskbar);
            if dpi != 0 {
                return GetSystemMetricsForDpi(SM_CXSMICON, dpi);
            }
        }
        GetSystemMetrics(SM_CXSMICON)
    }
}

// ─── Icon ──────────────────────────────────────────────────────────────────────

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
    visible: bool,
    last_menu_closed: u32,
}

impl TrayIcon {
    pub fn new(owner: HWND, id: u32, icon: HICON) -> TrayIcon {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: icon,
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..Default::default()
        };
        TrayIcon { data, visible: false, last_menu_closed: 0 }
    }

    /// Adds the icon, also after Explorer restarted
    pub fn show(&mut self) {
        self.hide();
        // SAFETY: the data is fully initialized
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.data);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &self.data);
        }
        self.visible = true;
    }

    pub fn hide(&mut self) {
        if self.visible {
            // SAFETY: the data is fully initialized
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
            self.visible = false;
        }
    }

    /// Sets the tooltip, cut to the 127 characters the shell supports
    pub fn set_tip(&mut self, tip: &str) {
        let units: Vec<u16> = tip.encode_utf16().take(self.data.szTip.len() - 1).collect();
        self.data.szTip = [0; 128];
        self.data.szTip[..units.len()].copy_from_slice(&units);
        self.modify();
    }

    /// Shows a Windows notification from the icon (a click on it arrives as [`NIN_BALLOONUSERCLICK`])
    pub fn notify(&mut self, title: &str, message: &str) {
        let copy = |target: &mut [u16], text: &str| {
            let units: Vec<u16> = text.encode_utf16().take(target.len() - 1).collect();
            target.fill(0);
            target[..units.len()].copy_from_slice(&units);
        };
        copy(&mut self.data.szInfoTitle, title);
        copy(&mut self.data.szInfo, message);
        self.data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        self.data.uFlags |= NIF_INFO;
        self.modify();
        // Only this once; later changes (icon, tooltip) mustn't repeat the notification
        self.data.uFlags &= !NIF_INFO;
    }

    pub fn set_icon(&mut self, icon: HICON) {
        self.data.hIcon = icon;
        self.modify();
    }

    fn modify(&self) {
        if self.visible {
            // SAFETY: the data is fully initialized
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
        }
    }

    /// Shows the menu at the anchor point and returns the selected command, 0 if the menu was dismissed. Commands are
    /// returned instead of sent as WM_COMMAND, so other programs can't remote control ReNeo by posting WM_COMMAND.
    pub fn show_menu(&mut self, owner: HWND, menu: HMENU, anchor: POINT) -> u32 {
        // SAFETY: plain FFI calls with our own window and menu
        unsafe {
            // Required so that the menu closes when clicking elsewhere
            let _ = SetForegroundWindow(owner);
            let mut flags = TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY | TPM_WORKAREA;
            flags |= if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
            let command = TrackPopupMenuEx(menu, flags.0, anchor.x, anchor.y, owner, None).0 as u32;
            // Also required for notification icon menus, otherwise the menu doesn't reliably open the next time
            // (see the remarks of TrackPopupMenu)
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            self.last_menu_closed = GetTickCount();
            command
        }
    }

    /// Pressing Space on a selected tray icon sends NIN_KEYSELECT twice. The second one arrives right after the menu
    /// of the first one was closed and is ignored.
    pub fn menu_just_closed(&self) -> bool {
        // SAFETY: plain FFI call
        unsafe { GetTickCount() }.wrapping_sub(self.last_menu_closed) < 300
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// build.rs links res/reneo.res
    #[test]
    fn icons_are_linked() {
        assert!(TrayIcons::load().is_some());
    }
}
