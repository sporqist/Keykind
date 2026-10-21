//! The settings window's side of the native layout drivers: asks `keykind.exe --driver` for the status and runs its
//! install, remove and add commands, elevated when needed (see keykind-win's driver module). Runs on a background
//! thread, so the window stays responsive while Windows asks for administrator rights.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use keykind_core::driver::{DriverStatus, Manifest};
use serde_json::Value;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// What the user asked for on a layout card
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Install, update or repair; `true` replaces a driver someone else installed
    Install(&'static str, bool),
    Remove(&'static str),
    /// Into the language list (no administrator rights needed)
    Add(&'static str),
}

/// No console window flashing up for the background calls
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn keykind_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.with_file_name("keykind.exe"))
}

/// Whether this package has the driver's files: keykind.exe only installs from the `drivers` folder next to it, and
/// only files that drivers.json lists for System32 and SysWOW64. Checked before Windows asks for an admin password,
/// so a package without drivers says so instead of failing after the password.
pub fn shipped(file: &str) -> bool {
    let Some(dir) = keykind_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("drivers"))) else { return false };
    let Some(manifest) = std::fs::read_to_string(dir.join("drivers.json")).ok().and_then(|json| Manifest::parse(&json).ok()) else {
        return false;
    };
    let system32 = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    [system32, "wow64"].iter().all(|arch| manifest.hash(arch, file).is_some() && dir.join(arch).join(file).is_file())
}

/// The status of every driver
pub fn status() -> Result<Vec<DriverStatus>, String> {
    let output = Command::new(keykind_exe()?).args(["--driver", "status"]).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    if let Some(error) = json.get("error").and_then(Value::as_str) {
        return Err(error.to_string());
    }
    Ok(json.get("drivers").and_then(Value::as_array).map(|all| all.iter().filter_map(DriverStatus::from_json).collect()).unwrap_or_default())
}

/// Runs the action; installing and removing ask Windows for administrator rights unless this window has them
pub fn run(action: Action) -> Result<(), String> {
    let (command, file, replace) = match action {
        Action::Install(file, replace) => ("install", file, replace),
        Action::Remove(file) => ("remove", file, false),
        Action::Add(file) => ("add", file, false),
    };
    let out = std::env::temp_dir().join(format!("keykind-driver-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let mut args = vec!["--driver".to_string(), command.to_string(), file.to_string(), "--out".to_string(), out.display().to_string()];
    if replace {
        args.push("--replace".into());
    }
    if command == "install" && !shipped(file) {
        return Err("this Keykind package has no driver files".into());
    }
    let elevated_needed = command != "add";
    if elevated_needed {
        run_elevated(&keykind_exe()?, &args)?;
    } else {
        Command::new(keykind_exe()?).args(&args).creation_flags(CREATE_NO_WINDOW).status().map_err(|e| e.to_string())?;
    }
    let result = std::fs::read_to_string(&out).map_err(|_| "no answer from keykind.exe".to_string())?;
    let _ = std::fs::remove_file(&out);
    let json: Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
    match json.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_string()),
        None => Ok(()),
    }
}

/// Starts keykind.exe with the "runas" verb (Windows asks for administrator rights if needed) and waits for it
fn run_elevated(exe: &std::path::Path, args: &[String]) -> Result<(), String> {
    let quoted: Vec<String> = args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect();
    let file = HSTRING::from(exe.as_os_str());
    let parameters = HSTRING::from(quoted.join(" "));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings live until the call returns; the process handle is closed below
    unsafe {
        // Declining the prompt fails here ("The operation was canceled by the user")
        ShellExecuteExW(&mut info).map_err(|e| e.message())?;
        if !info.hProcess.is_invalid() {
            if WaitForSingleObject(info.hProcess, INFINITE) != WAIT_OBJECT_0 {
                return Err("keykind.exe didn't finish".into());
            }
            let _ = CloseHandle(info.hProcess);
        }
    }
    Ok(())
}
