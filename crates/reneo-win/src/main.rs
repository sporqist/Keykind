//! ReNeo for Windows.
//!
//! Until port/07 brings the tray, this is a console harness for the hook thread: it loads the settings and data
//! files like the real program, then prints what the hook tells the UI. It only installs the keyboard hook when
//! started with `--dev-hook`, so a stray start can't take over the keyboard.

#[cfg(windows)]
#[macro_use]
mod logging;

#[cfg(windows)]
mod detect;
#[cfg(windows)]
mod elevation;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod inject;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod setup;

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("ReNeo only runs on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    harness::harden_dll_loading();
    if !std::env::args().any(|arg| arg == "--dev-hook") {
        eprintln!("reneo (Rust port) is not usable yet, see docs/plans/rust-port.md.");
        eprintln!("Start with --dev-hook to remap the keyboard with your settings (quit with Ctrl+C).");
        return ExitCode::FAILURE;
    }
    match harness::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ReNeo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod harness {
    use std::error::Error;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    use reneo_core::config::Config;
    use reneo_core::localization::{text, Language, Text};
    use windows::core::{w, BOOL, HSTRING};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MessageBoxW, PostThreadMessageW, RegisterClassW,
        HWND_MESSAGE, MB_ICONERROR, MB_ICONWARNING, MB_OK, MESSAGEBOX_STYLE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_QUIT, WNDCLASSW,
    };

    use crate::hook::{HookSetup, HookThread, UiNotice, WM_HOOK_NOTICE};
    use crate::{elevation, logging, setup};

    static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

    /// Protection against DLL planting (a malicious DLL next to reneo.exe, e.g. in a Downloads folder). Static imports
    /// are resolved before main, and they are all KnownDLLs, which Windows always loads from System32. Everything that
    /// is loaded later is only looked up in System32.
    pub fn harden_dll_loading() {
        // SAFETY: plain FFI call
        if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
            debug_log!("Could not restrict the DLL search path!");
        }
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        debug_log!("Starting ReNeo");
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
        set_up_log_file(&setup.config, &dir);
        warn_about_unprotected_installation(&setup.config, &dir);

        let setup_config_file = setup.config_dir.join("config.json");
        let names: Vec<String> = setup.engine.layouts().iter().map(|layout| layout.name.clone()).collect();

        // SAFETY: plain FFI calls; the window procedure is a valid function
        let notify = unsafe {
            MAIN_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: w!("ReNeoHarness"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("ReNeoHarness"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
            SetConsoleCtrlHandler(Some(on_ctrl_c), true)?;
            hwnd
        };

        let hook = HookThread::spawn(HookSetup { engine: setup.engine, config: setup.hook, notify: Some(notify.0 as isize) })?;
        eprintln!("Settings: {}", setup_config_file.display());
        eprintln!("Remapping, quit with Ctrl+C");

        let mut msg = MSG::default();
        // SAFETY: standard message loop
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.message == WM_HOOK_NOTICE {
                // Only states, never typed text
                let status = &hook.status;
                let layout = status.layout().map_or("none", |i| names[i].as_str());
                eprintln!(
                    "{:?}: enabled {}, bypassed {}, blacklisted {}, layout {layout}, standalone {}, layer {}, capslock {}, mod4 lock {}, one-handed {}",
                    UiNotice::from_wparam(msg.wParam),
                    status.enabled.load(Ordering::Relaxed),
                    status.bypassed.load(Ordering::Relaxed),
                    status.blacklisted.load(Ordering::Relaxed),
                    status.standalone.load(Ordering::Relaxed),
                    status.osk_layer.load(Ordering::Relaxed),
                    status.capslock.load(Ordering::Relaxed),
                    status.mod4_lock.load(Ordering::Relaxed),
                    status.one_handed.load(Ordering::Relaxed),
                );
            } else {
                // SAFETY: dispatching a message from our own queue
                unsafe { DispatchMessageW(&msg) };
            }
        }
        hook.quit();
        Ok(())
    }

    /// Log files are kept in `%LOCALAPPDATA%\ReNeo\logs` and deleted after the retention period. The debug version
    /// asks before it writes anything.
    fn set_up_log_file(config: &Config, data_dir: &Path) {
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(|| data_dir.to_path_buf(), PathBuf::from);
        let log_dir = base.join("ReNeo").join("logs");

        #[cfg(feature = "file-log")]
        {
            use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_YESNO};
            let language = config.language;
            let consent = text(language, Text::LogConsent, &[&log_dir.display(), &config.debug_log_retention_days]);
            let answer = message_box(&consent, &text(language, Text::LogConsentTitle, &[]), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2);
            logging::start_file_logging(answer == IDYES.0, &log_dir, config.debug_log_retention_days);
            if logging::file_logging_active() {
                eprintln!("Writing log: {}", logging::current_log_path().unwrap_or_default().display());
            }
        }
        #[cfg(not(feature = "file-log"))]
        logging::delete_old_log_files(&log_dir, config.debug_log_retention_days, std::time::SystemTime::now());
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

    /// Shows a message box, returns the button that was clicked
    fn message_box(message: &str, title: &str, style: MESSAGEBOX_STYLE) -> i32 {
        // SAFETY: plain FFI call with valid strings
        unsafe { MessageBoxW(None, &HSTRING::from(message), &HSTRING::from(title), MB_OK | style) }.0
    }

    unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: passes the unchanged arguments on
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    unsafe extern "system" fn on_ctrl_c(_: u32) -> BOOL {
        // SAFETY: plain FFI call; the main thread has a message queue
        let _ = unsafe { PostThreadMessageW(MAIN_THREAD.load(Ordering::Relaxed), WM_QUIT, WPARAM(0), LPARAM(0)) };
        true.into()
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
}
