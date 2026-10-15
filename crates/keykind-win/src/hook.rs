//! The hook thread: owns the engine, the low-level keyboard hook and everything that must react to key events
//! without delay.
//!
//! Windows calls a low-level hook on the thread that installed it, while that thread pumps messages. So this thread
//! does nothing else: the UI runs elsewhere, sends [`Command`]s and gets [`UiNotice`]s as posted messages. What the UI
//! shows is published in [`Status`] with atomics, so neither thread ever waits for the other.
//!
//! Ported from `LowLevelKeyboardProc`, `onHookStateUpdate`, `toggleKeyboardHook`, `reinstallKeyboardHook` and
//! `recoverFromLostInput` (source/app.d).

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use keykind_core::engine::{Engine, Input, KeyEvent, Notice, Output};
use keykind_core::keys::{vk, Modifier, Scancode, Side};
use keykind_core::recorder::{self, Event, Key, KeyEntry, Outcome, Recorder};
use keykind_core::osk::PressedKeys;
use regex::Regex;
use windows::core::{s, w, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyExW, MAPVK_VSC_TO_VK_EX};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetMessageW,
    InternalGetWindowText, KillTimer,
    PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG,
    PBT_APMRESUMEAUTOMATIC, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_APP, WM_DESTROY, WM_KEYDOWN,
    WM_POWERBROADCAST, WM_SYSKEYDOWN, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::detect::{self, Current};
use crate::inject::Injector;
use crate::native::{toggled, NativeLayouts, NativePlatform};

// ─── Interface ─────────────────────────────────────────────────────────────────

/// Posted to the UI window, `WPARAM` is a [`UiNotice`]
pub const WM_HOOK_NOTICE: u32 = WM_APP + 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum UiNotice {
    /// Layer or Capslock changed: redraw the on-screen keyboard
    Osk = 1,
    /// Something shown in the tray changed
    State = 2,
    /// Mod3+F1 was pressed
    ToggleOsk = 3,
    /// Mod3+F2 was pressed
    ToggleOskEvade = 4,
}

impl UiNotice {
    pub fn from_wparam(wparam: WPARAM) -> Option<UiNotice> {
        [UiNotice::Osk, UiNotice::State, UiNotice::ToggleOsk, UiNotice::ToggleOskEvade].into_iter().find(|n| *n as usize == wparam.0)
    }
}

#[derive(Clone, Debug)]
pub struct HookConfig {
    /// Replace non-Neo native layouts with `standalone_layout`
    pub standalone_mode: bool,
    /// Index into the engine's layouts
    pub standalone_layout: Option<usize>,
    /// Turn Numlock on while remapping: some programs misinterpret numpad keys without it (#32)
    pub auto_numlock: bool,
    /// The hook is bypassed in windows whose title matches one of these
    pub blacklist: Vec<Regex>,
}

pub struct HookSetup {
    pub engine: Engine,
    pub config: HookConfig,
    /// Window (raw `HWND`) that receives [`WM_HOOK_NOTICE`]
    pub notify: Option<isize>,
}

pub enum Command {
    ToggleEnabled,
    ToggleOneHandedMode,
    SelectStandaloneLayout(usize),
    /// New layouts and settings; keeps the enabled state and one-handed mode
    Reload(Box<Engine>, HookConfig),
    /// A key pressed or released on the interactive on-screen keyboard, handled like a physical key
    VirtualKey(Scancode, bool),
    /// Sends the key record as text: header first, LowLevelHooksTimeout if set
    KeyRecord { header: String, timeout: Option<u32>, reply: Sender<String> },
    Quit,
}

/// What the UI shows, published by the hook thread
#[derive(Debug, Default)]
pub struct Status {
    /// Enabled by the user
    pub enabled: AtomicBool,
    /// Enabled, but no Keykind layout goes with the native layout
    pub bypassed: AtomicBool,
    /// Enabled, but the focused window is on the blacklist
    pub blacklisted: AtomicBool,
    /// Index of the active layout plus one, 0 for none
    layout: AtomicUsize,
    pub standalone: AtomicBool,
    pub one_handed: AtomicBool,
    pub mod4_lock: AtomicBool,
    pub capslock: AtomicBool,
    /// Layer shown by the on-screen keyboard (1-based)
    pub osk_layer: AtomicUsize,
    /// Physical keys held down, see [`PressedKeys`]
    pressed: [AtomicU64; 8],
    /// One-handed mode with the mirror key held
    pub mirroring: AtomicBool,
    /// Set by the UI: key presses are only reported while the on-screen keyboard shows them
    pub osk_visible: AtomicBool,
}

impl Status {
    pub fn layout(&self) -> Option<usize> {
        self.layout.load(Ordering::Relaxed).checked_sub(1)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            enabled: self.enabled.load(Ordering::Relaxed),
            bypassed: self.bypassed.load(Ordering::Relaxed),
            blacklisted: self.blacklisted.load(Ordering::Relaxed),
            layout: self.layout(),
            standalone: self.standalone.load(Ordering::Relaxed),
            one_handed: self.one_handed.load(Ordering::Relaxed),
            mod4_lock: self.mod4_lock.load(Ordering::Relaxed),
            capslock: self.capslock.load(Ordering::Relaxed),
            osk_layer: self.osk_layer.load(Ordering::Relaxed),
            pressed: PressedKeys(std::array::from_fn(|i| self.pressed[i].load(Ordering::Relaxed))),
            mirroring: self.mirroring.load(Ordering::Relaxed),
        }
    }
}

/// The part of [`Status`] the tray shows, as plain values
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub enabled: bool,
    pub bypassed: bool,
    pub blacklisted: bool,
    pub layout: Option<usize>,
    pub standalone: bool,
    pub one_handed: bool,
    pub mod4_lock: bool,
    pub capslock: bool,
    pub osk_layer: usize,
    pub pressed: PressedKeys,
    pub mirroring: bool,
}

pub struct HookThread {
    hwnd: isize,
    commands: Sender<Command>,
    pub status: Arc<Status>,
    join: Option<JoinHandle<()>>,
}

impl HookThread {
    /// Starts the thread and installs the keyboard hook
    pub fn spawn(setup: HookSetup) -> Result<HookThread, Box<dyn Error>> {
        let status = Arc::new(Status::default());
        let (commands, receiver) = mpsc::channel();
        let (ready, ready_receiver) = mpsc::sync_channel(1);
        let thread_status = Arc::clone(&status);
        let join = thread::Builder::new()
            .name("keykind-hook".into())
            .spawn(move || run(setup, thread_status, receiver, ready))?;
        let hwnd = ready_receiver.recv()??;
        Ok(HookThread { hwnd, commands, status, join: Some(join) })
    }

    pub fn send(&self, command: Command) {
        send_command(&self.commands, self.hwnd, command);
    }

    /// For the on-screen keyboard: sends its key presses to the hook thread
    pub fn key_sender(&self) -> KeySender {
        KeySender { commands: self.commands.clone(), hwnd: self.hwnd }
    }

    /// Removes the hook, restores Numlock and waits for the thread to end
    pub fn quit(mut self) {
        self.send(Command::Quit);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Sends key presses of the interactive on-screen keyboard to the hook thread
#[derive(Clone)]
pub struct KeySender {
    commands: Sender<Command>,
    hwnd: isize,
}

impl KeySender {
    pub fn send(&self, scan: Scancode, down: bool) {
        send_command(&self.commands, self.hwnd, Command::VirtualKey(scan, down));
    }
}

fn send_command(commands: &Sender<Command>, hwnd: isize, command: Command) {
    if commands.send(command).is_ok() {
        // SAFETY: plain FFI call; if the window is gone, the thread has ended and the command is moot
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_HOOK_COMMAND, WPARAM(0), LPARAM(0)) };
    }
}

// ─── Thread ────────────────────────────────────────────────────────────────────

const WM_HOOK_COMMAND: u32 = WM_APP + 1;
const WM_HOOK_RECOVER: u32 = WM_APP + 2;

const WATCHDOG_TIMER: usize = 1;
/// Windows silently removes low-level hooks whose callback takes longer than `LowLevelHooksTimeout` (e.g. under
/// heavy load or while games start), and there is no way to detect this (#108, #115). So the hook is re-registered
/// periodically, like WinCompose does.
const WATCHDOG_INTERVAL_MS: u32 = 5000;

// WM_WTSSESSION_CHANGE reasons after which key up events on the secure desktop are lost (#94, #97)
const WTS_CONSOLE_CONNECT: usize = 0x1;
const WTS_REMOTE_CONNECT: usize = 0x3;
const WTS_SESSION_LOGON: usize = 0x5;
const WTS_SESSION_UNLOCK: usize = 0x8;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    /// Outside the state, so it also records the events that pass while the state is busy
    static RECORDER: RefCell<Recorder> = RefCell::new(Recorder::default());
    /// Scancodes of the active layout's modifiers: named in the record even for events Keykind missed
    static MODIFIER_SCANS: RefCell<Vec<Scancode>> = const { RefCell::new(Vec::new()) };
    static STARTED: Instant = Instant::now();
}

/// Adds an event to the key record
fn record(event: Event) {
    let at_ms = STARTED.with(|started| started.elapsed().as_millis() as u64);
    RECORDER.with(|recorder| {
        if let Ok(mut recorder) = recorder.try_borrow_mut() {
            recorder.record(at_ms, event);
        }
    });
}

fn note(text: &str) {
    record(Event::Note(text.to_string()));
}

/// Set by the foreground window hook, the layout is checked again on the next key event
static FOREGROUND_CHANGED: AtomicBool = AtomicBool::new(false);
/// The foreground window hook couldn't check the blacklist, the next key event does
static BLACKLIST_PENDING: AtomicBool = AtomicBool::new(false);

fn run(setup: HookSetup, status: Arc<Status>, commands: Receiver<Command>, ready: mpsc::SyncSender<Result<isize, String>>) {
    let hwnd = match create_window() {
        Ok(hwnd) => hwnd,
        Err(e) => {
            let _ = ready.send(Err(format!("Could not create the hook window: {e}")));
            return;
        }
    };

    let state = HookState {
        engine: setup.engine,
        config: setup.config,
        native: NativeLayouts::load_installed(),
        locale: None,
        out: Output::default(),
        injector: Injector::new(),
        enabled: false,
        bypass_no_layout: false,
        bypass_blacklist: false,
        remapping: false,
        numlock_before: false,
        pressed: PressedKeys::default(),
        status,
        hwnd,
        notify: setup.notify.map(|h| HWND(h as _)),
        commands,
    };
    state.publish();
    STATE.with(|s| *s.borrow_mut() = Some(state));

    // Layout changes are hard to observe directly. Foreground window changes (which also happen when the language
    // bar is used) make the hook look at the layout again, and so does a changed input locale on key down (#111).
    // SAFETY: the callback is a valid function for the lifetime of the thread
    let foreground_hook =
        unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(foreground_proc), 0, 0, WINEVENT_OUTOFCONTEXT) };
    if foreground_hook.is_invalid() {
        debug_log!("Could not install foreground window hook!");
    }
    let unregister_session = register_session_notification(hwnd);
    if unregister_session.is_none() {
        debug_log!("Could not register for session notifications!");
    }

    with_state(|s| s.set_enabled(true));
    let _ = ready.send(Ok(hwnd.0 as isize));

    let mut msg = MSG::default();
    // SAFETY: standard message loop
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some(unregister) = unregister_session {
            let _ = unregister(hwnd);
        }
        if !foreground_hook.is_invalid() {
            let _ = UnhookWinEvent(foreground_hook);
        }
    }
    STATE.with(|s| s.borrow_mut().take());
}

fn create_window() -> windows::core::Result<HWND> {
    // SAFETY: the class is registered with a valid window procedure before the window is created
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("KeykindHook"), ..Default::default() };
        RegisterClassW(&class);
        // A hidden top-level window: message-only windows don't get WM_POWERBROADCAST
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("KeykindHook"), w!("Keykind hook"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    }
}

type WtsUnregister = unsafe extern "system" fn(HWND) -> BOOL;

/// Session notifications (unlock, reconnect). wtsapi32.dll isn't a KnownDLL, so it is loaded explicitly from System32
/// instead of being linked, which protects against DLL planting next to the executable.
fn register_session_notification(hwnd: HWND) -> Option<WtsUnregister> {
    type WtsRegister = unsafe extern "system" fn(HWND, u32) -> BOOL;
    // SAFETY: the function types match the documented signatures
    unsafe {
        let module = LoadLibraryExW(w!("wtsapi32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let register: WtsRegister = std::mem::transmute(GetProcAddress(module, s!("WTSRegisterSessionNotification"))?);
        let unregister: WtsUnregister = std::mem::transmute(GetProcAddress(module, s!("WTSUnRegisterSessionNotification"))?);
        register(hwnd, NOTIFY_FOR_THIS_SESSION).as_bool().then_some(unregister)
    }
}

/// Runs `f` on the hook state. `None` if it's in use further up the stack (a callback re-entered through a Windows
/// call that dispatches messages), then the caller must pass or retry.
fn with_state<R>(f: impl FnOnce(&mut HookState) -> R) -> Option<R> {
    STATE.with(|s| match s.try_borrow_mut() {
        Ok(mut state) => state.as_mut().map(f),
        Err(_) => None,
    })
}

// ─── Callbacks ─────────────────────────────────────────────────────────────────

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A negative code must be passed on untouched
    if code >= 0 {
        // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let entered = Instant::now();
        // Both are milliseconds since Windows started
        // SAFETY: plain FFI call
        let waited_ms = unsafe { GetTickCount() }.wrapping_sub(info.time);
        match with_state(|s| s.on_key(info, down, entered, waited_ms)) {
            Some(true) => return LRESULT(1),
            Some(false) => {}
            // The state is in use further up the stack: this event passes without Keykind
            None => record_missed(info, down, entered, waited_ms),
        }
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn record_missed(info: &KBDLLHOOKSTRUCT, down: bool, entered: Instant, waited_ms: u32) {
    let scan = Scancode::new(info.scanCode as u16, info.flags.contains(LLKHF_EXTENDED));
    let vk_code = info.vkCode as u16;
    let named = MODIFIER_SCANS.with(|scans| scans.borrow().contains(&scan)) || matches!(vk_code, vk::SHIFT..=vk::CAPITAL | vk::LSHIFT..=vk::RMENU);
    record(Event::Key(KeyEntry {
        key: if named { Key::Named { vk: vk_code, scan } } else { Key::Letter },
        down,
        injected: info.flags.contains(LLKHF_INJECTED),
        outcome: Outcome::Missed,
        waited_ms,
        took_us: entered.elapsed().as_micros() as u32,
        held: 0,
        layer: 0,
    }));
}

unsafe extern "system" fn foreground_proc(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    FOREGROUND_CHANGED.store(true, Ordering::Relaxed);
    if with_state(|s| s.check_blacklist(hwnd)).is_none() {
        BLACKLIST_PENDING.store(true, Ordering::Relaxed);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let retry = |msg| {
        // SAFETY: plain FFI call
        let _ = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0)) };
    };
    match msg {
        WM_HOOK_COMMAND if with_state(HookState::handle_commands).is_none() => retry(WM_HOOK_COMMAND),
        WM_HOOK_RECOVER if with_state(HookState::recover).is_none() => retry(WM_HOOK_RECOVER),
        WM_TIMER if wparam.0 == WATCHDOG_TIMER => {
            with_state(|s| s.reinstall_hook());
        }
        WM_WTSSESSION_CHANGE
            if matches!(wparam.0, WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT | WTS_SESSION_LOGON | WTS_SESSION_UNLOCK) =>
        {
            debug_log!("Session unlocked or reconnected");
            retry(WM_HOOK_RECOVER)
        }
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            debug_log!("Resumed from sleep");
            retry(WM_HOOK_RECOVER)
        }
        WM_DESTROY => {
            // SAFETY: plain FFI call
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ─── State ─────────────────────────────────────────────────────────────────────

struct HookState {
    engine: Engine,
    config: HookConfig,
    native: NativeLayouts,
    /// Index into `native` of the last known input locale
    locale: Option<usize>,
    out: Output,
    injector: Injector,

    /// Enabled by the user
    enabled: bool,
    /// No Keykind layout goes with the native layout
    bypass_no_layout: bool,
    /// The focused window is on the blacklist
    bypass_blacklist: bool,
    /// Resulting state after the last update: keys are remapped
    remapping: bool,
    /// Numlock state before remapping started, restored afterwards
    numlock_before: bool,
    /// Physical keys held down, for the on-screen keyboard
    pressed: PressedKeys,

    status: Arc<Status>,
    hwnd: HWND,
    notify: Option<HWND>,
    commands: Receiver<Command>,
}

impl HookState {
    fn should_remap(&self) -> bool {
        self.enabled && !self.bypass_no_layout && !self.bypass_blacklist
    }

    /// Called for every key event. Returns whether the original event is swallowed.
    fn on_key(&mut self, info: &KBDLLHOOKSTRUCT, down: bool, entered: Instant, waited_ms: u32) -> bool {
        let eat = self.handle_key(info, down);
        let scan = Scancode::new(info.scanCode as u16, info.flags.contains(LLKHF_EXTENDED));
        let vk_code = info.vkCode as u16;
        let remapping = self.should_remap();
        record(Event::Key(KeyEntry {
            key: if self.engine.is_non_text_key(vk_code, scan) { Key::Named { vk: vk_code, scan } } else { Key::Letter },
            down,
            injected: info.flags.contains(LLKHF_INJECTED),
            outcome: match (remapping, eat) {
                (false, _) => Outcome::Off,
                (true, true) => Outcome::Eaten,
                (true, false) => Outcome::Passed,
            },
            waited_ms,
            took_us: entered.elapsed().as_micros() as u32,
            held: self.held_modifiers(),
            layer: if remapping { self.engine.osk_layer() as u8 } else { 0 },
        }));
        eat
    }

    /// Modifiers the engine believes held, as bits for the key record
    fn held_modifiers(&self) -> u8 {
        recorder::SHOWN_MODIFIERS.iter().enumerate().fold(0, |bits, (i, &(kind, _))| {
            let held = [Side::Left, Side::Right].into_iter().any(|side| self.engine.is_modifier_held(Modifier { kind, side }));
            bits | (u8::from(held) << i)
        })
    }

    fn handle_key(&mut self, info: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        // The native layout can change without a foreground window change (Win+Space, Alt+Shift, #111). Comparing the
        // input locale on key down is cheap, the lookup only happens when something changed.
        if BLACKLIST_PENDING.swap(false, Ordering::Relaxed) {
            // SAFETY: plain FFI call
            self.check_blacklist(unsafe { GetForegroundWindow() });
        }
        if FOREGROUND_CHANGED.swap(false, Ordering::Relaxed) || (down && self.locale_changed()) {
            self.check_layout();
        }
        let scan = Scancode::new(info.scanCode as u16, info.flags.contains(LLKHF_EXTENDED));
        let injected = info.flags.contains(LLKHF_INJECTED);
        // Only physical keys: Keykind's own output (and other programs' injected keys) aren't "pressed"
        let pressed_changed = !injected && self.pressed.set(scan, down);
        if !self.should_remap() {
            if pressed_changed {
                self.report_pressed();
            }
            return false;
        }

        let event = KeyEvent { vk: info.vkCode as u16, scan, down, injected };
        log_key_event(&self.engine, &event);
        self.out.clear();
        let mut platform = NativePlatform { table: self.locale.map(|i| &self.native.get(i).table) };
        let eat = self.engine.handle(&event, &mut platform, &mut self.out);
        self.flush();
        if pressed_changed {
            self.report_pressed();
        }
        eat
    }

    /// A key from the interactive on-screen keyboard: goes through the engine like a physical key, so layers,
    /// Compose and locks work. What the engine lets through is sent as the native key.
    fn virtual_key(&mut self, scan: Scancode, down: bool) {
        let hkl = self.locale.map(|i| self.native.get(i).hkl).or_else(detect::foreground_input_locale);
        let extended = if scan.extended { 0xE000 } else { 0 };
        // SAFETY: plain FFI call
        let vk = unsafe { MapVirtualKeyExW(u32::from(scan.code) | extended, MAPVK_VSC_TO_VK_EX, hkl) } as u16;
        let pressed_changed = self.pressed.set(scan, down);
        let mut eat = false;
        if self.should_remap() {
            let event = KeyEvent { vk, scan, down, injected: false };
            log_key_event(&self.engine, &event);
            self.out.clear();
            let mut platform = NativePlatform { table: self.locale.map(|i| &self.native.get(i).table) };
            eat = self.engine.handle(&event, &mut platform, &mut self.out);
            self.flush();
        }
        if !eat {
            self.injector.send_batch(&[Input::Key { vk, scan, down }]);
        }
        if pressed_changed {
            self.report_pressed();
        }
    }

    /// Redraws the on-screen keyboard with the pressed keys, if it's shown
    fn report_pressed(&self) {
        if self.status.osk_visible.load(Ordering::Relaxed) {
            self.notify(UiNotice::Osk);
        }
    }

    fn locale_changed(&self) -> bool {
        // An unknown locale (console windows) never counts as a change
        detect::foreground_input_locale().is_some_and(|hkl| self.locale.map(|i| self.native.get(i).hkl) != Some(hkl))
    }

    /// Bypasses the hook while a window on the blacklist has focus
    fn check_blacklist(&mut self, hwnd: HWND) {
        let mut buffer = [0u16; 256];
        // Unlike GetWindowText, this never sends a message, which could block on a hanging window
        // SAFETY: valid buffer
        let length = unsafe { InternalGetWindowText(hwnd, &mut buffer) }.max(0) as usize;
        let title = String::from_utf16_lossy(&buffer[..length]);
        log_foreground_title(&title);

        let blacklisted = self.config.blacklist.iter().any(|pattern| pattern.is_match(&title));
        if blacklisted {
            debug_log!("Current window is in blacklist");
        }
        if blacklisted != self.bypass_blacklist {
            self.bypass_blacklist = blacklisted;
            self.on_state_update();
        }
    }

    /// Chooses the layout for the native layout of the focused window
    fn check_layout(&mut self) {
        let native = detect::foreground_input_locale().map(|hkl| self.native.get_or_load(hkl));
        match native {
            Some(index) => {
                let entry = self.native.get(index);
                debug_log!("Input locale {:?} uses {:?}", entry.hkl, entry.dll_name);
            }
            None => debug_log!("Input locale unknown"),
        }
        if native.is_some() {
            self.locale = native;
        }
        let current =
            Current { layout: self.engine.active_layout_index(), standalone: self.engine.standalone(), remapping: self.should_remap() };
        let choice = detect::choose_layout(
            self.engine.layouts(),
            native.map(|i| self.native.get(i).dll_name.as_deref()),
            self.config.standalone_mode,
            self.config.standalone_layout,
            current,
        );

        self.engine.set_standalone(choice.standalone);
        match choice.layout {
            Some(layout) => {
                self.bypass_no_layout = false;
                if self.engine.set_active_layout(Some(layout)) {
                    debug_log!("Changing keyboard layout to {}", self.engine.layouts()[layout].name);
                    note(&format!("layout {}", self.engine.layouts()[layout].name));
                    let scans = self.engine.layouts()[layout].modifiers.keys().copied().collect();
                    MODIFIER_SCANS.with(|cell| *cell.borrow_mut() = scans);
                }
            }
            None => {
                if !self.bypass_no_layout {
                    debug_log!("No matching layout found, bypassing keyboard hook");
                }
                self.bypass_no_layout = true;
            }
        }
        self.on_state_update();
    }

    /// Called whenever the enabled or bypass state might have changed
    fn on_state_update(&mut self) {
        let remap = self.should_remap();
        if remap && !self.remapping {
            note("remapping on, modifier state reset");
            debug_log!("Keyboard hook active");
            self.numlock_before = toggled(vk::NUMLOCK);
            if self.config.auto_numlock && !self.numlock_before {
                self.toggle_numlock();
            }
            // Reset everything that could lead to unwanted locks (Capslock, Kana, which kbdneo uses as layer 4 lock)
            self.out.clear();
            let mut platform = NativePlatform { table: self.locale.map(|i| &self.native.get(i).table) };
            self.engine.reset_states(&mut platform, &mut self.out);
            self.flush();
        } else if !remap && self.remapping {
            note(if self.bypass_blacklist { "remapping off: window on the blacklist" } else { "remapping off" });
            debug_log!("Keyboard hook inactive");
            if toggled(vk::NUMLOCK) != self.numlock_before {
                self.toggle_numlock();
            }
        }
        self.remapping = remap;
        self.notify(UiNotice::State);
    }

    fn toggle_numlock(&mut self) {
        let scan = Scancode::new(0x45, true);
        self.injector.send_batch(&[
            Input::Key { vk: vk::NUMLOCK, scan, down: true },
            Input::Key { vk: vk::NUMLOCK, scan, down: false },
        ]);
    }

    /// Sends the engine's output and passes its notices on
    fn flush(&mut self) {
        self.injector.send(&self.out);
        for i in 0..self.out.notices.len() {
            match self.out.notices[i] {
                Notice::OskChanged => self.notify(UiNotice::Osk),
                Notice::StateChanged => self.notify(UiNotice::State),
                Notice::ToggleOsk => self.notify(UiNotice::ToggleOsk),
                Notice::ToggleOskEvade => self.notify(UiNotice::ToggleOskEvade),
                Notice::ToggleOneHandedMode => {
                    self.engine.set_one_handed(!self.engine.one_handed());
                    self.notify(UiNotice::State);
                }
            }
        }
    }

    fn publish(&self) {
        let status = &self.status;
        status.enabled.store(self.enabled, Ordering::Relaxed);
        status.bypassed.store(self.bypass_no_layout, Ordering::Relaxed);
        status.blacklisted.store(self.bypass_blacklist, Ordering::Relaxed);
        status.layout.store(self.engine.active_layout_index().map_or(0, |i| i + 1), Ordering::Relaxed);
        status.standalone.store(self.engine.standalone(), Ordering::Relaxed);
        status.one_handed.store(self.engine.one_handed(), Ordering::Relaxed);
        status.mod4_lock.store(self.engine.mod4_lock(), Ordering::Relaxed);
        status.capslock.store(self.engine.capslock(), Ordering::Relaxed);
        status.osk_layer.store(self.engine.osk_layer(), Ordering::Relaxed);
        for (word, value) in status.pressed.iter().zip(self.pressed.0) {
            word.store(value, Ordering::Relaxed);
        }
        status.mirroring.store(self.engine.mirroring(), Ordering::Relaxed);
    }

    /// Publishes the status and tells the UI. Posting doesn't block, so this is safe in the hook.
    fn notify(&self, notice: UiNotice) {
        self.publish();
        if let Some(target) = self.notify {
            // SAFETY: plain FFI call
            let _ = unsafe { PostMessageW(Some(target), WM_HOOK_NOTICE, WPARAM(notice as usize), LPARAM(0)) };
        }
    }

    // ─── Hook registration ─────────────────────────────────────────────────────

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if enabled {
            self.reinstall_hook();
            // SAFETY: plain FFI call
            unsafe { SetTimer(Some(self.hwnd), WATCHDOG_TIMER, WATCHDOG_INTERVAL_MS, None) };
            debug_log!("Keyboard hook registered");
            self.check_layout();
        } else {
            // SAFETY: plain FFI calls with our own handles
            unsafe {
                let _ = KillTimer(Some(self.hwnd), WATCHDOG_TIMER);
                if let Some(hook) = HOOK.take() {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
            // No more key events arrive, so nothing counts as pressed
            self.pressed = PressedKeys::default();
            debug_log!("Keyboard hook unregistered");
            self.on_state_update();
        }
    }

    /// Installs the hook, replacing an existing one. The new hook is installed before the old one is removed, so no
    /// key event slips through. Callbacks only run while this thread pumps messages, so no event reaches both.
    fn reinstall_hook(&mut self) {
        if !self.enabled {
            return;
        }
        // SAFETY: the callback is a valid function for the lifetime of the thread
        let new = unsafe {
            let instance = GetModuleHandleW(None).ok();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), instance.map(Into::into), 0)
        };
        match new {
            Ok(new) => {
                if let Some(old) = HOOK.replace(Some(new)) {
                    // SAFETY: our own hook handle
                    let _ = unsafe { UnhookWindowsHookEx(old) };
                }
            }
            Err(e) => debug_log!("Could not register the keyboard hook: {e}"),
        }
    }

    /// Key events might have been lost (secure desktop, sleep, removed hook): make sure the hook is registered,
    /// release everything believed to be held and look at the layout again
    fn recover(&mut self) {
        note("recovering: hook registered again, all keys released");
        self.reinstall_hook();
        if self.remapping {
            debug_log!("Releasing all held keys");
            self.out.clear();
            let mut platform = NativePlatform { table: self.locale.map(|i| &self.native.get(i).table) };
            self.engine.release_all_held_keys(&mut platform, &mut self.out);
            self.flush();
        } else {
            self.engine.forget_held_keys();
        }
        self.pressed = PressedKeys::default();
        FOREGROUND_CHANGED.store(true, Ordering::Relaxed);
        self.notify(UiNotice::Osk);
    }

    // ─── Commands ──────────────────────────────────────────────────────────────

    fn handle_commands(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::ToggleEnabled => self.set_enabled(!self.enabled),
                Command::ToggleOneHandedMode => {
                    self.engine.set_one_handed(!self.engine.one_handed());
                    self.notify(UiNotice::State);
                }
                Command::SelectStandaloneLayout(layout) => {
                    if layout < self.engine.layouts().len() {
                        self.config.standalone_layout = Some(layout);
                        self.check_layout();
                        self.notify(UiNotice::Osk);
                    }
                }
                Command::Reload(engine, config) => self.reload(*engine, config),
                Command::VirtualKey(scan, down) => self.virtual_key(scan, down),
                Command::KeyRecord { header, timeout, reply } => {
                    let text = RECORDER.with(|recorder| recorder.borrow().format(&header, timeout));
                    let _ = reply.send(text);
                }
                Command::Quit => {
                    self.set_enabled(false);
                    // SAFETY: our own window; WM_DESTROY ends the message loop
                    let _ = unsafe { DestroyWindow(self.hwnd) };
                    return;
                }
            }
        }
    }

    fn reload(&mut self, mut engine: Engine, config: HookConfig) {
        note("settings reloaded, all keys released");
        if self.remapping {
            self.out.clear();
            let mut platform = NativePlatform { table: self.locale.map(|i| &self.native.get(i).table) };
            self.engine.release_all_held_keys(&mut platform, &mut self.out);
            self.flush();
        }
        engine.set_one_handed(self.engine.one_handed());
        self.engine = engine;
        self.config = config;
        // Layouts might have been installed or removed
        self.native = NativeLayouts::load_installed();
        self.locale = None;
        self.reinstall_hook();
        if self.enabled {
            self.check_layout();
        }
        self.notify(UiNotice::Osk);
    }
}

// ─── Logging ───────────────────────────────────────────────────────────────────

/// Logs a key event. Keys that produce text only appear as "text key" in the shareable log.
fn log_key_event(engine: &Engine, event: &KeyEvent) {
    if !crate::logging::ENABLED {
        return;
    }
    let flags = format!(
        "{}{}{}",
        if event.injected { "(injected) " } else { "           " },
        if event.down { "(down) " } else { " (up)  " },
        if event.scan.extended { "(Ext) " } else { "      " },
    );
    let detail = format!("| Scan 0x{:04X} | {} (0x{:02X})", event.scan.code, vk::name(event.vk).unwrap_or("?"), event.vk);
    if engine.is_non_text_key(event.vk, event.scan) {
        debug_log!("{flags}{detail}");
    } else {
        debug_log_private!(format_args!("{flags}| text key"), "{flags}{detail}");
    }
}

fn log_foreground_title(title: &str) {
    debug_log_private!("Changed foreground window", "Changed to window with title '{title}'");
}

#[cfg(all(test, feature = "file-log"))]
mod tests {
    use std::fs;
    use std::path::Path;

    use keykind_core::compose::Compose;
    use keykind_core::engine::EngineConfig;
    use keykind_core::keysym::Keysyms;
    use keykind_core::layout::parse_layouts;

    use super::*;
    use crate::logging;

    /// The log of the shipped debug version must not contain typed text. Characters and compose input never reach the
    /// log (the engine doesn't log), so this types a "secret" as physical keys and as a Unicode packet, and switches to
    /// a window with a telling title.
    #[test]
    fn shareable_log_contains_no_typed_text() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let keysyms = Keysyms::parse(&fs::read_to_string(repo.join("keysymdef.h")).unwrap());
        let layouts = parse_layouts(&fs::read_to_string(repo.join("layouts.json")).unwrap(), &keysyms).unwrap();
        let neo = layouts.iter().position(|layout| layout.name == "Neo").unwrap();
        let compose = Compose::from_modules(&[], &[], &keysyms);
        let mut engine = Engine::new(layouts, keysyms, compose, EngineConfig::default());
        engine.set_active_layout(Some(neo));

        let dir = std::env::temp_dir().join(format!("keykind_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        logging::start_file_logging(true, &dir, 7);

        let key = |vk, scan, down, injected| log_key_event(&engine, &KeyEvent { vk, scan: Scancode::new(scan, false), down, injected });
        // "secret" on its QWERTZ positions
        let secret = [(0x53, 0x1F), (0x45, 0x12), (0x43, 0x2E), (0x52, 0x13), (0x45, 0x12), (0x54, 0x14)];
        for (vk, scan) in secret {
            key(vk, scan, true, false);
            key(vk, scan, false, false);
        }
        // Mod3 in the Neo layout: modifiers stay visible
        key(vk::CAPITAL, 0x3A, true, false);
        // Unicode packets carry the character in the scancode field
        key(vk::PACKET, u16::from(b'q'), true, true);
        log_foreground_title("Secret plans - Editor");

        let log = fs::read_to_string(logging::current_log_path().unwrap()).unwrap();
        logging::stop_file_logging();
        fs::remove_dir_all(&dir).unwrap();

        assert!(log.contains("text key"), "{log}");
        assert!(log.contains("CAPITAL"), "{log}");
        assert!(log.contains("Changed foreground window"), "{log}");
        assert!(!log.contains("KEY_") && !log.contains("PACKET") && !log.contains("Secret"), "{log}");
        for (_, scan) in secret {
            assert!(!log.contains(&format!("Scan 0x{scan:04X}")), "{log}");
        }
        assert!(!log.contains(&format!("Scan 0x{:04X}", b'q')), "{log}");
    }
}
