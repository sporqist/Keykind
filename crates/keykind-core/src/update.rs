//! Automatic updates (approved design: variant B): how often to look, what to do with a new version, and the
//! pure parts of looking: comparing versions, reading GitHub's release data, finding the setup and its checksum.
//! Downloading and installing happen in the Windows crate.

use serde_json::Value;

/// "Nach Updates suchen"
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckInterval {
    Never,
    Daily,
    #[default]
    Weekly,
    Monthly,
}

impl CheckInterval {
    pub fn parse(name: &str) -> Option<CheckInterval> {
        Some(match name.to_ascii_lowercase().as_str() {
            "never" => CheckInterval::Never,
            "daily" => CheckInterval::Daily,
            "weekly" => CheckInterval::Weekly,
            "monthly" => CheckInterval::Monthly,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            CheckInterval::Never => "never",
            CheckInterval::Daily => "daily",
            CheckInterval::Weekly => "weekly",
            CheckInterval::Monthly => "monthly",
        }
    }

    fn seconds(self) -> Option<u64> {
        const DAY: u64 = 24 * 60 * 60;
        match self {
            CheckInterval::Never => None,
            CheckInterval::Daily => Some(DAY),
            CheckInterval::Weekly => Some(7 * DAY),
            CheckInterval::Monthly => Some(30 * DAY),
        }
    }

    /// Is a check due, given the last one (Unix seconds, `None` if never) and now?
    pub fn due(self, last_check: Option<u64>, now: u64) -> bool {
        match (self.seconds(), last_check) {
            (None, _) => false,
            (Some(_), None) => true,
            // A clock that went backwards counts as due, so a wrong date can't stop updates for good
            (Some(interval), Some(last)) => now < last || now - last >= interval,
        }
    }
}

/// "Neue Versionen"
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateAction {
    /// Nur Bescheid sagen
    Notify,
    /// Herunterladen und vorher fragen
    #[default]
    DownloadAndAsk,
    /// Beim nächsten Start installieren
    InstallAtNextStart,
    /// Sofort installieren
    InstallNow,
}

impl UpdateAction {
    pub fn parse(name: &str) -> Option<UpdateAction> {
        Some(match name.to_ascii_lowercase().as_str() {
            "notify" => UpdateAction::Notify,
            "download" => UpdateAction::DownloadAndAsk,
            "installatnextstart" => UpdateAction::InstallAtNextStart,
            "installnow" => UpdateAction::InstallNow,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            UpdateAction::Notify => "notify",
            UpdateAction::DownloadAndAsk => "download",
            UpdateAction::InstallAtNextStart => "installAtNextStart",
            UpdateAction::InstallNow => "installNow",
        }
    }
}

/// What an administrator set for every account (KEYKIND_UPDATES of the installer). Wins over the account's own settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePolicy {
    /// Install new versions, at the next start
    Install,
    /// Only tell about them
    Notify,
    /// Don't look for them
    Off,
}

impl UpdatePolicy {
    pub fn parse(name: &str) -> Option<UpdatePolicy> {
        Some(match name.to_ascii_lowercase().as_str() {
            "install" => UpdatePolicy::Install,
            "notify" => UpdatePolicy::Notify,
            "off" => UpdatePolicy::Off,
            _ => return None,
        })
    }

    /// The settings that hold under it. How often to look stays the account's choice, except
    /// that it can't be never.
    pub fn applied(self, check: CheckInterval) -> (CheckInterval, UpdateAction) {
        let looking = if check == CheckInterval::Never { CheckInterval::default() } else { check };
        match self {
            UpdatePolicy::Install => (looking, UpdateAction::InstallAtNextStart),
            UpdatePolicy::Notify => (looking, UpdateAction::Notify),
            // Not even one that was downloaded before
            UpdatePolicy::Off => (CheckInterval::Never, UpdateAction::Notify),
        }
    }
}

// ─── Versions ──────────────────────────────────────────────────────────────────

/// A release version like "v2.1.0" or "2.1". Development builds ("dev-…", empty) have none and never update.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().trim_start_matches(['v', 'V']);
        // Pre-releases ("2.1.0-beta.1") aren't offered as updates
        if text.contains(['-', '+']) {
            return None;
        }
        let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
        let major = parts.next()??;
        let minor = parts.next().unwrap_or(Some(0))?;
        let patch = parts.next().unwrap_or(Some(0))?;
        if parts.next().is_some() {
            return None;
        }
        Some(Version(major, minor, patch))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

// ─── Releases ──────────────────────────────────────────────────────────────────

/// The newest release, as far as updating cares
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    /// The release page, for "Was ist neu?"
    pub page: String,
    /// Download address of Keykind-Setup-<tag>.msi
    pub setup_url: String,
    pub setup_name: String,
    /// Download address of SHA256SUMS
    pub checksums_url: String,
}

/// The setup's file name in a release: "Keykind-Setup-v2.1.0.msi" for x64 (which also runs on ARM64 Windows),
/// "Keykind-Setup-v2.1.0-arm64.msi" for the native ARM64 build
pub fn setup_name(tag: &str, arch: &str) -> String {
    if arch == "arm64" { format!("Keykind-Setup-{tag}-arm64.msi") } else { format!("Keykind-Setup-{tag}.msi") }
}

/// Reads GitHub's answer for the latest release, for the running build's architecture ("x64" or "arm64").
/// `None` if it's a draft, a pre-release, or lacks the setup or the checksums.
pub fn parse_release(json: &str, arch: &str) -> Option<Release> {
    let value: Value = serde_json::from_str(json).ok()?;
    if value.get("draft").and_then(Value::as_bool) == Some(true) || value.get("prerelease").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let tag = value.get("tag_name")?.as_str()?.to_string();
    let version = Version::parse(&tag)?;
    let assets = value.get("assets")?.as_array()?;
    let asset = |name: &str| {
        assets.iter().find(|a| a.get("name").and_then(Value::as_str) == Some(name)).and_then(|a| a.get("browser_download_url")?.as_str()).map(str::to_string)
    };
    let setup_name = setup_name(&tag, arch);
    Some(Release {
        version,
        page: value.get("html_url").and_then(Value::as_str).unwrap_or_default().to_string(),
        setup_url: asset(&setup_name)?,
        checksums_url: asset("SHA256SUMS")?,
        setup_name,
        tag,
    })
}

/// The newer release, if `latest` is newer than the running version
pub fn newer(current: Option<Version>, latest: Release) -> Option<Release> {
    (latest.version > current?).then_some(latest)
}

/// The hash of `file` in a SHA256SUMS file ("<hash>  <name>" per line, as sha256sum writes it; a "*" before the name
/// marks binary mode)
pub fn checksum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        (name == file && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
    })
}
