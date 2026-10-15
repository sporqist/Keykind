//! Driver data: the Neo project's layout IDs, drivers.json and the hash used to check driver files

use keykind_core::driver::{sha256_hex, DriverSpec, DriverStatus, FileState, Manifest, DRIVERS};

#[test]
fn sha256_matches_the_standard_vectors() {
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // More than one block, and a length that needs an extra padding block
    assert_eq!(sha256_hex(&[b'a'; 1000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    assert_eq!(sha256_hex(&[0u8; 56]).len(), 64);
}

#[test]
fn layout_ids_follow_the_neo_project() {
    let neo = DriverSpec::by_layout("Neo").unwrap();
    assert_eq!(neo.file, "kbdneo2.dll");
    assert_eq!(neo.hkl(), 0xF0C0_0407);
    assert_eq!(neo.input_tip(), "0407:B0000407");
    assert_eq!(neo.display_name(), r"@%SystemRoot%\system32\kbdneo2.dll,-1000");
    assert_eq!(DriverSpec::by_file("KBDNOTED.DLL").unwrap().klid, "b0060407");
    // Every layout ID and KLID is unique, and every driver's layout exists in layouts.json
    let layouts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../layouts.json")).unwrap();
    for (i, a) in DRIVERS.iter().enumerate() {
        assert!(layouts.contains(&format!("\"dllName\": \"{}\"", a.file)), "{} not linked in layouts.json", a.file);
        for b in &DRIVERS[i + 1..] {
            assert!(a.layout_id != b.layout_id && a.klid != b.klid);
        }
    }
}

#[test]
fn manifest_and_status_round_trip() {
    let manifest = Manifest::parse(
        "\u{feff}{\"source\": \"https://git.neo-layout.org/neo/neo-layout\", \"commit\": \"cf36e07\", \"files\": [\
         {\"arch\": \"x64\", \"file\": \"kbdneo2.dll\", \"sha256\": \"ABC\"}, {\"arch\": \"wow64\", \"file\": \"kbdneo2.dll\", \"sha256\": \"def\"}]}",
    )
    .unwrap();
    assert_eq!(manifest.hash("x64", "KBDNEO2.DLL"), Some("abc"));
    assert_eq!(manifest.hash("arm64", "kbdneo2.dll"), None);
    assert!(Manifest::parse("{\"files\": []}").is_err());

    let status = DriverStatus {
        spec: *DriverSpec::by_layout("Bone").unwrap(),
        file64: FileState::Ours,
        file32: FileState::Missing,
        registered: true,
        in_list: false,
        active: false,
        installed_by_keykind: true,
    };
    assert!(status.installed());
    assert_eq!(DriverStatus::from_json(&status.to_json()), Some(status));
}
