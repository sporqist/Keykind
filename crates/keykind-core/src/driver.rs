//! The Neo project's native keyboard layout drivers (kbdneo2.dll and friends): which layouts have one, how Windows
//! knows them, and what Keykind ships of them (`drivers.json`, written by scripts/build-drivers.ps1).
//!
//! Checking and installing happen in the Windows crate; this is the data both sides agree on. The layout IDs (KLIDs)
//! are the Neo project's own (windows/kbdneo2/build/*_install.reg), so an install by Keykind and one by hand are the
//! same thing to Windows.

use serde_json::Value;

/// One driver, as the Neo project registers it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverSpec {
    /// The layout in layouts.json that goes with it
    pub layout: &'static str,
    pub file: &'static str,
    /// Key under HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts
    pub klid: &'static str,
    /// "Layout Id" value; also part of the input locale handle
    pub layout_id: u16,
    /// "Layout Text": the name Windows shows
    pub text: &'static str,
}

/// German language ID, the language all Neo drivers are registered for
pub const LANGUAGE_GERMAN: u16 = 0x0407;

pub const DRIVERS: [DriverSpec; 6] = [
    DriverSpec { layout: "Neo", file: "kbdneo2.dll", klid: "b0000407", layout_id: 0x00c0, text: "Deutsch (Neo)" },
    DriverSpec { layout: "NeoQwertz", file: "kbdgr2.dll", klid: "b0010407", layout_id: 0x00c1, text: "Deutsch (NeoQwertz)" },
    DriverSpec { layout: "Bone", file: "kbdbone.dll", klid: "b0020407", layout_id: 0x00c2, text: "Deutsch (Bone)" },
    DriverSpec { layout: "Mine", file: "kbdmine.dll", klid: "b0030407", layout_id: 0x00c3, text: "Deutsch (Mine)" },
    DriverSpec { layout: "KOY", file: "kbdkoy.dll", klid: "b0050407", layout_id: 0x00c5, text: "Deutsch (KOY)" },
    DriverSpec { layout: "Noted", file: "kbdnoted.dll", klid: "b0060407", layout_id: 0x00c6, text: "Deutsch (Noted)" },
];

impl DriverSpec {
    pub fn by_file(file: &str) -> Option<&'static DriverSpec> {
        DRIVERS.iter().find(|spec| spec.file.eq_ignore_ascii_case(file))
    }

    pub fn by_layout(layout: &str) -> Option<&'static DriverSpec> {
        DRIVERS.iter().find(|spec| spec.layout == layout)
    }

    /// The input locale handle (HKL) Windows uses for the layout: device ID 0xF000 plus the layout ID, then the
    /// language
    pub fn hkl(&self) -> u32 {
        (0xF000 | u32::from(self.layout_id)) << 16 | u32::from(LANGUAGE_GERMAN)
    }

    /// "Language:layout" as InstallLayoutOrTip takes it, e.g. "0407:B0000407"
    pub fn input_tip(&self) -> String {
        format!("{:04X}:{}", LANGUAGE_GERMAN, self.klid.to_ascii_uppercase())
    }

    /// "Layout Display Name": the name from the driver's own resources
    pub fn display_name(&self) -> String {
        format!("@%SystemRoot%\\system32\\{},-1000", self.file)
    }
}

// ─── drivers.json ──────────────────────────────────────────────────────────────

/// The drivers Keykind ships: where they were built from, and each file's hash
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub source: String,
    pub commit: String,
    pub files: Vec<ManifestFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFile {
    /// "x64" and "arm64" go to System32, "wow64" to SysWOW64
    pub arch: String,
    pub file: String,
    /// Lowercase hex
    pub sha256: String,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Manifest, String> {
        let value: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("drivers.json: missing \"{key}\""));
        let files = value
            .get("files")
            .and_then(Value::as_array)
            .ok_or("drivers.json: missing \"files\"")?
            .iter()
            .map(|f| Ok(ManifestFile { arch: text(f, "arch")?, file: text(f, "file")?, sha256: text(f, "sha256")?.to_ascii_lowercase() }))
            .collect::<Result<_, String>>()?;
        Ok(Manifest { source: text(&value, "source")?, commit: text(&value, "commit")?, files })
    }

    pub fn hash(&self, arch: &str, file: &str) -> Option<&str> {
        self.files.iter().find(|f| f.arch == arch && f.file.eq_ignore_ascii_case(file)).map(|f| f.sha256.as_str())
    }
}

// ─── Status ────────────────────────────────────────────────────────────────────

/// A driver file in a system folder
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    Missing,
    /// Same content as the file Keykind ships
    Ours,
    /// Present, but different content (installed by hand, an older version, or someone else's)
    Other,
}

impl FileState {
    pub fn name(self) -> &'static str {
        match self {
            FileState::Missing => "missing",
            FileState::Ours => "ours",
            FileState::Other => "other",
        }
    }
}

/// The four checks of a driver, as the settings window shows them
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverStatus {
    pub spec: DriverSpec,
    /// System32 (64-bit programs)
    pub file64: FileState,
    /// SysWOW64 (32-bit programs)
    pub file32: FileState,
    /// Windows knows the layout (the registry key points at the file)
    pub registered: bool,
    /// In the user's language list: selectable with Win+Space
    pub in_list: bool,
    /// The current input language
    pub active: bool,
    /// Keykind put the files there (and may remove them)
    pub installed_by_keykind: bool,
}

impl DriverStatus {
    pub fn installed(&self) -> bool {
        self.file64 != FileState::Missing || self.registered
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "layout": self.spec.layout,
            "file": self.spec.file,
            "file64": self.file64.name(),
            "file32": self.file32.name(),
            "registered": self.registered,
            "inList": self.in_list,
            "active": self.active,
            "installedByKeykind": self.installed_by_keykind,
        })
    }

    pub fn from_json(value: &Value) -> Option<DriverStatus> {
        let file_state = |key: &str| match value.get(key)?.as_str()? {
            "missing" => Some(FileState::Missing),
            "ours" => Some(FileState::Ours),
            "other" => Some(FileState::Other),
            _ => None,
        };
        let flag = |key: &str| value.get(key).and_then(Value::as_bool);
        Some(DriverStatus {
            spec: *DriverSpec::by_file(value.get("file")?.as_str()?)?,
            file64: file_state("file64")?,
            file32: file_state("file32")?,
            registered: flag("registered")?,
            in_list: flag("inList")?,
            active: flag("active")?,
            installed_by_keykind: flag("installedByKeykind")?,
        })
    }
}

// ─── SHA-256 ───────────────────────────────────────────────────────────────────

/// SHA-256 as lowercase hex (FIPS 180-4), for checking driver files without another dependency
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
        0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
        0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
        0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut message = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(majority);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (state, value) in h.iter_mut().zip(v) {
            *state = state.wrapping_add(value);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}
