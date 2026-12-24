//! Update logic: when to look, versions, GitHub's release data and checksums

use keykind_core::update::{checksum_for, newer, parse_release, setup_name, CheckInterval, UpdateAction, Version};

#[test]
fn intervals() {
    let day = 24 * 60 * 60;
    assert!(!CheckInterval::Never.due(None, 1_000_000));
    assert!(CheckInterval::Weekly.due(None, 1_000_000));
    assert!(!CheckInterval::Weekly.due(Some(1_000_000), 1_000_000 + 6 * day));
    assert!(CheckInterval::Weekly.due(Some(1_000_000), 1_000_000 + 7 * day));
    assert!(CheckInterval::Daily.due(Some(1_000_000), 1_000_000 + day));
    // A clock that went backwards
    assert!(CheckInterval::Monthly.due(Some(1_000_000), 10));
    for interval in [CheckInterval::Never, CheckInterval::Daily, CheckInterval::Weekly, CheckInterval::Monthly] {
        assert_eq!(CheckInterval::parse(interval.name()), Some(interval));
    }
    for action in [UpdateAction::Notify, UpdateAction::DownloadAndAsk, UpdateAction::InstallAtNextStart, UpdateAction::InstallNow] {
        assert_eq!(UpdateAction::parse(action.name()), Some(action));
    }
}

#[test]
fn versions() {
    assert_eq!(Version::parse("v2.1.0"), Some(Version(2, 1, 0)));
    assert_eq!(Version::parse("2.1"), Some(Version(2, 1, 0)));
    assert_eq!(Version::parse("v10"), Some(Version(10, 0, 0)));
    assert!(Version(2, 10, 0) > Version(2, 9, 9));
    // Development builds and pre-releases have no version for updating
    for text in ["", "dev-33e45d4", "v2.1.0-beta.1", "2.1.0.4", "v2.x"] {
        assert_eq!(Version::parse(text), None, "{text}");
    }
    assert_eq!(Version(2, 1, 3).to_string(), "2.1.3");
}

const RELEASE: &str = r#"{
  "tag_name": "v2.1.0", "html_url": "https://github.com/sporqist/Keykind/releases/tag/v2.1.0",
  "draft": false, "prerelease": false,
  "assets": [
    {"name": "Keykind-Rust_Neo.zip", "browser_download_url": "https://example.org/neo.zip"},
    {"name": "Keykind-Setup-v2.1.0.msi", "browser_download_url": "https://example.org/setup.exe"},
    {"name": "SHA256SUMS", "browser_download_url": "https://example.org/SHA256SUMS"}
  ]
}"#;

#[test]
fn releases() {
    let release = parse_release(RELEASE, "x64").unwrap();
    assert_eq!(release.version, Version(2, 1, 0));
    assert_eq!(release.setup_url, "https://example.org/setup.exe");
    assert_eq!(release.checksums_url, "https://example.org/SHA256SUMS");
    assert_eq!(release.setup_name, "Keykind-Setup-v2.1.0.msi");

    assert!(newer(Some(Version(2, 0, 0)), release.clone()).is_some());
    assert!(newer(Some(Version(2, 1, 0)), release.clone()).is_none());
    assert!(newer(Some(Version(3, 0, 0)), release.clone()).is_none());
    // Development builds never update
    assert!(newer(None, release).is_none());

    assert!(parse_release(&RELEASE.replace(r#""prerelease": false"#, r#""prerelease": true"#), "x64").is_none());
    assert!(parse_release(&RELEASE.replace("SHA256SUMS", "checksums.txt"), "x64").is_none());
    assert!(parse_release(&RELEASE.replace("Keykind-Setup-v2.1.0.msi", "setup.exe"), "x64").is_none());
    assert!(parse_release("{\"message\": \"Not Found\"}", "x64").is_none());

    // The native ARM64 build looks for its own setup
    assert_eq!(setup_name("v2.1.0", "arm64"), "Keykind-Setup-v2.1.0-arm64.msi");
    assert!(parse_release(RELEASE, "arm64").is_none());
    let both = RELEASE.replace(
        r#"{"name": "SHA256SUMS""#,
        r#"{"name": "Keykind-Setup-v2.1.0-arm64.msi", "browser_download_url": "https://example.org/setup-arm64.exe"},
    {"name": "SHA256SUMS""#,
    );
    assert_eq!(parse_release(&both, "arm64").unwrap().setup_url, "https://example.org/setup-arm64.exe");
    assert_eq!(parse_release(&both, "x64").unwrap().setup_url, "https://example.org/setup.exe");
}

#[test]
fn checksums() {
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let sums = format!("{hash}  Keykind-Setup-v2.1.0.msi\n{}  Keykind-Rust_Neo.zip\n", "0".repeat(64));
    assert_eq!(checksum_for(&sums, "Keykind-Setup-v2.1.0.msi").as_deref(), Some(hash));
    assert_eq!(checksum_for(&format!("{} *Keykind-Setup-v2.1.0.msi", hash.to_uppercase()), "Keykind-Setup-v2.1.0.msi").as_deref(), Some(hash));
    assert_eq!(checksum_for(&sums, "missing.exe"), None);
    assert_eq!(checksum_for("abc  Keykind-Setup-v2.1.0.msi", "Keykind-Setup-v2.1.0.msi"), None);
}

#[test]
fn an_administrators_choice_wins() {
    use keykind_core::update::UpdatePolicy;
    let (never, daily) = (CheckInterval::Never, CheckInterval::Daily);
    let applied = |policy, check| UpdatePolicy::parse(policy).unwrap().applied(check);
    assert_eq!(applied("install", daily), (daily, UpdateAction::InstallAtNextStart));
    assert_eq!(applied("Notify", never), (CheckInterval::Weekly, UpdateAction::Notify));
    assert_eq!(applied("off", daily), (never, UpdateAction::Notify));
    assert_eq!(UpdatePolicy::parse("sometimes"), None);
}
