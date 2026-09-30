//! ReNeo for Windows.
//!
//! Until port/07 brings the tray, this is a console harness for the hook thread: it loads the data files, remaps
//! with the defaults of config.default.json and prints what the hook tells the UI. It only installs the keyboard
//! hook when started with `--dev-hook`, so a stray start can't take over the keyboard.

#[cfg(windows)]
mod detect;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod inject;
#[cfg(windows)]
mod native;

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("ReNeo only runs on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    if !std::env::args().any(|arg| arg == "--dev-hook") {
        eprintln!("reneo (Rust port) is not usable yet, see docs/plans/rust-port.md.");
        eprintln!("Start with --dev-hook to remap the keyboard with the default settings (quit with Ctrl+C).");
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

    use reneo_core::compose::Compose;
    use reneo_core::engine::{Engine, EngineConfig};
    use reneo_core::keysym::Keysyms;
    use reneo_core::layout::parse_layouts;
    use windows::core::{w, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostThreadMessageW, RegisterClassW, HWND_MESSAGE,
        MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_QUIT, WNDCLASSW,
    };

    use crate::hook::{HookConfig, HookSetup, HookThread, UiNotice, WM_HOOK_NOTICE};

    static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

    pub fn run() -> Result<(), Box<dyn Error>> {
        let dir = data_dir()?;
        let keysyms = Keysyms::parse(&std::fs::read_to_string(dir.join("keysymdef.h"))?);
        let layouts = parse_layouts(&std::fs::read_to_string(dir.join("layouts.json"))?, &keysyms)?;
        let compose = Compose::load(&dir.join("compose"), &keysyms)?;
        // The defaults of config.default.json, until port/06 reads config.json
        let config = HookConfig {
            standalone_mode: true,
            standalone_layout: layouts.iter().position(|layout| layout.name == "Neo"),
            auto_numlock: true,
        };
        let names: Vec<String> = layouts.iter().map(|layout| layout.name.clone()).collect();
        let engine = Engine::new(layouts, keysyms, compose, EngineConfig::default());

        // SAFETY: plain FFI calls; the window procedure is a valid function
        let notify = unsafe {
            MAIN_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: w!("ReNeoHarness"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("ReNeoHarness"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
            SetConsoleCtrlHandler(Some(on_ctrl_c), true)?;
            hwnd
        };

        let hook = HookThread::spawn(HookSetup { engine, config, notify: Some(notify.0 as isize) })?;
        eprintln!("Remapping, quit with Ctrl+C");

        let mut msg = MSG::default();
        // SAFETY: standard message loop
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.message == WM_HOOK_NOTICE {
                // Only states, never typed text
                let status = &hook.status;
                let layout = status.layout().map_or("none", |i| names[i].as_str());
                eprintln!(
                    "{:?}: enabled {}, bypassed {}, layout {layout}, standalone {}, layer {}, capslock {}, mod4 lock {}, one-handed {}",
                    UiNotice::from_wparam(msg.wParam),
                    status.enabled.load(Ordering::Relaxed),
                    status.bypassed.load(Ordering::Relaxed),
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
