//! Looking for, downloading and installing updates (the logic is in keykind-core's update module).
//!
//! The newest release comes from GitHub's API over HTTPS (WinHTTP, the system's proxy settings). A setup only
//! counts if its SHA-256 matches the release's SHA256SUMS. It's stored in the program folder's `updates` folder,
//! which only administrators can change (Keykind runs elevated), and checked again right before it runs, with the
//! file kept locked against writes meanwhile. The setup installs silently, stops Keykind and starts it again.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use keykind_core::driver::sha256_hex;
use keykind_core::update::{checksum_for, newer, parse_release, Release, UpdateAction, Version};
use serde_json::{json, Value};

/// GitHub's API for the newest release of the fork
#[cfg(not(feature = "update-test"))]
pub const RELEASES_URL: &str = "https://api.github.com/repos/sporqist/Keykind/releases/latest";
/// Test builds only (`--features update-test`): a local server stands in for GitHub, see scripts/update-test.ps1
#[cfg(feature = "update-test")]
pub const RELEASES_URL: &str = "http://127.0.0.1:8765/releases/latest";

/// Which setup this build updates itself with
pub const ARCH: &str = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };

/// Releases are tagged "v2.1.0"; development builds have no version and never update
pub fn current_version() -> Option<Version> {
    Version::parse(option_env!("KEYKIND_VERSION").unwrap_or(""))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What was found last time, kept in update.json next to config.json
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub last_check: Option<u64>,
    pub available: Option<Available>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Available {
    pub version: Version,
    pub tag: String,
    /// The release page, for "Was ist neu?"
    pub page: String,
    /// The downloaded and checked setup, if downloading was wanted
    pub setup: Option<(PathBuf, String)>,
}

impl State {
    pub fn load(path: &Path) -> State {
        let Ok(json) = fs::read_to_string(path).map_err(|_| ()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|_| ())) else { return State::default() };
        let available = json.get("available").and_then(|a| {
            Some(Available {
                version: Version::parse(a.get("version")?.as_str()?)?,
                tag: a.get("tag")?.as_str()?.to_string(),
                page: a.get("page").and_then(Value::as_str).unwrap_or_default().to_string(),
                setup: match (a.get("setup").and_then(Value::as_str), a.get("sha256").and_then(Value::as_str)) {
                    (Some(path), Some(hash)) => Some((PathBuf::from(path), hash.to_string())),
                    _ => None,
                },
            })
        });
        State { last_check: json.get("lastCheck").and_then(Value::as_u64), available }
    }

    pub fn save(&self, path: &Path) {
        let available = self.available.as_ref().map(|a| {
            json!({
                "version": a.version.to_string(),
                "tag": a.tag,
                "page": a.page,
                "setup": a.setup.as_ref().map(|(path, _)| path.display().to_string()),
                "sha256": a.setup.as_ref().map(|(_, hash)| hash.clone()),
            })
        });
        let _ = fs::write(path, format!("{:#}\n", json!({ "lastCheck": self.last_check, "available": available })));
    }
}

/// Result of looking
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No release published yet (GitHub answers 404)
    NoRelease,
    UpToDate,
    Available(Available),
}

/// Downloads `url`; `Ok(None)` for 404
pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<u8>>, String>;

/// Looks for a newer release and, unless the user only wants to be told, downloads and checks its setup into
/// `download_dir`. Updates `state` (saved by the caller).
pub fn check(fetch: Fetch, current: Option<Version>, action: UpdateAction, download_dir: &Path, state: &mut State) -> Result<Outcome, String> {
    state.last_check = Some(now());
    let Some(json) = fetch(RELEASES_URL)? else {
        state.available = None;
        return Ok(Outcome::NoRelease);
    };
    let Some(release) = parse_release(&String::from_utf8_lossy(&json), ARCH) else { return Ok(Outcome::NoRelease) };
    let Some(release) = newer(current, release) else {
        state.available = None;
        return Ok(Outcome::UpToDate);
    };
    // Already downloaded and still there: nothing to fetch again
    if let Some(previous) = state.available.as_ref().filter(|a| a.version == release.version && a.setup.as_ref().is_some_and(|(path, _)| path.is_file())) {
        return Ok(Outcome::Available(previous.clone()));
    }
    let setup = if action == UpdateAction::Notify { None } else { Some(download(fetch, &release, download_dir)?) };
    let available = Available { version: release.version, tag: release.tag.clone(), page: release.page.clone(), setup };
    state.available = Some(available.clone());
    Ok(Outcome::Available(available))
}

/// After an update: forgets an available version that isn't newer than this one and deletes its setup. True if the
/// state changed. Development builds never update, so they forget any version (a test release left over from an
/// earlier install would otherwise be offered, and installed, over the development build).
pub fn forget_installed(state: &mut State, current: Option<Version>) -> bool {
    let Some(available) = &state.available else { return false };
    if current.is_some_and(|current| available.version > current) {
        return false;
    }
    if let Some((setup, _)) = &available.setup {
        let _ = fs::remove_file(setup);
    }
    state.available = None;
    true
}

fn download(fetch: Fetch, release: &Release, dir: &Path) -> Result<(PathBuf, String), String> {
    let sums = fetch(&release.checksums_url)?.ok_or("SHA256SUMS is missing")?;
    let expected = checksum_for(&String::from_utf8_lossy(&sums), &release.setup_name).ok_or("the setup is not in SHA256SUMS")?;
    let data = fetch(&release.setup_url)?.ok_or("the setup is missing")?;
    if sha256_hex(&data) != expected {
        return Err("the downloaded setup doesn't match SHA256SUMS".into());
    }
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(&release.setup_name);
    fs::write(&path, &data).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((path, expected))
}

/// Where downloaded setups go: the program folder's `updates` folder if Keykind may write there (it runs elevated
/// from Program Files), else the local app data folder
pub fn download_dir() -> PathBuf {
    let program = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("updates")));
    if let Some(dir) = program.filter(|dir| fs::create_dir_all(dir).is_ok() && fs::write(dir.join(".write-test"), "").is_ok()) {
        let _ = fs::remove_file(dir.join(".write-test"));
        return dir;
    }
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join(keykind_core::config::APP_DIR).join("updates")
}

/// Lets Windows Installer install the downloaded setup, with only a progress bar (and Windows' question for an
/// administrator if Keykind doesn't run as one). It checks the file once more and keeps it locked against writes, so
/// nothing can swap it in between. The setup stops Keykind and starts it again.
#[cfg(windows)]
pub fn install(setup: &Path, expected: &str) -> Result<(), String> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const FILE_SHARE_READ: u32 = 1;
    let mut file = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(setup).map_err(|e| format!("{}: {e}", setup.display()))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(|e| e.to_string())?;
    if sha256_hex(&data) != expected {
        return Err("the setup changed since it was downloaded; not running it".into());
    }
    let msiexec = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join(r"System32\msiexec.exe");
    let only_account = std::env::current_exe().ok().and_then(|exe| exe.parent().map(crate::install::read)).is_some_and(|install| install.only_account);
    let arguments = msi_arguments(setup, only_account);
    // SAFETY: plain FFI call with valid strings
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(msiexec.as_os_str()), &HSTRING::from(arguments), None, SW_SHOWNORMAL) };
    if result.0 as usize > 32 {
        // Windows Installer opens the file only after this returns, so it stays open (and unwritable) until the setup ends
        // this process
        std::mem::forget(file);
    } else {
        return Err(format!("the setup didn't start ({})", result.0 as usize));
    }
    Ok(())
}

/// An update stays where the installation is: for the whole PC or only for this account
fn msi_arguments(setup: &Path, only_account: bool) -> String {
    format!("/i \"{}\" /passive /norestart{}", setup.display(), if only_account { " MSIINSTALLPERUSER=1" } else { "" })
}

// ─── HTTPS ─────────────────────────────────────────────────────────────────────

/// GET over HTTPS with WinHTTP. `Ok(None)` for 404. Follows redirects (GitHub's downloads redirect to its CDN).
#[cfg(windows)]
pub fn https_get(url: &str) -> Result<Option<Vec<u8>>, String> {
    use std::ffi::c_void;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    /// Large enough for any setup, small enough to stop a runaway download
    const LIMIT: usize = 64 * 1024 * 1024;
    // Test builds also accept the local stand-in for GitHub, unencrypted; release builds only HTTPS
    let local = if cfg!(feature = "update-test") { url.strip_prefix("http://127.0.0.1:8765") } else { None };
    let (rest, port, flags) = match local {
        Some(path) => (path, 8765, WINHTTP_OPEN_REQUEST_FLAGS(0)),
        None => (url.strip_prefix("https://").ok_or("only https addresses")?, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE),
    };
    let (host, path) = match local {
        Some(path) => ("127.0.0.1", path.to_string()),
        None => rest.split_once('/').map_or((rest, "/".to_string()), |(h, p)| (h, format!("/{p}"))),
    };

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: a handle WinHTTP gave us
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    let agent = HSTRING::from(format!("Keykind/{}", option_env!("KEYKIND_VERSION").unwrap_or("dev")));
    // SAFETY: WinHTTP calls with valid strings and buffers; handles are closed by `Handle`
    unsafe {
        let session = Handle(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let connection = Handle(WinHttpConnect(session.0, &HSTRING::from(host), port, 0));
        if connection.0.is_null() {
            return Err(format!("can't connect to {host}"));
        }
        let request = Handle(WinHttpOpenRequest(connection.0, w!("GET"), &HSTRING::from(path.as_str()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags));
        if request.0.is_null() {
            return Err("WinHttpOpenRequest failed".into());
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json, application/octet-stream\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(|e| format!("{host}: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("{host}: {e}"))?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())
            .map_err(|e| e.to_string())?;
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(format!("{host} answered {status}"));
        }
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(|e| e.to_string())?;
            if available == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read).map_err(|e| e.to_string())?;
            body.truncate(start + read as usize);
            if body.len() > LIMIT {
                return Err("download too large".into());
            }
        }
        Ok(Some(body))
    }
}

/// `keykind.exe --update check [--action <name>] --state <update.json> [--out <path>]` looks now (for the settings
/// window's button) and prints the outcome as JSON; `--update install --state <update.json>` runs a downloaded setup.
#[cfg(windows)]
pub fn cli(args: &[String]) -> std::process::ExitCode {
    use keykind_core::update::UpdateAction;
    use std::process::ExitCode;

    let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let emit = |value: Value| match option("--out") {
        Some(path) => {
            let _ = fs::write(path, value.to_string());
        }
        None => println!("{value}"),
    };
    let Some(state_path) = option("--state").map(PathBuf::from) else {
        emit(json!({ "error": "--state is missing" }));
        return ExitCode::FAILURE;
    };
    let mut state = State::load(&state_path);
    let result = match args.first().map(String::as_str) {
        Some("check") => {
            let action = option("--action").and_then(|name| UpdateAction::parse(&name)).unwrap_or(UpdateAction::Notify);
            let result = check(&https_get, current_version(), action, &download_dir(), &mut state);
            state.save(&state_path);
            result.map(|outcome| match outcome {
                Outcome::NoRelease => json!({ "status": "noRelease" }),
                Outcome::UpToDate => json!({ "status": "upToDate" }),
                Outcome::Available(a) => json!({ "status": "available", "version": a.version.to_string(), "page": a.page, "downloaded": a.setup.is_some() }),
            })
        }
        Some("install") => match state.available.and_then(|a| a.setup) {
            Some((setup, hash)) => install(&setup, &hash).map(|()| json!({ "ok": true })),
            None => Err("no downloaded update".into()),
        },
        other => Err(format!("unknown command {other:?}")),
    };
    match result {
        Ok(mut value) => {
            value["lastCheck"] = json!(state.last_check);
            value["version"] = value.get("version").cloned().unwrap_or(json!(current_version().map(|v| v.to_string())));
            emit(value);
            ExitCode::SUCCESS
        }
        Err(e) => {
            emit(json!({ "error": e }));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keykind_core::update::setup_name;
    use std::collections::HashMap;

    fn release_json(tag: &str) -> String {
        format!(
            r#"{{"tag_name": "{tag}", "html_url": "https://github.com/sporqist/Keykind/releases/tag/{tag}", "draft": false, "prerelease": false,
                "assets": [{{"name": "Keykind-Setup-{tag}.msi", "browser_download_url": "https://example.org/setup-x64"}},
                           {{"name": "Keykind-Setup-{tag}-arm64.msi", "browser_download_url": "https://example.org/setup-arm64"}},
                           {{"name": "SHA256SUMS", "browser_download_url": "https://example.org/sums"}}]}}"#
        )
    }

    /// A fake web: address to content
    fn web(entries: &[(&str, Vec<u8>)]) -> impl Fn(&str) -> Result<Option<Vec<u8>>, String> {
        let map: HashMap<String, Vec<u8>> = entries.iter().map(|(url, data)| (url.to_string(), data.clone())).collect();
        move |url| Ok(map.get(url).cloned())
    }

    // Both installers are listed, but only the one for this build can be downloaded.
    fn setup_web(published: &[u8], served: &[u8]) -> impl Fn(&str) -> Result<Option<Vec<u8>>, String> {
        let name = setup_name("v2.1.0", ARCH);
        let sums = format!("{}  {name}\n", sha256_hex(published)).into_bytes();
        web(&[
            (RELEASES_URL, release_json("v2.1.0").into_bytes()),
            (&format!("https://example.org/setup-{ARCH}"), served.to_vec()),
            ("https://example.org/sums", sums),
        ])
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keykind-update-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn forgets_the_setup_of_the_installed_version() {
        let dir = temp("forget");
        fs::create_dir_all(&dir).unwrap();
        let setup = dir.join("Keykind-Setup-v2.1.0.msi");
        fs::write(&setup, b"the setup").unwrap();
        let available = Available { version: Version(2, 1, 0), tag: "v2.1.0".into(), page: String::new(), setup: Some((setup.clone(), "hash".into())) };
        let mut state = State { available: Some(available), ..State::default() };

        // Still newer: kept
        assert!(!forget_installed(&mut state, Some(Version(2, 0, 0))));
        assert!(setup.is_file());
        // Installed: forgotten and deleted
        assert!(forget_installed(&mut state, Some(Version(2, 1, 0))));
        assert!(state.available.is_none() && !setup.exists());
        assert!(!forget_installed(&mut state, Some(Version(2, 1, 0))));
        // Development builds forget any version
        fs::write(&setup, b"the setup").unwrap();
        state.available = Some(Available { version: Version(2, 1, 0), tag: "v2.1.0".into(), page: String::new(), setup: Some((setup.clone(), "hash".into())) });
        assert!(forget_installed(&mut state, None));
        assert!(state.available.is_none() && !setup.exists());
    }

    #[test]
    fn downloads_and_checks_a_newer_setup() {
        let setup = b"the setup";
        let fetch = setup_web(setup, setup);
        let dir = temp("download");
        let mut state = State::default();
        let outcome = check(&fetch, Some(Version(2, 0, 0)), UpdateAction::DownloadAndAsk, &dir, &mut state).unwrap();
        let Outcome::Available(available) = outcome else { panic!("{outcome:?}") };
        let (path, hash) = available.setup.clone().unwrap();
        assert_eq!(path, dir.join(setup_name("v2.1.0", ARCH)));
        assert_eq!(fs::read(&path).unwrap(), setup);
        assert_eq!(hash, sha256_hex(setup));
        assert!(state.last_check.is_some());

        // Saved and loaded back
        let file = dir.join("update.json");
        state.save(&file);
        assert_eq!(State::load(&file), state);
        // Up to date, and only told
        let mut state = State::default();
        assert_eq!(check(&fetch, Some(Version(2, 1, 0)), UpdateAction::DownloadAndAsk, &dir, &mut state).unwrap(), Outcome::UpToDate);
        let Outcome::Available(told) = check(&fetch, Some(Version(2, 0, 0)), UpdateAction::Notify, &dir, &mut state).unwrap() else { panic!() };
        assert!(told.setup.is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_setup_that_doesnt_match_is_refused() {
        let fetch = setup_web(b"what was published", b"something else");
        let dir = temp("mismatch");
        let error = check(&fetch, Some(Version(2, 0, 0)), UpdateAction::InstallNow, &dir, &mut State::default()).unwrap_err();
        assert!(error.contains("doesn't match"), "{error}");
        assert!(!dir.join(setup_name("v2.1.0", ARCH)).exists());
    }

    #[test]
    fn updates_stay_where_keykind_is_installed() {
        let setup = Path::new(r"C:\Program Files\Keykind\updates\Keykind-Setup-v2.1.0.msi");
        assert_eq!(msi_arguments(setup, false), r#"/i "C:\Program Files\Keykind\updates\Keykind-Setup-v2.1.0.msi" /passive /norestart"#);
        assert!(msi_arguments(setup, true).ends_with(" MSIINSTALLPERUSER=1"));
    }

    #[test]
    fn no_release_and_development_builds() {
        let dir = temp("none");
        assert_eq!(check(&web(&[]), Some(Version(2, 0, 0)), UpdateAction::InstallNow, &dir, &mut State::default()).unwrap(), Outcome::NoRelease);
        let fetch = web(&[(RELEASES_URL, release_json("v9.0.0").into_bytes())]);
        // A development build never updates, even to a much newer release
        assert_eq!(check(&fetch, None, UpdateAction::InstallNow, &dir, &mut State::default()).unwrap(), Outcome::UpToDate);
    }

    /// Talks to GitHub: run with `cargo test -p keykind-win -- --ignored https`
    #[test]
    #[ignore]
    fn https_against_github() {
        let json = https_get("https://api.github.com/repos/Rojetto/ReNeo/releases/latest").unwrap().unwrap();
        let value: Value = serde_json::from_slice(&json).unwrap();
        let asset = value["assets"][0]["browser_download_url"].as_str().unwrap();
        // Release downloads redirect to GitHub's CDN
        let data = https_get(asset).unwrap().unwrap();
        assert!(data.len() > 100_000, "{} bytes from {asset}", data.len());
        assert_eq!(https_get("https://api.github.com/repos/sporqist/does-not-exist/releases/latest").unwrap(), None);
    }
}
