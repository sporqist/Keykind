//! What the installer recorded about this copy of Keykind, read from the registry (reneo-docs accounts/SPEC.md).
//! Also compiled into keykind-settings, so both programs decide the same way.

use std::path::Path;

use keykind_core::config::Install;
use windows::core::{w, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// An install for this account only (HKCU) comes before one for the whole PC (HKLM). Neither counts if it belongs to
/// another folder than `exe_dir`: this copy is portable then.
pub fn read(exe_dir: &Path) -> Install {
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|root| {
            let install = Install::from_values(exe_dir, |name| string(root, name))?;
            Some(Install { account: account_sid(), only_account: root == HKEY_CURRENT_USER, ..install })
        })
        .unwrap_or_default()
}

fn string(root: HKEY, name: &str) -> Option<String> {
    let (key, name) = (w!("Software\\Keykind"), HSTRING::from(name));
    let mut size = 0u32;
    // SAFETY: the first call only asks for the size in bytes, the second gets a buffer of that size
    unsafe {
        RegGetValueW(root, key, &name, RRF_RT_REG_SZ, None, None, Some(&mut size)).ok().ok()?;
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        RegGetValueW(root, key, &name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..length]))
    }
}

/// The SID of the account this process runs as, like "S-1-5-21-…-1001"
fn account_sid() -> Option<String> {
    // SAFETY: the token is closed and the string freed after use; the buffer is aligned for TOKEN_USER and as large
    // as Windows asked for, and the SID in it is only used while it lives
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut size = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), size, &mut size);
        let _ = CloseHandle(token);
        read.ok()?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_account_and_takes_other_folders_for_portable() {
        assert!(account_sid().unwrap().starts_with("S-1-"));
        assert_eq!(read(Path::new(r"C:\no such folder\Keykind")), Install::default());
    }
}
