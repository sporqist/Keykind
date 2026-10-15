//! Shows the settings window only once WinUI has drawn it. WinUI shows a new window right away and draws its content
//! a moment later, so it first appears as an empty black window.
//!
//! A hook on the UI thread hides the window from the screen (DWM cloaking) when it's about to be shown. WinUI's
//! CompositionTarget.Rendering reports the first frame; the window appears a little after it, since the first frames
//! reach the screen without their content (measured: black, then grey for about 50 ms). If no frame comes, a timer
//! shows the window anyway.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::core::{IInspectable, Interface, HRESULT, HSTRING};
use windows::Foundation::EventHandler;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetParent, KillTimer, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, CWPSTRUCT, HHOOK, WH_CALLWNDPROC,
    WM_SHOWWINDOW,
};

/// Time from the first frame until the window appears
const AFTER_FIRST_FRAME: Duration = Duration::from_millis(100);
/// Shown after this time even without frames
const FALLBACK_MS: u32 = 2000;

windows_core::imp::define_interface!(ICompositionTargetStatics, ICompositionTargetStatics_Vtbl, 0x12a4be6f_6db1_5165_b622_d57ab782745b);

/// Microsoft.UI.Xaml.Media.ICompositionTargetStatics (WinUI 3), as far as it's used here
#[repr(C)]
#[allow(non_camel_case_types, non_snake_case)]
pub struct ICompositionTargetStatics_Vtbl {
    base__: windows::core::IInspectable_Vtbl,
    Rendering: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT,
    RemoveRendering: unsafe extern "system" fn(*mut c_void, i64) -> HRESULT,
}

struct Pending {
    hwnd: HWND,
    timer: usize,
    rendering: Option<(ICompositionTargetStatics, i64)>,
    first_frame: Option<Instant>,
}

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// Call on the UI thread before the window is created
pub fn install() {
    // SAFETY: a hook for this thread only; the procedure is valid for the program's lifetime
    if let Ok(hook) = unsafe { SetWindowsHookExW(WH_CALLWNDPROC, Some(hook_proc), None, GetCurrentThreadId()) } {
        HOOK.with(|cell| cell.set(Some(hook)));
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for WH_CALLWNDPROC, lparam points to a CWPSTRUCT
        let message = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        // The first top-level window being shown is the settings window
        // SAFETY: plain FFI call
        if message.message == WM_SHOWWINDOW && message.wParam.0 != 0 && unsafe { GetParent(message.hwnd) }.is_err() {
            hide_until_drawn(message.hwnd);
        }
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn hide_until_drawn(hwnd: HWND) {
    // Only once: later windows (dialogs) are left alone
    let Some(hook) = HOOK.with(Cell::take) else { return };
    // SAFETY: our own hook
    let _ = unsafe { UnhookWindowsHookEx(hook) };
    cloak(hwnd, true);
    // SAFETY: a thread timer with a valid callback
    let timer = unsafe { SetTimer(None, 0, FALLBACK_MS, Some(fallback)) };
    PENDING.with(|cell| *cell.borrow_mut() = Some(Pending { hwnd, timer, rendering: None, first_frame: None }));
    match subscribe() {
        Some(rendering) => PENDING.with(|cell| {
            if let Some(pending) = cell.borrow_mut().as_mut() {
                pending.rendering = Some(rendering);
            }
        }),
        None => reveal(),
    }
}

/// Watches WinUI's frames through CompositionTarget.Rendering
fn subscribe() -> Option<(ICompositionTargetStatics, i64)> {
    // SAFETY: plain FFI call; WinUI is initialised on this thread when its window is shown
    let statics: ICompositionTargetStatics = unsafe { RoGetActivationFactory(&HSTRING::from("Microsoft.UI.Xaml.Media.CompositionTarget")) }.ok()?;
    let handler = EventHandler::<IInspectable>::new(|_, _| {
        let drawn = PENDING.with(|cell| {
            cell.borrow_mut().as_mut().is_some_and(|pending| pending.first_frame.get_or_insert_with(Instant::now).elapsed() >= AFTER_FIRST_FRAME)
        });
        if drawn {
            reveal();
        }
        Ok(())
    });
    let mut token = 0i64;
    // SAFETY: valid interface and delegate; the token is written on success
    unsafe { (Interface::vtable(&statics).Rendering)(Interface::as_raw(&statics), Interface::as_raw(&handler), &mut token) }.ok().ok()?;
    Some((statics, token))
}

unsafe extern "system" fn fallback(_: HWND, _: u32, _: usize, _: u32) {
    reveal();
}

fn reveal() {
    let Some(pending) = PENDING.with(|cell| cell.borrow_mut().take()) else { return };
    cloak(pending.hwnd, false);
    // SAFETY: our own thread timer and event registration
    unsafe {
        let _ = KillTimer(None, pending.timer);
        if let Some((statics, token)) = pending.rendering {
            let _ = (Interface::vtable(&statics).RemoveRendering)(Interface::as_raw(&statics), token);
        }
    }
}

fn cloak(hwnd: HWND, cloak: bool) {
    let value = i32::from(cloak);
    // SAFETY: plain FFI call, the value is a BOOL
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const value).cast(), 4) };
}
