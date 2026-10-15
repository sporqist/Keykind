//! Warning about an unprotected installation, ported from source/elevation.d.
//!
//! When Keykind runs with administrator rights (e.g. via Task Scheduler "Run with highest privileges"), its program
//! files must not be modifiable without administrator rights. Otherwise any program running as the same user could
//! replace keykind.exe, plant a DLL next to it or change layouts.json, and would run with (or type into) administrator
//! windows at the next logon.

use std::path::{Path, PathBuf};

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    AccessCheck, GetTokenInformation, MapGenericMask, TokenElevation, TokenLinkedToken, DACL_SECURITY_INFORMATION,
    GENERIC_MAPPING, GROUP_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PRIVILEGE_SET, PSECURITY_DESCRIPTOR, TOKEN_ELEVATION, TOKEN_LINKED_TOKEN, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_ACCESS_RIGHTS, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_ALL_ACCESS, FILE_APPEND_DATA,
    FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_WRITE_DATA, WRITE_DAC,
    WRITE_OWNER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Program files that must be protected, relative to the executable's folder
/// (keykind-settings.exe too: the elevated tray starts it, so it runs elevated as well)
const PROGRAM_FILES: [&str; 6] = ["keykind.exe", "keykind-settings.exe", "layouts.json", "config.default.json", "keysymdef.h", "compose"];

/// Rights that allow replacing a file or planting new files in a directory
const FILE_MODIFY_RIGHTS: [FILE_ACCESS_RIGHTS; 5] = [FILE_WRITE_DATA, FILE_APPEND_DATA, DELETE, WRITE_DAC, WRITE_OWNER];
const DIRECTORY_MODIFY_RIGHTS: [FILE_ACCESS_RIGHTS; 6] =
    [FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_DELETE_CHILD, DELETE, WRITE_DAC, WRITE_OWNER];

/// A token handle that is closed when dropped
struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: we own the handle
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn process_token() -> Option<Token> {
    let mut token = HANDLE::default();
    // SAFETY: plain FFI call with a valid out pointer
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    Some(Token(token))
}

pub fn is_process_elevated() -> bool {
    let Some(token) = process_token() else { return false };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0;
    // SAFETY: the buffer is a TOKEN_ELEVATION of the given size
    let ok = unsafe {
        GetTokenInformation(token.0, TokenElevation, Some((&raw mut elevation).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut size)
    };
    ok.is_ok() && elevation.TokenIsElevated != 0
}

/// The non-elevated token of the same user, which every normal program of this user runs with. `None` if there is
/// none (e.g. UAC disabled or the built-in administrator account).
fn linked_token() -> Option<Token> {
    let token = process_token()?;
    let mut linked = TOKEN_LINKED_TOKEN::default();
    let mut size = 0;
    // SAFETY: the buffer is a TOKEN_LINKED_TOKEN of the given size
    unsafe {
        GetTokenInformation(token.0, TokenLinkedToken, Some((&raw mut linked).cast()), size_of::<TOKEN_LINKED_TOKEN>() as u32, &mut size)
    }
    .ok()?;
    Some(Token(linked.LinkedToken))
}

/// Could a process with the given impersonation token modify the file or directory?
fn can_modify(token: HANDLE, path: &Path) -> bool {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let info = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
    // SAFETY: the descriptor is freed below
    let result = unsafe { GetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, info, None, None, None, None, &mut descriptor) };
    if result.is_err() {
        return false;
    }

    let mapping = GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ.0,
        GenericWrite: FILE_GENERIC_WRITE.0,
        GenericExecute: FILE_GENERIC_EXECUTE.0,
        GenericAll: FILE_ALL_ACCESS.0,
    };
    let rights: &[FILE_ACCESS_RIGHTS] = if path.is_dir() { &DIRECTORY_MODIFY_RIGHTS } else { &FILE_MODIFY_RIGHTS };

    // AccessCheck only succeeds if all requested rights are granted, so check each right on its own
    let modifiable = rights.iter().any(|right| {
        let mut desired = right.0;
        let mut privileges = PRIVILEGE_SET::default();
        let mut privileges_length = size_of::<PRIVILEGE_SET>() as u32;
        let (mut granted, mut status) = (0, Default::default());
        // SAFETY: all pointers are valid for the duration of the calls
        unsafe {
            MapGenericMask(&mut desired, &mapping);
            AccessCheck(descriptor, token, desired, &mapping, Some(&mut privileges), &mut privileges_length, &mut granted, &mut status)
                .is_ok()
                && status.as_bool()
        }
    });

    // SAFETY: the descriptor was allocated by GetNamedSecurityInfoW
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    modifiable
}

/// The first program file or directory that can be modified without administrator rights. `None` if everything is
/// protected, or if Keykind doesn't run elevated (then there is nothing to gain).
pub fn find_unprotected_program_file(exe_dir: &Path) -> Option<PathBuf> {
    if !is_process_elevated() {
        return None;
    }
    let token = linked_token()?;
    let paths = std::iter::once(exe_dir.to_path_buf()).chain(PROGRAM_FILES.iter().map(|name| exe_dir.join(name)).filter(|p| p.exists()));
    paths.into_iter().find(|path| can_modify(token.0, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::{DuplicateToken, SecurityIdentification, TOKEN_DUPLICATE};
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;

    /// Checks the AccessCheck plumbing with the token of the test process itself
    #[test]
    fn detects_modifiable_files() {
        let mut process = HANDLE::default();
        let mut token = HANDLE::default();
        // SAFETY: plain FFI calls with valid out pointers
        unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut process).unwrap();
            DuplicateToken(process, SecurityIdentification, &mut token).unwrap();
        }
        let (_process, token) = (Token(process), Token(token));

        let dir = std::env::temp_dir();
        let own_file = dir.join(format!("keykind_elevation_test_{}.txt", std::process::id()));
        std::fs::write(&own_file, "").unwrap();
        assert!(can_modify(token.0, &own_file));
        assert!(can_modify(token.0, &dir));
        std::fs::remove_file(&own_file).unwrap();

        // A normal user can't modify system files. (Elevated administrators can't either: TrustedInstaller owns them.)
        let mut buffer = [0u16; 260];
        // SAFETY: valid buffer
        let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
        let system_dir = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
        assert!(!can_modify(token.0, &system_dir.join("kernel32.dll")));
    }
}
