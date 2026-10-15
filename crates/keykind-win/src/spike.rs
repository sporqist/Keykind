//! `keykind.exe --keyboard-spike [seconds] [--out <file>]`: measures whether every keystroke can be traced to its
//! keyboard (reneo-docs keyboards/SPEC.md, "Spike first"). Installs a low-level hook that only watches (every key
//! passes unchanged) and registers for raw input, pairs both with [`Pairing`], and prints a summary.
//!
//! Privacy: nothing about what was typed is recorded. The summary has device names, counts and timings only.

use std::cell::RefCell;
use std::collections::HashMap;

use keykind_core::devices::{usb_ids, HookKey, Paired, Pairing, RawKey};
use keykind_core::keys::Scancode;
use serde_json::json;
use windows::core::{w, HSTRING};
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDI_DEVICEINFO, RIDI_DEVICENAME, RID_DEVICE_INFO, RID_INPUT, RIM_TYPEKEYBOARD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageTime, GetMessageW, PeekMessageW, RegisterClassW,
    SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLKHF_UP, MSG, PM_REMOVE, WH_KEYBOARD_LL, WINDOW_EX_STYLE, WM_INPUT, WM_TIMER, WNDCLASSW, WS_POPUP,
};

/// RAWKEYBOARD.Flags
const RI_KEY_BREAK: u16 = 1;
const RI_KEY_E0: u16 = 2;
const RI_KEY_E1: u16 = 4;

#[derive(Default)]
struct Stats {
    hook_events: u64,
    injected: u64,
    /// Keys Windows makes up (AltGr's LCtrl, scancode above 0xFF): no raw input exists for them
    synthesized: u64,
    paired_at_once: u64,
    paired_later: u64,
    /// Longest wait for raw input after the hook event, in ms
    max_wait_ms: u32,
    /// Keystrokes per device handle
    per_device: HashMap<isize, u64>,
}

struct Spike {
    hwnd: HWND,
    pairing: Pairing,
    stats: Stats,
}

thread_local! {
    static SPIKE: RefCell<Option<Spike>> = const { RefCell::new(None) };
}

fn with_spike(f: impl FnOnce(&mut Spike)) {
    SPIKE.with(|cell| {
        if let Ok(mut spike) = cell.try_borrow_mut() {
            if let Some(spike) = spike.as_mut() {
                f(spike);
            }
        }
    });
}

pub fn cli(args: &[String]) -> std::process::ExitCode {
    let seconds = args.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(120);
    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1));
    eprintln!("Watching keyboards for {seconds} s. Type on every keyboard you have (laptop, USB, Bluetooth).");
    eprintln!("Nothing you type is recorded; keys are passed on unchanged.");
    let summary = match run(seconds) {
        Ok(summary) => summary,
        Err(e) => {
            eprintln!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let text = format!("{summary:#}\n");
    print!("{text}");
    if let Some(out) = out {
        if let Err(e) = std::fs::write(out, &text) {
            eprintln!("{out}: {e}");
            return std::process::ExitCode::FAILURE;
        }
    }
    std::process::ExitCode::SUCCESS
}

fn run(seconds: u32) -> windows::core::Result<serde_json::Value> {
    // SAFETY: a hidden window, a raw input registration and a hook, all removed before returning; standard loop
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("KeykindKeyboardSpike"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("KeykindKeyboardSpike"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        // Generic desktop, keyboard; INPUTSINK: also while another window has focus
        let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32)?;
        SPIKE.with(|cell| *cell.borrow_mut() = Some(Spike { hwnd, pairing: Pairing::default(), stats: Stats::default() }));
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(instance.into()), 0)?;
        SetTimer(Some(hwnd), 1, seconds * 1000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd == hwnd {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
    }
    let spike = SPIKE.with(|cell| cell.borrow_mut().take()).expect("set above");
    Ok(summary(seconds, &spike))
}

fn summary(seconds: u32, spike: &Spike) -> serde_json::Value {
    let s = &spike.stats;
    let devices: Vec<serde_json::Value> = keyboards()
        .into_iter()
        .map(|(handle, path, keys_total)| {
            let ids = usb_ids(&path);
            json!({
                "product": product_name(&path),
                "vid": ids.map(|(v, _)| format!("{v:04X}")),
                "pid": ids.map(|(_, p)| format!("{p:04X}")),
                "keysTotal": keys_total,
                "keystrokes": s.per_device.get(&handle).copied().unwrap_or(0),
                "path": path,
            })
        })
        .collect();
    let unknown: u64 = s.per_device.iter().filter(|(h, _)| **h == 0).map(|(_, n)| n).sum();
    json!({
        "seconds": seconds,
        "hookEvents": s.hook_events,
        "skippedInjected": s.injected,
        "skippedSynthesized": s.synthesized,
        "pairedAtOnce": s.paired_at_once,
        "pairedLater": s.paired_later,
        "maxWaitMs": s.max_wait_ms,
        "neverPaired": { "raw": spike.pairing.dropped.0, "hook": spike.pairing.dropped.1 },
        "keystrokesWithoutDevice": unknown,
        "devices": devices,
    })
}

/// Raw input of one WM_INPUT message, as the pairing wants it; `None` for other devices and the Pause key
fn read_raw(lparam: LPARAM, time: u32) -> Option<RawKey> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: the buffer is a RAWINPUT of the given size; the handle comes from WM_INPUT
    let read = unsafe { GetRawInputData(HRAWINPUT(lparam.0 as _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
    if read == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
        return None;
    }
    // SAFETY: dwType says it's the keyboard member
    let keyboard = unsafe { raw.data.keyboard };
    if keyboard.Flags & RI_KEY_E1 != 0 {
        return None;
    }
    Some(RawKey {
        device: raw.header.hDevice.0 as isize,
        scan: Scancode::new(keyboard.MakeCode, keyboard.Flags & RI_KEY_E0 != 0),
        down: keyboard.Flags & RI_KEY_BREAK == 0,
        time,
    })
}

fn on_raw(spike: &mut Spike, key: RawKey) {
    if let Some((hook, device)) = spike.pairing.raw(key) {
        spike.stats.paired_later += 1;
        spike.stats.max_wait_ms = spike.stats.max_wait_ms.max(key.time.wrapping_sub(hook.time));
        *spike.stats.per_device.entry(device).or_default() += 1;
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT
        let info = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
        with_spike(|spike| {
            spike.stats.hook_events += 1;
            if info.flags.contains(LLKHF_INJECTED) {
                spike.stats.injected += 1;
                return;
            }
            if info.scanCode > 0xFF {
                spike.stats.synthesized += 1;
                return;
            }
            // Raw input that is already queued for this thread
            let mut msg = MSG::default();
            // SAFETY: our own window; WM_INPUT is cleaned up by DefWindowProc
            while unsafe { PeekMessageW(&mut msg, Some(spike.hwnd), WM_INPUT, WM_INPUT, PM_REMOVE) }.as_bool() {
                if let Some(key) = read_raw(msg.lParam, msg.time) {
                    on_raw(spike, key);
                }
                // SAFETY: plain FFI call with the message's own arguments
                unsafe { DefWindowProcW(spike.hwnd, WM_INPUT, msg.wParam, msg.lParam) };
            }
            let key = HookKey { scan: Scancode::new(info.scanCode as u16, info.flags.contains(LLKHF_EXTENDED)), down: !info.flags.contains(LLKHF_UP), time: info.time };
            if let Paired::Device(device) = spike.pairing.hook(key) {
                spike.stats.paired_at_once += 1;
                *spike.stats.per_device.entry(device).or_default() += 1;
            }
        });
    }
    // Watching only: every key goes on unchanged
    // SAFETY: plain FFI call with the hook's own arguments
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        // SAFETY: plain FFI call
        let time = unsafe { GetMessageTime() } as u32;
        if let Some(key) = read_raw(lparam, time) {
            with_spike(|spike| on_raw(spike, key));
        }
    }
    // SAFETY: passes the unchanged arguments on (also cleans up WM_INPUT)
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Keyboards Windows knows: handle, device path and the key count it reports
fn keyboards() -> Vec<(isize, String, u32)> {
    let mut count = 0u32;
    let entry = size_of::<RAWINPUTDEVICELIST>() as u32;
    // SAFETY: first call asks for the count, the second fills a buffer of that size
    unsafe {
        GetRawInputDeviceList(None, &mut count, entry);
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let filled = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, entry);
        if filled == u32::MAX {
            return Vec::new();
        }
        list.truncate(filled as usize);
        list.into_iter()
            .filter(|d| d.dwType == RIM_TYPEKEYBOARD)
            .map(|d| {
                let mut chars = 0u32;
                GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICENAME, None, &mut chars);
                let mut name = vec![0u16; chars as usize + 1];
                GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICENAME, Some(name.as_mut_ptr().cast()), &mut chars);
                let path = String::from_utf16_lossy(&name).trim_end_matches('\0').to_string();
                let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
                let mut size = info.cbSize;
                GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some((&raw mut info).cast()), &mut size);
                (d.hDevice.0 as isize, path, info.Anonymous.keyboard.dwNumberOfKeysTotal)
            })
            .collect()
    }
}

/// The product name a HID device reports, e.g. "Aurora Corne rev1"; none for the laptop's PS/2 keyboard
fn product_name(path: &str) -> Option<String> {
    // SAFETY: opens the device without read or write access, only to ask for its name; closed below
    unsafe {
        let handle: HANDLE = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
        let mut buffer = [0u16; 127];
        let ok = HidD_GetProductString(handle, buffer.as_mut_ptr().cast(), (buffer.len() * 2) as u32);
        let _ = CloseHandle(handle);
        let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        (ok && length > 0).then(|| String::from_utf16_lossy(&buffer[..length]))
    }
}

