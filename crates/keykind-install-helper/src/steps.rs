use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::{registry, task};

/// Uninstall keys (Inno Setup) of ReNeo 2.0, Keykind's old name, and of Keykind's own setup before the MSI
const OLD_SETUPS: [&str; 2] = [
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B1E4C0A-2F7D-4D1C-9B3E-5A8F2C7D9E41}_is1",
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{2CD52E1D-A0E4-4031-BE85-9E460B0E72BD}_is1",
];

/// The drivers Keykind (and ReNeo) installed, by file name (crates/keykind-win/src/driver.rs)
const DRIVER_RECORDS: [&str; 2] = [r"SOFTWARE\Keykind\Drivers", r"SOFTWARE\ReNeo\Drivers"];

/// A folder as the MSI passes it. Its folders end in "\", which would escape the closing quote, so the MSI appends a ".".
pub fn folder(argument: &str) -> PathBuf {
    PathBuf::from(argument.trim_end_matches('.').trim_end_matches('\\'))
}

/// A program without a console window
fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Uninstalls the old setups silently. They stop their program and delete its sign-in task; silent, they keep the
/// settings in %APPDATA%, which Keykind copies over from ReNeo at its first start.
pub fn remove_old_versions() {
    for key in OLD_SETUPS {
        let Some(uninstaller) = registry::string(key, "UninstallString") else { continue };
        let _ = hidden(uninstaller.trim_matches('"')).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).status();
        // The uninstaller goes on in a copy of itself; its last step is deleting the key
        let deadline = Instant::now() + Duration::from_secs(30);
        while registry::string(key, "UninstallString").is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    // Set up by hand (docs/autostart.md), so no uninstaller knows it. Another program's task named ReNeo stays.
    if task::runs_program("ReNeo", "reneo.exe") {
        let _ = task::delete("ReNeo");
    }
}

pub fn stop() {
    let _ = task::end(task::NAME);
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("System32");
    let _ = hidden(system.join("taskkill.exe")).args(["/F", "/IM", "keykind.exe", "/IM", "keykind_debug.exe", "/IM", "keykind-settings.exe"]).status();
    // Until Windows has let go of the files
    std::thread::sleep(Duration::from_millis(500));
}

/// Through the task, for the same rights as at sign-in. Without one (only for this account, or no start at sign-in)
/// directly. Not `always`: only for accounts that have Keykind on at sign-in, for installs by the system itself.
pub fn start(folder: &Path, always: bool) -> Result<(), String> {
    if task::start(task::NAME, always).is_ok() {
        return Ok(());
    }
    Command::new(folder.join("keykind.exe")).current_dir(folder).spawn().map(|_| ()).map_err(|e| format!("keykind.exe: {e}"))
}

pub fn remove_drivers(folder: &Path) -> Result<(), String> {
    let mut files: Vec<String> = DRIVER_RECORDS.iter().flat_map(|key| registry::value_names(key)).map(|file| file.to_lowercase()).collect();
    files.sort();
    files.dedup();
    let mut failed = Vec::new();
    for file in files {
        // keykind.exe knows how, and leaves drivers of others alone
        let ok = hidden(folder.join("keykind.exe")).args(["--driver", "remove", &file]).status().is_ok_and(|status| status.success());
        if !ok {
            failed.push(file);
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("not removed: {}", failed.join(", "))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_from_the_msi() {
        assert_eq!(folder(r"C:\Program Files\Keykind\."), Path::new(r"C:\Program Files\Keykind"));
        assert_eq!(folder(r"C:\Program Files\Keykind"), Path::new(r"C:\Program Files\Keykind"));
    }
}
