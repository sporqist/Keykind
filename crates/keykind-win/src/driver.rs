//! Installing, checking and removing the Neo project's native layout drivers (`keykind.exe --driver ...`).
//!
//! The settings window runs `keykind.exe --driver status` and shows the result; installing and removing run as
//! `keykind.exe --driver install|remove <file>` with administrator rights. All of it works on a [`System`]: the real
//! System32, SysWOW64 and HKLM, or folders and a fake registry in tests.
//!
//! Rules (see the shipping notes in the plan): files only come from Keykind's own `drivers` folder and only with the
//! hash in drivers.json; a driver Keykind didn't install is never removed or silently replaced; the previous layout
//! stays in the language list, so Win+Space always leads back.

#[cfg(test)]
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use keykind_core::driver::{sha256_hex, DriverSpec, DriverStatus, FileState, Manifest, DRIVERS};

/// HKLM key of a layout, below which Windows finds its driver
const LAYOUTS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";
/// HKLM key where Keykind records the drivers it installed: value name = file, data = its hash
const OWNED_KEY: &str = r"SOFTWARE\Keykind\Drivers";
/// The same for ReNeo, Keykind's old name: drivers it installed are Keykind's too
const OLD_OWNED_KEY: &str = r"SOFTWARE\ReNeo\Drivers";

/// Whether Keykind (or ReNeo, its old name) installed the driver file
fn owned(registry: &dyn Registry, file: &str) -> bool {
    registry.get(OWNED_KEY, file).is_some() || registry.get(OLD_OWNED_KEY, file).is_some()
}

/// Deletes ReNeo's record of the file, if there is one (deleting a value creates its key)
fn forget_old_record(registry: &mut dyn Registry, file: &str) -> Result<(), String> {
    if registry.get(OLD_OWNED_KEY, file).is_some() { registry.delete_value(OLD_OWNED_KEY, file) } else { Ok(()) }
}

/// The registry part Keykind touches: string values below HKLM
pub trait Registry {
    fn get(&self, key: &str, name: &str) -> Option<String>;
    fn set(&mut self, key: &str, name: &str, data: &str) -> Result<(), String>;
    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String>;
    fn delete_key(&mut self, key: &str) -> Result<(), String>;
}

pub struct System {
    /// Where 64-bit (or ARM64) drivers go
    pub system32: PathBuf,
    /// Where 32-bit drivers go, `None` on 32-bit Windows
    pub syswow64: Option<PathBuf>,
    /// "x64" or "arm64": which build goes to System32
    pub arch: &'static str,
    pub registry: Box<dyn Registry>,
}

/// The parts of the status that come from the user's session, not from files and registry
#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    pub in_list: bool,
    pub active: bool,
}

fn layout_key(spec: &DriverSpec) -> String {
    format!(r"{LAYOUTS_KEY}\{}", spec.klid)
}

fn file_state(path: &Path, expected: Option<&str>) -> FileState {
    match fs::read(path) {
        Err(_) => FileState::Missing,
        Ok(data) if expected == Some(sha256_hex(&data).as_str()) => FileState::Ours,
        Ok(_) => FileState::Other,
    }
}

pub fn status(system: &System, manifest: &Manifest, spec: &DriverSpec, session: Session) -> DriverStatus {
    let file64 = file_state(&system.system32.join(spec.file), manifest.hash(system.arch, spec.file));
    let file32 = system.syswow64.as_ref().map_or(FileState::Missing, |dir| file_state(&dir.join(spec.file), manifest.hash("wow64", spec.file)));
    let registered = system.registry.get(&layout_key(spec), "Layout File").is_some_and(|file| file.eq_ignore_ascii_case(spec.file));
    let installed_by_keykind = owned(system.registry.as_ref(), spec.file);
    DriverStatus { spec: *spec, file64, file32, registered, in_list: session.in_list, active: session.active, installed_by_keykind }
}

/// Copies the driver files from `source` (Keykind's `drivers` folder) and registers the layout. A driver someone else
/// installed is only replaced with `replace`. Files without a registered layout are leftovers of a removal by hand
/// (the Neo project's uninstall file only deletes the registry key); Windows doesn't use them, so they're replaced.
pub fn install(system: &mut System, source: &Path, manifest: &Manifest, spec: &DriverSpec, replace: bool) -> Result<(), String> {
    let current = status(system, manifest, spec, Session::default());
    let foreign = |state: FileState| state == FileState::Other && current.registered && !current.installed_by_keykind;
    if !replace && (foreign(current.file64) || foreign(current.file32)) {
        return Err(format!("{} was installed by someone else; replacing it needs confirmation", spec.file));
    }
    let mut targets = vec![(system.arch, system.system32.clone())];
    if let Some(dir) = &system.syswow64 {
        targets.push(("wow64", dir.clone()));
    }
    // Check every source first, so a bad file doesn't leave a half installed driver
    let mut sources = Vec::new();
    for (arch, dir) in &targets {
        let path = source.join(arch).join(spec.file);
        let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let expected = manifest.hash(arch, spec.file).ok_or_else(|| format!("{arch}\\{} is not in drivers.json", spec.file))?;
        if sha256_hex(&data) != expected {
            return Err(format!("{} doesn't match drivers.json; not installing it", path.display()));
        }
        sources.push((dir.join(spec.file), data));
    }
    for (target, data) in &sources {
        replace_file(target, data)?;
    }
    let key = layout_key(spec);
    let registry = &mut system.registry;
    registry.set(&key, "Layout Text", spec.text)?;
    registry.set(&key, "Layout File", spec.file)?;
    registry.set(&key, "Layout Id", &format!("{:04x}", spec.layout_id))?;
    registry.set(&key, "Layout Display Name", &spec.display_name())?;
    registry.set(OWNED_KEY, spec.file, manifest.hash(system.arch, spec.file).unwrap_or_default())?;
    // Recorded under the new name from now on
    forget_old_record(registry.as_mut(), spec.file)
}

/// Removes a driver Keykind installed: the layout's registry key and the files. The caller takes it out of the
/// language list first.
pub fn remove(system: &mut System, spec: &DriverSpec) -> Result<(), String> {
    if !owned(system.registry.as_ref(), spec.file) {
        return Err(format!("{} wasn't installed by Keykind; remove it the way it was installed", spec.file));
    }
    system.registry.delete_key(&layout_key(spec))?;
    let mut dirs = vec![system.system32.clone()];
    dirs.extend(system.syswow64.clone());
    for dir in dirs {
        let path = dir.join(spec.file);
        if path.exists() {
            retire_file(&path)?;
        }
    }
    forget_old_record(system.registry.as_mut(), spec.file)?;
    system.registry.delete_value(OWNED_KEY, spec.file)
}

/// Writes a driver file. Windows keeps layout drivers loaded in every program, so an existing one can't be
/// overwritten, only renamed: it moves aside and is deleted at the next restart.
fn replace_file(target: &Path, data: &[u8]) -> Result<(), String> {
    if target.exists() {
        retire_file(target)?;
    }
    fs::write(target, data).map_err(|e| format!("{}: {e}", target.display()))
}

/// Deletes a file, or if it's in use, renames it and deletes it at the next restart
fn retire_file(path: &Path) -> Result<(), String> {
    if fs::remove_file(path).is_ok() {
        return Ok(());
    }
    let aside = (1..100).map(|i| path.with_extension(format!("dll.old{i}"))).find(|p| !p.exists()).ok_or("too many old driver files")?;
    fs::rename(path, &aside).map_err(|e| format!("{}: {e}", path.display()))?;
    delete_at_restart(&aside);
    Ok(())
}

#[cfg(windows)]
fn delete_at_restart(path: &Path) {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    // SAFETY: plain FFI call; failing only leaves an old file behind
    let _ = unsafe { MoveFileExW(&HSTRING::from(path.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}

#[cfg(not(windows))]
fn delete_at_restart(_path: &Path) {}

/// Status of every driver as JSON for the settings window
pub fn status_json(system: &System, manifest: &Manifest, session: impl Fn(&DriverSpec) -> Session) -> String {
    let all: Vec<_> = DRIVERS.iter().map(|spec| status(system, manifest, spec, session(spec)).to_json()).collect();
    serde_json::json!({ "commit": manifest.commit, "drivers": all }).to_string()
}

/// A registry in memory, for tests
#[cfg(test)]
#[derive(Default)]
pub struct MemoryRegistry(pub HashMap<String, HashMap<String, String>>);

#[cfg(test)]
impl Registry for MemoryRegistry {
    fn get(&self, key: &str, name: &str) -> Option<String> {
        self.0.get(&key.to_ascii_lowercase())?.get(&name.to_ascii_lowercase()).cloned()
    }
    fn set(&mut self, key: &str, name: &str, data: &str) -> Result<(), String> {
        self.0.entry(key.to_ascii_lowercase()).or_default().insert(name.to_ascii_lowercase(), data.to_string());
        Ok(())
    }
    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        if let Some(values) = self.0.get_mut(&key.to_ascii_lowercase()) {
            values.remove(&name.to_ascii_lowercase());
        }
        Ok(())
    }
    fn delete_key(&mut self, key: &str) -> Result<(), String> {
        self.0.remove(&key.to_ascii_lowercase());
        Ok(())
    }
}

// ─── Windows ───────────────────────────────────────────────────────────────────

#[cfg(windows)]
pub use self::windows_system::{add_to_language_list, real_system, remove_from_language_list, session};

#[cfg(windows)]
mod windows_system {
    use std::path::PathBuf;

    use keykind_core::driver::DriverSpec;
    use windows::core::{s, w, BOOL, HSTRING, PCWSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows::Win32::System::SystemInformation::{
        GetNativeSystemInfo, GetSystemDirectoryW, GetSystemWow64DirectoryW, PROCESSOR_ARCHITECTURE_ARM64, SYSTEM_INFO,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL};

    use super::{Registry, Session, System};

    struct HklmRegistry;

    impl Registry for HklmRegistry {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            let mut buffer = [0u16; 512];
            let mut size = (buffer.len() * 2) as u32;
            // SAFETY: the buffer and size match
            let result = unsafe {
                RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
            };
            result.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
        }

        fn set(&mut self, key: &str, name: &str, data: &str) -> Result<(), String> {
            let mut handle = HKEY::default();
            // SAFETY: valid strings and out pointer; the key is closed below
            unsafe {
                RegCreateKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut handle, None)
                    .ok()
                    .map_err(|e| format!("HKLM\\{key}: {e}"))?;
                let wide: Vec<u16> = data.encode_utf16().chain([0]).collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
                let result = RegSetValueExW(handle, &HSTRING::from(name), None, REG_SZ, Some(bytes));
                let _ = RegCloseKey(handle);
                result.ok().map_err(|e| format!("HKLM\\{key}\\{name}: {e}"))
            }
        }

        fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
            let mut handle = HKEY::default();
            // SAFETY: as above
            unsafe {
                if RegCreateKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut handle, None).is_err() {
                    return Ok(());
                }
                let _ = RegDeleteValueW(handle, &HSTRING::from(name));
                let _ = RegCloseKey(handle);
            }
            Ok(())
        }

        fn delete_key(&mut self, key: &str) -> Result<(), String> {
            // SAFETY: plain FFI call; a missing key is fine
            let _ = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(key)) };
            Ok(())
        }
    }

    fn folder(get: unsafe fn(Option<&mut [u16]>) -> u32) -> Option<PathBuf> {
        let mut buffer = [0u16; 260];
        // SAFETY: valid buffer
        let length = unsafe { get(Some(&mut buffer)) } as usize;
        (length > 0 && length < buffer.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
    }

    pub fn real_system() -> Option<System> {
        let mut info = SYSTEM_INFO::default();
        // SAFETY: valid out pointer
        unsafe { GetNativeSystemInfo(&mut info) };
        // SAFETY: reading the union's architecture field, which GetNativeSystemInfo always fills
        let arm64 = unsafe { info.Anonymous.Anonymous.wProcessorArchitecture } == PROCESSOR_ARCHITECTURE_ARM64;
        Some(System {
            system32: folder(|b| unsafe { GetSystemDirectoryW(b) })?,
            syswow64: folder(|b| unsafe { GetSystemWow64DirectoryW(b) }),
            arch: if arm64 { "arm64" } else { "x64" },
            registry: Box::new(HklmRegistry),
        })
    }

    /// Is the layout in the user's language list, and is it the current input language?
    /// Is the layout in the user's language list, and is it the input language of the window in front? The list is
    /// read from the user's saved settings (HKCU\Keyboard Layout\Preload, with Substitutes for custom layouts): a
    /// layout added a moment ago is only loaded into the session at the next sign-in.
    pub fn session(spec: &DriverSpec) -> Session {
        let wanted = spec.hkl() as usize;
        let mut layouts = [HKL::default(); 64];
        // SAFETY: valid buffer
        let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) } as usize;
        let loaded = layouts[..count.min(64)].iter().any(|hkl| hkl.0 as usize == wanted);
        let saved = (1..=64).map_while(|i| user_value(r"Keyboard Layout\Preload", &i.to_string())).any(|id| {
            id.eq_ignore_ascii_case(spec.klid) || user_value(r"Keyboard Layout\Substitutes", &id).is_some_and(|klid| klid.eq_ignore_ascii_case(spec.klid))
        });
        let active = crate::detect::foreground_input_locale().is_some_and(|hkl| hkl.0 as usize == wanted);
        Session { in_list: loaded || saved, active }
    }

    /// A string value below HKCU
    fn user_value(key: &str, name: &str) -> Option<String> {
        let mut buffer = [0u16; 64];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: the buffer and size match
        let result = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
        };
        result.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
    }

    type InstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;

    /// InstallLayoutOrTip from input.dll (documented, but only exported, not in an import library)
    fn layout_or_tip(spec: &DriverSpec, flags: u32) -> Result<(), String> {
        // SAFETY: loading a system DLL from System32 and calling a function with its documented signature
        unsafe {
            let dll = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|e| format!("input.dll: {e}"))?;
            let function = GetProcAddress(dll, s!("InstallLayoutOrTip")).ok_or("InstallLayoutOrTip not found")?;
            let function: InstallLayoutOrTip = std::mem::transmute(function);
            let tip = HSTRING::from(spec.input_tip());
            function(PCWSTR(tip.as_ptr()), flags).ok().map_err(|e| format!("InstallLayoutOrTip: {e}"))
        }
    }

    /// Adds the layout to the user's language list (no administrator rights needed)
    pub fn add_to_language_list(spec: &DriverSpec) -> Result<(), String> {
        layout_or_tip(spec, 0)
    }

    /// ILOT_UNINSTALL
    pub fn remove_from_language_list(spec: &DriverSpec) -> Result<(), String> {
        layout_or_tip(spec, 0x0000_0001)
    }
}

// ─── Command line ──────────────────────────────────────────────────────────────

/// `keykind.exe --driver status | install <file> [--replace] | remove <file> | add <file>`, optionally with
/// `--out <path>`. Prints JSON (or writes it to the path, since an elevated process can't hand back its output): the
/// status, or `{"ok": true}` / `{"error": "..."}`. Installing and removing need administrator rights; the settings
/// window starts them elevated.
#[cfg(windows)]
pub fn cli(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;

    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let emit = |json: String| match &out {
        Some(path) => {
            let _ = fs::write(path, json);
        }
        None => println!("{json}"),
    };
    let fail = |message: String| {
        emit(serde_json::json!({ "error": message }).to_string());
        ExitCode::FAILURE
    };
    let Some(mut system) = real_system() else { return fail("system folders not found".into()) };
    let drivers = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("drivers"))).unwrap_or_default();
    // Without shipped drivers, everything present counts as someone else's
    let manifest = fs::read_to_string(drivers.join("drivers.json"))
        .ok()
        .and_then(|json| Manifest::parse(&json).ok())
        .unwrap_or(Manifest { source: String::new(), commit: String::new(), files: Vec::new() });
    let command = args.first().map(String::as_str).unwrap_or("status");
    if command == "status" {
        emit(status_json(&system, &manifest, session));
        return ExitCode::SUCCESS;
    }
    let Some(spec) = args.get(1).and_then(|file| DriverSpec::by_file(file)) else {
        return fail(format!("unknown driver {:?}", args.get(1)));
    };
    let elevated = crate::elevation::is_process_elevated();
    let result = match command {
        "add" => add_to_language_list(spec),
        "install" if elevated => install(&mut system, &drivers, &manifest, spec, args.iter().any(|a| a == "--replace")).map(|()| {
            // Selectable right away; failing here only means the user adds it in the settings
            let _ = add_to_language_list(spec);
        }),
        "remove" if elevated => {
            let _ = remove_from_language_list(spec);
            remove(&mut system, spec)
        }
        "install" | "remove" => Err("needs administrator rights".into()),
        other => Err(format!("unknown command {other}")),
    };
    match result {
        Ok(()) => {
            emit(serde_json::json!({ "ok": true }).to_string());
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keykind-driver-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Keykind's drivers folder with one driver, and its manifest
    fn shipped(root: &Path, file: &str) -> Manifest {
        let mut files = Vec::new();
        for arch in ["x64", "wow64"] {
            fs::create_dir_all(root.join(arch)).unwrap();
            let data = format!("{arch} build of {file}");
            fs::write(root.join(arch).join(file), &data).unwrap();
            files.push(keykind_core::driver::ManifestFile { arch: arch.into(), file: file.into(), sha256: sha256_hex(data.as_bytes()) });
        }
        Manifest { source: "test".into(), commit: "cf36e07".into(), files }
    }

    fn system(root: &Path) -> System {
        fs::create_dir_all(root.join("System32")).unwrap();
        fs::create_dir_all(root.join("SysWOW64")).unwrap();
        System { system32: root.join("System32"), syswow64: Some(root.join("SysWOW64")), arch: "x64", registry: Box::<MemoryRegistry>::default() }
    }

    #[test]
    fn install_check_and_remove() {
        let root = temp("cycle");
        let manifest = shipped(&root.join("drivers"), "kbdneo2.dll");
        let mut sys = system(&root);
        let neo = DriverSpec::by_file("kbdneo2.dll").unwrap();

        let before = status(&sys, &manifest, neo, Session::default());
        assert_eq!((before.file64, before.file32, before.registered, before.installed_by_keykind), (FileState::Missing, FileState::Missing, false, false));

        install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap();
        let after = status(&sys, &manifest, neo, Session { in_list: true, active: false });
        assert_eq!((after.file64, after.file32, after.registered, after.installed_by_keykind, after.in_list), (FileState::Ours, FileState::Ours, true, true, true));
        assert_eq!(sys.registry.get(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\b0000407", "Layout Id").as_deref(), Some("00c0"));

        // Installing again (an update) replaces the files in place
        install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap();

        remove(&mut sys, neo).unwrap();
        let removed = status(&sys, &manifest, neo, Session::default());
        assert_eq!((removed.file64, removed.file32, removed.registered, removed.installed_by_keykind), (FileState::Missing, FileState::Missing, false, false));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn drivers_installed_by_reneo_are_ours() {
        let root = temp("old-name");
        let manifest = shipped(&root.join("drivers"), "kbdneo2.dll");
        let mut sys = system(&root);
        let neo = DriverSpec::by_file("kbdneo2.dll").unwrap();
        install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap();
        // As ReNeo recorded it
        let hash = sys.registry.get(OWNED_KEY, "kbdneo2.dll").unwrap();
        sys.registry.delete_value(OWNED_KEY, "kbdneo2.dll").unwrap();
        sys.registry.set(OLD_OWNED_KEY, "kbdneo2.dll", &hash).unwrap();
        assert!(status(&sys, &manifest, neo, Session::default()).installed_by_keykind);

        // An update moves the record to Keykind's key
        install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap();
        assert!(sys.registry.get(OLD_OWNED_KEY, "kbdneo2.dll").is_none() && sys.registry.get(OWNED_KEY, "kbdneo2.dll").is_some());

        // Removing works with the old record alone too, and clears it
        sys.registry.delete_value(OWNED_KEY, "kbdneo2.dll").unwrap();
        sys.registry.set(OLD_OWNED_KEY, "kbdneo2.dll", &hash).unwrap();
        remove(&mut sys, neo).unwrap();
        assert!(sys.registry.get(OLD_OWNED_KEY, "kbdneo2.dll").is_none());
        assert!(!status(&sys, &manifest, neo, Session::default()).installed_by_keykind);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn someone_elses_driver_is_left_alone() {
        let root = temp("foreign");
        let manifest = shipped(&root.join("drivers"), "kbdneo2.dll");
        let mut sys = system(&root);
        let neo = DriverSpec::by_file("kbdneo2.dll").unwrap();
        fs::write(root.join("System32").join("kbdneo2.dll"), "installed by hand").unwrap();
        sys.registry.set(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\b0000407", "Layout File", "kbdneo2.dll").unwrap();

        let found = status(&sys, &manifest, neo, Session::default());
        assert_eq!((found.file64, found.registered, found.installed_by_keykind), (FileState::Other, true, false));
        assert!(install(&mut sys, &root.join("drivers"), &manifest, neo, false).is_err());
        assert!(remove(&mut sys, neo).is_err());
        assert_eq!(fs::read_to_string(root.join("System32").join("kbdneo2.dll")).unwrap(), "installed by hand");

        // Replacing needs the user's explicit yes
        install(&mut sys, &root.join("drivers"), &manifest, neo, true).unwrap();
        assert_eq!(status(&sys, &manifest, neo, Session::default()).file64, FileState::Ours);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn leftovers_of_a_removal_by_hand_are_replaced() {
        let root = temp("leftover");
        let manifest = shipped(&root.join("drivers"), "kbdneo2.dll");
        let mut sys = system(&root);
        let neo = DriverSpec::by_file("kbdneo2.dll").unwrap();
        // Files from an old install, registry key already gone
        fs::write(root.join("System32").join("kbdneo2.dll"), "2024 build").unwrap();
        fs::write(root.join("SysWOW64").join("kbdneo2.dll"), "2024 build").unwrap();
        let found = status(&sys, &manifest, neo, Session::default());
        assert_eq!((found.file64, found.registered, found.installed()), (FileState::Other, false, true));
        install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap();
        assert_eq!(status(&sys, &manifest, neo, Session::default()).file64, FileState::Ours);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn tampered_files_are_refused() {
        let root = temp("tampered");
        let manifest = shipped(&root.join("drivers"), "kbdneo2.dll");
        let mut sys = system(&root);
        let neo = DriverSpec::by_file("kbdneo2.dll").unwrap();
        fs::write(root.join("drivers").join("wow64").join("kbdneo2.dll"), "changed").unwrap();
        let error = install(&mut sys, &root.join("drivers"), &manifest, neo, false).unwrap_err();
        assert!(error.contains("doesn't match"), "{error}");
        // Nothing was written, not even the file that was fine
        assert!(!root.join("System32").join("kbdneo2.dll").exists());
        assert!(sys.registry.get(OWNED_KEY, "kbdneo2.dll").is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn real_driver_files_match_their_manifest() {
        // The drivers built by scripts/build-drivers.ps1, if present: the core's SHA-256 agrees with PowerShell's
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/drivers");
        let Ok(json) = fs::read_to_string(dir.join("drivers.json")) else { return };
        let manifest = Manifest::parse(&json).unwrap();
        for file in &manifest.files {
            let data = fs::read(dir.join(&file.arch).join(&file.file)).unwrap();
            assert_eq!(sha256_hex(&data), file.sha256, "{}\\{}", file.arch, file.file);
        }
    }
}
