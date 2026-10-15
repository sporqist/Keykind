//! The settings window's side of updates: shows what update.json says and runs `keykind.exe --update check|install`
//! (see keykind-win's update module) on a background thread.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// No console window flashing up
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What the page shows
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Unix seconds of the last look
    pub last_check: Option<u64>,
    /// A newer version: its number, and whether it's downloaded and waits
    pub available: Option<(String, bool)>,
    /// GitHub has no release yet
    pub no_release: bool,
}

/// From update.json, without going to the network
pub fn load(state: &Path) -> Status {
    let Ok(json) = std::fs::read_to_string(state).map_err(|_| ()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|_| ())) else { return Status::default() };
    let available = json.get("available").filter(|a| !a.is_null()).and_then(|a| Some((a.get("version")?.as_str()?.to_string(), a.get("setup").is_some_and(|s| s.is_string()))));
    Status { last_check: json.get("lastCheck").and_then(Value::as_u64), available, no_release: false }
}

fn keykind(args: &[&str]) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("keykind.exe");
    let output = Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_slice(&output.stdout).map_err(|_| "no answer from keykind.exe".to_string())?;
    match json.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_string()),
        None => Ok(json),
    }
}

/// Looks now, doing what the settings say with a new version (downloading it, for example)
pub fn check(action: &str, state: &Path) -> Result<Status, String> {
    let state_arg = state.display().to_string();
    let json = keykind(&["--update", "check", "--action", action, "--state", &state_arg])?;
    let mut status = load(state);
    status.no_release = json.get("status").and_then(Value::as_str) == Some("noRelease");
    Ok(status)
}

/// Runs the downloaded setup (it asks for administrator rights if needed, then restarts Keykind)
pub fn install(state: &Path) -> Result<(), String> {
    keykind(&["--update", "install", "--state", &state.display().to_string()]).map(|_| ())
}
