//! Keykind for Windows.
//!
//! Startup, ported from `run` (source/app.d): load settings and data files, set up the log, warn about an
//! unprotected installation, then run the tray (UI thread) and the hook thread.

// Release builds have no console, like the D version
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
#[macro_use]
mod logging;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod detect;
#[cfg(windows)]
mod driver;
#[cfg(windows)]
mod elevation;
#[cfg(windows)]
mod flyout;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod inject;
#[cfg(windows)]
mod install;
#[cfg(all(windows, debug_assertions))]
mod memory_report;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod osk;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod setup;
// The keyboard identification spike (reneo-docs keyboards/SPEC.md)
#[cfg(windows)]
mod spike;
// Windows layout files as data, for "Lesen als" on the keyboards page (which uses it next)
#[cfg(windows)]
#[allow(dead_code)]
mod kbd_file;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod toast;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod update;

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Keykind only runs on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    startup::harden_dll_loading();
    // Checking and installing the native layout drivers, for the settings window (no tray, no hook)
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--driver") {
        return driver::cli(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("--update") {
        return update::cli(&args[1..]);
    }
    // Measures whether keystrokes can be traced to their keyboard; watches only, records no typed text
    if args.first().map(String::as_str) == Some("--keyboard-spike") {
        return spike::cli(&args);
    }
    // Development builds can show the on-screen keyboard alone, without the keyboard hook, to look at the design. The
    // previews and the memory report return here, before the single-instance mutex and the hook in startup::run.
    #[cfg(debug_assertions)]
    if let Some(position) = args.iter().position(|arg| arg == "--osk-preview") {
        // Options in any order: the layer, the layer the cross-fades go to, `hardware` or `software`, and the words
        // in osk_preview
        let mut layers = args[position + 1..].iter().filter_map(|arg| arg.parse().ok());
        let layer = layers.next().unwrap_or(1);
        let next = layers.next();
        return match startup::osk_preview(layer, next) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Keykind: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // Memory after each startup step, without the keyboard hook
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--memory-report") {
        return match startup::memory_report() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Keykind: {e}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--flyout-preview") {
        return match startup::flyout_preview() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Keykind: {e}");
                ExitCode::FAILURE
            }
        };
    }
    match startup::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            debug_log!("Keykind: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod startup {
    use std::error::Error;
    use std::path::{Path, PathBuf};

    use keykind_core::config::Config;
    use keykind_core::localization::{text, Language, Text};
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONWARNING};

    use crate::app::{self, message_box};
    use crate::{elevation, logging, setup};

    /// Protection against DLL planting (a malicious DLL next to keykind.exe, e.g. in a Downloads folder). Static imports
    /// are resolved before main, and they are all KnownDLLs, which Windows always loads from System32. Everything that
    /// is loaded later is only looked up in System32.
    pub fn harden_dll_loading() {
        // SAFETY: plain FFI call
        if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
            debug_log!("Could not restrict the DLL search path!");
        }
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        debug_log!("Starting Keykind");
        let has = |option: &str| std::env::args().skip(1).any(|arg| arg == option);
        // The installer's task and Run value start Keykind like this for every account; each decides for itself. The
        // setup starts it through the same task with --now, which always runs. Before anything is loaded or written.
        let at_sign_in = has("--at-sign-in") && !has("--now");
        if at_sign_in {
            let dir = data_dir()?;
            let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
            if !keykind_core::config::starts_at_sign_in(&dir, appdata.as_deref(), &crate::install::read(&dir)) {
                debug_log!("Not starting: Keykind is off at sign-in for this account");
                return Ok(());
            }
        }
        // Two running copies would both remap every key, each with its own idea of which modifiers are held: layers
        // switch on their own and Capslock toggles. The handle is kept until the process ends.
        let Some(_instance) = single_instance(windows::core::w!("Local\\Keykind-single-instance")) else {
            if at_sign_in {
                debug_log!("Keykind is already running");
                return Ok(());
            }
            // Started again, e.g. from the Start menu: open the settings instead of doing nothing
            debug_log!("Keykind is already running, opening the settings");
            if let Some(settings) = std::env::current_exe().ok().map(|exe| exe.with_file_name("keykind-settings.exe")).filter(|s| s.is_file()) {
                let _ = std::process::Command::new(settings).spawn();
            }
            return Ok(());
        };
        // ReNeo 2.0, Keykind under its old name, would remap every key a second time just the same
        if is_running(windows::core::w!("Local\\ReNeo-single-instance")) {
            debug_log!("ReNeo is still running");
            let language = setup::load(&data_dir()?).map_or(Language::default(), |setup| setup.config.language);
            message_box(&text(language, Text::ReneoStillRunning, &[]), "Keykind", MB_ICONWARNING);
            return Ok(());
        }
        let dir = data_dir()?;
        let setup = match setup::load(&dir) {
            Ok(setup) => setup,
            Err(e) => {
                // The settings might not be readable, so the language isn't known
                let language = Language::default();
                message_box(&text(language, Text::ErrorOccurredWhileStarting, &[&e]), &text(language, Text::ErrorWhileInitializing, &[]), MB_ICONERROR);
                return Err(e.into());
            }
        };
        let log_dir = set_up_log_file(&setup.config, &dir);
        warn_about_unprotected_installation(&setup.config, &dir);
        app::run(dir, setup, log_dir)
    }

    /// A mutex for the session, `None` if another Keykind holds it. An elevated Keykind's mutex can't even be opened
    /// without administrator rights (access denied), which counts as running too.
    fn single_instance(name: windows::core::PCWSTR) -> Option<windows::Win32::Foundation::HANDLE> {
        use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        // SAFETY: plain FFI calls with a valid name
        unsafe {
            match CreateMutexW(None, false, name) {
                Ok(handle) if GetLastError() != ERROR_ALREADY_EXISTS => Some(handle),
                Ok(_) => None,
                Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => None,
                // Something else went wrong: better run than not start at all
                Err(_) => Some(windows::Win32::Foundation::HANDLE::default()),
            }
        }
    }

    /// Whether another process holds the session mutex `name`, without creating it. Access denied (the holder runs
    /// elevated) counts as running.
    fn is_running(name: windows::core::PCWSTR) -> bool {
        use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
        use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
        // SAFETY: plain FFI calls with a valid name; the handle is closed right away
        unsafe {
            match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) {
                Ok(handle) => {
                    let _ = CloseHandle(handle);
                    true
                }
                Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
            }
        }
    }

    /// Shows the on-screen keyboard for about 10 seconds with the configured layout on the given layer, drawn by the
    /// configured renderer unless `hardware` or `software` is given: it fades in, cross-fades to `next` (default: layer
    /// 2, or 1 from layer 2) and back, first light, then dark, and fades out. Prints how long its frames took. No hook.
    #[cfg(debug_assertions)]
    pub fn osk_preview(layer: usize, next: Option<usize>) -> Result<(), Box<dyn Error>> {
        use keykind_core::config::AppearanceSetting;
        use std::time::Instant;
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, SetTimer, MSG, WM_TIMER};

        crate::app::init_com();
        let setup = setup::load(&data_dir()?)?;
        crate::paint::use_configured_renderer(setup.config.renderer);
        // "press" shows u, i and a held down, "mirror" one-handed mode with the mirror key held, "ortho" the
        // ortholinear grid
        let option = |name: &str| std::env::args().any(|arg| arg == name);
        let mut osk_setup = crate::osk::OskSetup {
            layouts: setup.engine.shared_layouts(),
            options: keykind_core::osk::OskOptions { ortholinear: setup.config.osk.options.ortholinear || option("ortho"), ..setup.config.osk.options.clone() },
            appearance: AppearanceSetting::Light,
            language: setup.config.language,
            mirror_key: setup.config.mirror_key,
            mirror_map: std::sync::Arc::new(setup.config.mirror_map.clone()),
            // The preview never moves the real keyboard's remembered place; "place" uses a file in the temp folder
            window_file: option("place").then(|| std::env::temp_dir().join("keykind-osk-preview-window.json")),
            // "faded" shows the window at 60 % opacity
            opacity: if option("faded") { 0.6 } else { setup.config.osk.opacity },
            evade_hotkey: "M3+F2".to_string(),
        };
        let mut pressed = keykind_core::osk::PressedKeys::default();
        if option("press") {
            for code in [0x1E, 0x1F, 0x20] {
                pressed.set(keykind_core::keys::Scancode::new(code, false), true);
            }
        }
        let state = crate::osk::OskState {
            layout: setup.hook.standalone_layout,
            layer,
            capslock: false,
            mod4_lock: layer == 4,
            pressed,
            one_handed: option("mirror"),
            mirroring: option("mirror"),
        };
        let next = next.unwrap_or(if layer == 2 { 1 } else { 2 });
        let at_layer = |layer: usize| crate::osk::OskState { layer, mod4_lock: layer == 4, ..state };
        eprintln!("{:?} renderer", crate::paint::renderer());
        let (cpu, started) = (crate::memory_report::process_cpu(), Instant::now());
        crate::osk::toggle(&osk_setup, state);
        crate::osk::debug_set_opacity(0.0);
        // "interactive": typing by tapping, the keys it would send are printed instead
        if option("interactive") {
            crate::osk::set_key_sink(|scan, down| eprintln!("key {scan} {}", if down { "down" } else { "up" }));
            crate::osk::debug_set_interactive(true);
        }
        let report = |name: &str| {
            let (frames, total, longest) = crate::osk::debug_take_paint_stats();
            let average = if frames == 0 { 0.0 } else { total.as_secs_f64() * 1000.0 / f64::from(frames) };
            eprintln!("{name}: {frames} frames, {average:.1} ms on average, longest {:.1} ms", longest.as_secs_f64() * 1000.0);
        };
        let opacity = osk_setup.opacity;
        // What happens when, in seconds; the window fades in and out over FADE
        const FADE: f32 = 0.3;
        const END: f32 = 10.0;
        let mut steps: Vec<(f32, Box<dyn FnMut()>)> = vec![
            (2.0, Box::new(|| crate::osk::update(at_layer(next)))),
            (3.5, Box::new(|| crate::osk::update(at_layer(layer)))),
            (5.0, Box::new(|| {
                report("light");
                osk_setup.appearance = AppearanceSetting::Dark;
                crate::osk::set_setup(&osk_setup);
                // set_setup restores the configured opacity
                crate::osk::debug_set_opacity(osk_setup.opacity);
            })),
            (6.5, Box::new(|| crate::osk::update(at_layer(next)))),
            (8.0, Box::new(|| crate::osk::update(at_layer(layer)))),
            (END - FADE, Box::new(|| report("dark"))),
        ];
        steps.reverse();
        let mut msg = MSG::default();
        // SAFETY: a thread timer and a standard message loop
        unsafe {
            // About 60 times a second, for the fade in and out
            let tick = SetTimer(None, 0, 15, None);
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_TIMER && msg.hwnd.is_invalid() && msg.wParam.0 == tick {
                    let t = started.elapsed().as_secs_f32();
                    if t >= END {
                        break;
                    }
                    if !(FADE..=END - FADE).contains(&t) {
                        crate::osk::debug_set_opacity(opacity * (t.min(END - t) / FADE).clamp(0.0, 1.0));
                    } else if t < FADE + 0.05 {
                        crate::osk::debug_set_opacity(opacity);
                    }
                    while steps.last().is_some_and(|(at, _)| t >= *at) {
                        if let Some((_, mut step)) = steps.pop() {
                            step();
                        }
                    }
                    continue;
                }
                DispatchMessageW(&msg);
            }
        }
        let (cpu, wall) = (crate::memory_report::process_cpu() - cpu, started.elapsed());
        eprintln!("processor time {} ms in {:.1} s ({:.1} %)", cpu.as_millis(), wall.as_secs_f32(), 100.0 * cpu.as_secs_f32() / wall.as_secs_f32().max(0.001));
        Ok(())
    }

    /// Shows the tray flyout for 6 seconds with sample data, sliding in and out, anchored at the bottom centre of the
    /// screen. Options: `hardware` or `software`, `light` or `dark`, and the words below. No hook.
    #[cfg(debug_assertions)]
    pub fn flyout_preview() -> Result<(), Box<dyn Error>> {
        use windows::core::w;
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, RegisterClassW, SetTimer, TranslateMessage,
            MSG, SM_CXSCREEN, SM_CYSCREEN, WINDOW_EX_STYLE, WM_TIMER, WNDCLASSW, WS_POPUP,
        };

        crate::app::init_com();
        let setup = setup::load(&data_dir()?)?;
        // "hardware" or "software" overrides the configured renderer
        crate::paint::use_configured_renderer(setup.config.renderer);
        eprintln!("{:?} renderer", crate::paint::renderer());
        let layouts: Vec<(String, keykind_core::layout::LayoutGroup)> = setup.engine.layouts().iter().map(|layout| (layout.name.clone(), layout.group())).collect();
        // "paused" shows the paused state, "list" the layout list page, "update" the update banner
        let option = |name: &str| std::env::args().any(|arg| arg == name);
        let data = preview_flyout_data(&setup.config, layouts, setup.hook.standalone_layout, option);
        // "accent=#RRGGBB" simulates another Windows accent colour; without it the real one is used
        let accent = std::env::args().find_map(|arg| arg.strip_prefix("accent=").map(|hex| hex.trim_start_matches('#').to_string()));
        if let Some(hex) = accent {
            match u32::from_str_radix(&hex, 16) {
                Ok(rgb) if hex.len() == 6 => crate::flyout::debug_set_accent(keykind_core::osk::Rgba::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)),
                _ => eprintln!("accent=#RRGGBB expected, got {hex}"),
            }
        }
        // SAFETY: a hidden owner window, a thread timer and a standard message loop
        unsafe {
            unsafe extern "system" fn owner_proc(hwnd: windows::Win32::Foundation::HWND, msg: u32, wparam: windows::Win32::Foundation::WPARAM, lparam: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
                // SAFETY: passes the unchanged arguments on
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            let class = WNDCLASSW { lpfnWndProc: Some(owner_proc), lpszClassName: w!("KeykindPreviewOwner"), ..Default::default() };
            RegisterClassW(&class);
            let owner = CreateWindowExW(WINDOW_EX_STYLE(0), w!("KeykindPreviewOwner"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
            let anchor = POINT { x: GetSystemMetrics(SM_CXSCREEN) / 2, y: GetSystemMetrics(SM_CYSCREEN) - 20 };
            crate::flyout::set_pinned(true);
            // "cold" skips the preparation Keykind does at startup, to compare the time until the flyout is drawn
            if !option("cold") {
                crate::flyout::prepare(owner, data.clone());
            }
            let start = std::time::Instant::now();
            crate::flyout::toggle(owner, anchor, data);
            eprintln!("drawn and shown after {} ms", start.elapsed().as_millis());
            if option("list") {
                crate::flyout::debug_open_layouts();
            }
            // "search=cole" types into the layout list's search field
            if let Some(query) = std::env::args().find_map(|arg| arg.strip_prefix("search=").map(str::to_string)) {
                crate::flyout::debug_open_layouts();
                crate::flyout::debug_search(&query);
            }
            // It slides open, closes after 6 s the way a click elsewhere closes it, and the preview ends after that
            let end = SetTimer(None, 0, 7_000, None);
            let close = SetTimer(None, 0, 6_000, None);
            let report = SetTimer(None, 0, 3_000, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_TIMER && msg.hwnd.is_invalid() {
                    if msg.wParam.0 == report {
                        eprintln!("after 3 s: {}", crate::flyout::debug_state());
                        continue;
                    }
                    if msg.wParam.0 == close {
                        crate::flyout::debug_hide();
                        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(None, close);
                        continue;
                    }
                    if msg.wParam.0 == end {
                        break;
                    }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    /// Sample flyout content for the previews
    #[cfg(debug_assertions)]
    pub fn preview_flyout_data(config: &Config, layouts: Vec<(String, keykind_core::layout::LayoutGroup)>, selected_layout: Option<usize>, option: impl Fn(&str) -> bool) -> crate::flyout::FlyoutData {
        let language = config.language;
        crate::flyout::FlyoutData {
            language,
            dark: if option("dark") || option("light") { option("dark") } else { !crate::osk::system_is_light() },
            enabled: !option("paused"),
            activation_hotkey: config.hotkeys.toggle_activation.map(|h| h.label(language)).unwrap_or_else(|| "Shift+Pause".to_string()),
            osk_hotkey: "M3+F1".to_string(),
            one_handed_hotkey: "M3+F10".to_string(),
            layout: selected_layout.and_then(|i| layouts.get(i)).map_or_else(|| "Neo".to_string(), |(name, _)| name.clone()),
            notice: option("paused").then(|| text(language, Text::TrayPaused, &[])),
            selected_layout,
            layouts,
            osk_visible: true,
            one_handed: false,
            layer: 1,
            mod4_lock: false,
            update: option("update").then(|| "2.0.1".to_string()),
        }
    }

    /// See [`crate::memory_report`]
    #[cfg(debug_assertions)]
    pub fn memory_report() -> Result<(), Box<dyn Error>> {
        crate::memory_report::run(&data_dir()?)
    }

    /// Log files are kept in `%LOCALAPPDATA%\Keykind\logs` and deleted after the retention period. The debug version
    /// asks before it writes anything.
    fn set_up_log_file(config: &Config, data_dir: &Path) -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(|| data_dir.to_path_buf(), PathBuf::from);
        let log_dir = base.join(keykind_core::config::APP_DIR).join("logs");

        #[cfg(feature = "file-log")]
        {
            use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_YESNO};
            let language = config.language;
            let consent = text(language, Text::LogConsent, &[&log_dir.display(), &config.debug_log_retention_days]);
            let answer = message_box(&consent, &text(language, Text::LogConsentTitle, &[]), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2);
            logging::start_file_logging(answer == IDYES.0, &log_dir, config.debug_log_retention_days);
            if logging::file_logging_active() {
                debug_log!("Writing log: {}", logging::current_log_path().unwrap_or_default().display());
            }
        }
        #[cfg(not(feature = "file-log"))]
        logging::delete_old_log_files(&log_dir, config.debug_log_retention_days, std::time::SystemTime::now());
        log_dir
    }

    fn warn_about_unprotected_installation(config: &Config, data_dir: &Path) {
        if !config.warn_unprotected_installation {
            return;
        }
        if let Some(path) = elevation::find_unprotected_program_file(data_dir) {
            let language = config.language;
            message_box(
                &text(language, Text::WarningUnprotectedInstallation, &[&path.display()]),
                &text(language, Text::WarningSecurity, &[]),
                MB_ICONWARNING,
            );
        }
    }

    /// Data files next to the executable, else in the working directory (the repository root for `cargo run`)
    fn data_dir() -> Result<PathBuf, Box<dyn Error>> {
        let exe_dir = std::env::current_exe()?.parent().map(Path::to_path_buf);
        let candidates = exe_dir.into_iter().chain(std::env::current_dir().ok());
        candidates
            .into_iter()
            .find(|dir| dir.join("layouts.json").is_file())
            .ok_or_else(|| "layouts.json not found next to the executable or in the working directory".into())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_second_instance_is_turned_away() {
            // Not Keykind's own name, so the test also passes while Keykind runs
            let name = windows::core::w!("Local\\Keykind-single-instance-test");
            let first = super::single_instance(name);
            assert!(first.is_some());
            assert!(super::single_instance(name).is_none());
        }

        #[test]
        fn a_running_old_reneo_is_seen() {
            let name = windows::core::w!("Local\\Keykind-old-name-test");
            assert!(!super::is_running(name));
            let _held = super::single_instance(name);
            assert!(super::is_running(name));
        }
    }
}
