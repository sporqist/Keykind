//! The on-screen keyboard window: Win32 + Direct2D, drawing what `keykind_core::osk` computes.
//!
//! A top-level window that never takes focus (so typing continues in the window the user is in), stays on top, has
//! Mica behind it and can be dragged and resized with a fixed aspect ratio. Windows draws Mica as a plain colour when
//! "Transparency effects" are off. Light or dark follows the Windows app setting unless configured. Replaces the D
//! version's Cairo OSK (source/osk.d). Lives on the UI thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keykind_core::config::AppearanceSetting;
use keykind_core::layout::Layout;
use keykind_core::localization::{text, Language, Text};
use keykind_core::keys::{ModKind, Scancode};
use keykind_core::osk::{self, Appearance, Finger, KeyView, Mark, Mirror, OskOptions, PressedKeys, Rgba, Scene, SceneInput, Shape};
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};

use crate::paint::{color, label, measure, rounded};
use windows_numerics::Vector2;
use crate::uia::{self, AccessibleKey, AccessibleState};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1Geometry, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_COMBINE_MODE_UNION,
    D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, ScreenToClient, InvalidateRect, MonitorFromRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_LBUTTON};
use windows::Win32::UI::Input::Pointer::GetPointerType;
use windows::Win32::UI::WindowsAndMessaging::{POINTER_INPUT_TYPE, PT_MOUSE};
use windows::Win32::UI::WindowsAndMessaging::{
    LoadCursorW, IDC_ARROW,
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, GetWindowRect, KillTimer, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_TIMER,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    WMSZ_BOTTOM, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WM_CLOSE, WM_DPICHANGED,
    WM_CAPTURECHANGED, WM_EXITSIZEMOVE, WM_GETOBJECT, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_POINTERCAPTURECHANGED, WM_POINTERDOWN, WM_POINTERUP, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_SIZING,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
};

/// Not exported by the windows crate
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Status bar buttons
const BUTTON_SMALLER: usize = 0;
const BUTTON_LARGER: usize = 1;
const BUTTON_CLOSE: usize = 2;
/// Toggles typing by clicking and touching the keys
const BUTTON_INTERACTIVE: usize = 3;
/// Toggles moving away from the mouse
const BUTTON_EVADE: usize = 4;
/// Toggles letting clicks through to the window behind (Ctrl held: grab and drag)
const BUTTON_CLICK_THROUGH: usize = 5;
const BUTTONS: usize = 6;
/// Pointer id used for the mouse (touch and pen pointers have their own ids)
const MOUSE_POINTER: u32 = u32::MAX;
/// Each click on + or − scales the keyboard by this factor
const SCALE_STEP: f32 = 1.12;
/// The smallest key size, in pixels at 96 DPI
const MIN_UNIT_96DPI: f32 = 28.0;

// ─── Interface ─────────────────────────────────────────────────────────────────

/// Settings that change only on reload
#[derive(Clone)]
pub struct OskSetup {
    pub layouts: Arc<Vec<Layout>>,
    pub options: OskOptions,
    pub appearance: AppearanceSetting,
    pub language: Language,
    /// One-handed mode: the key that mirrors the keyboard while held, and what each key mirrors to
    pub mirror_key: Scancode,
    pub mirror_map: Arc<HashMap<Scancode, Scancode>>,
    /// Where the window's position and size are remembered (`osk-window.json` in the settings folder)
    pub window_file: Option<PathBuf>,
    /// Window opacity, 1 = opaque. Drawn by Windows for the whole window, so it works with transparency effects off
    pub opacity: f32,
    /// Shortcut shown on the "Ausweichen" button, e.g. "M3+F2"
    pub evade_hotkey: String,
}

/// What the hook reports
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OskState {
    pub layout: Option<usize>,
    pub layer: usize,
    pub capslock: bool,
    pub mod4_lock: bool,
    pub pressed: PressedKeys,
    pub one_handed: bool,
    /// One-handed mode with the mirror key held
    pub mirroring: bool,
}

type VisibilityListener = Box<dyn Fn(bool)>;
type KeySink = Box<dyn Fn(Scancode, bool)>;

thread_local! {
    static VISIBILITY_LISTENER: RefCell<Option<VisibilityListener>> = const { RefCell::new(None) };
    static KEY_SINK: RefCell<Option<KeySink>> = const { RefCell::new(None) };
}

/// Where the interactive keyboard sends its key presses (the hook thread)
pub fn set_key_sink(sink: impl Fn(Scancode, bool) + 'static) {
    KEY_SINK.with(|cell| *cell.borrow_mut() = Some(Box::new(sink)));
}

fn send_key(scan: Scancode, down: bool) {
    KEY_SINK.with(|cell| {
        if let Some(sink) = cell.borrow().as_ref() {
            sink(scan, down);
        }
    });
}

/// Called whenever the keyboard is shown or hidden (also by its own close button)
pub fn on_visibility_change(listener: impl Fn(bool) + 'static) {
    VISIBILITY_LISTENER.with(|cell| *cell.borrow_mut() = Some(Box::new(listener)));
}

thread_local! {
    static OSK: RefCell<Option<Osk>> = const { RefCell::new(None) };
}

fn with_osk<R>(f: impl FnOnce(&mut Osk) -> R) -> Option<R> {
    OSK.with(|cell| cell.try_borrow_mut().ok().and_then(|mut osk| osk.as_mut().map(f)))
}

/// Shows or hides the keyboard, creating the window the first time
pub fn toggle(setup: &OskSetup, state: OskState) {
    if with_osk(|osk| osk.set_visible(!osk.visible)).is_some() {
        return;
    }
    match Osk::create(setup.clone(), state) {
        Ok(osk) => {
            OSK.with(|cell| *cell.borrow_mut() = Some(osk));
            with_osk(|osk| osk.set_visible(true));
        }
        Err(e) => debug_log!("Could not create the on-screen keyboard: {e}"),
    }
}

pub fn is_visible() -> bool {
    with_osk(|osk| osk.visible).unwrap_or(false)
}

/// Redraws with the hook's new state, if the keyboard is shown
pub fn update(state: OskState) {
    with_osk(|osk| {
        if osk.state != state {
            let layer_changed = osk.state.layer != state.layer;
            let labels_changed = layer_changed || osk.state.layout != state.layout || osk.state.capslock != state.capslock || osk.state.mirroring != state.mirroring;
            if labels_changed {
                osk.start_fade();
            }
            osk.state = state;
            osk.redraw();
            if let (true, true, Some(root)) = (layer_changed, osk.visible, &osk.uia_root) {
                uia::announce(root, &text(osk.setup.language, Text::OskLayer, &[&state.layer.max(1)]));
            }
        }
    });
}

/// Mod3+F2 or the evade hotkey: the keyboard moves away from the mouse (or stops doing so)
pub fn toggle_evade() {
    with_osk(|osk| osk.set_evade(!osk.evade));
}

/// For the debug preview: switches interactive mode on
#[cfg(debug_assertions)]
pub fn debug_set_interactive(interactive: bool) {
    with_osk(|osk| osk.set_interactive(interactive));
}

/// For the memory report: drops the drawing surface, or with `all` everything Direct2D (the window stays, hidden)
#[cfg(debug_assertions)]
pub fn debug_release_surface(all: bool) {
    with_osk(|osk| osk.target = None);
    if all {
        OSK.with(|cell| cell.borrow_mut().take());
    }
}

/// For the previews and the memory report: draws `frames` frames right away, each halfway through a layer cross-fade
/// (the most work a frame has), and returns how long that took
#[cfg(debug_assertions)]
pub fn debug_draw_frames(frames: u32) -> Option<Duration> {
    use windows::Win32::Graphics::Gdi::UpdateWindow;
    let hwnd = with_osk(|osk| osk.hwnd)?;
    let started = Instant::now();
    for _ in 0..frames {
        with_osk(|osk| {
            let from = OskState { layer: if osk.state.layer == 2 { 1 } else { 2 }, ..osk.state };
            osk.fade = Some((from, Instant::now() - FADE / 2));
        });
        // SAFETY: our own window; UpdateWindow paints right away, outside the borrow above
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
            let _ = UpdateWindow(hwnd);
        }
    }
    let took = started.elapsed();
    with_osk(|osk| {
        osk.fade = None;
        osk.redraw();
    });
    Some(took)
}

/// For the preview: the whole window's opacity, also below the configured minimum, to fade it in and out
#[cfg(debug_assertions)]
pub fn debug_set_opacity(opacity: f32) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED};
    with_osk(|osk| {
        // SAFETY: our own window
        unsafe {
            let style = GetWindowLongPtrW(osk.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(osk.hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(osk.hwnd, COLORREF(0), (opacity.clamp(0.0, 1.0) * 255.0).round() as u8, LWA_ALPHA);
        }
    });
}

#[cfg(debug_assertions)]
thread_local! {
    /// Frames painted and the time spent in them, for the preview
    static PAINT_STATS: std::cell::Cell<(u32, Duration, Duration)> = const { std::cell::Cell::new((0, Duration::ZERO, Duration::ZERO)) };
}

/// For the preview: frames painted since the last call, their total and their longest time
#[cfg(debug_assertions)]
pub fn debug_take_paint_stats() -> (u32, Duration, Duration) {
    PAINT_STATS.with(|cell| cell.replace((0, Duration::ZERO, Duration::ZERO)))
}

/// New layouts and settings after a reload
pub fn set_setup(setup: &OskSetup) {
    with_osk(|osk| {
        osk.setup = setup.clone();
        osk.apply_appearance();
        osk.apply_window_style();
        osk.fit_aspect_ratio();
        osk.redraw();
    });
}

// ─── Geometry ──────────────────────────────────────────────────────────────────

/// Margin around the keys, height of the status bar and of the finger headers, in key units
const MARGIN: f32 = 0.25;
const STATUS: f32 = 0.75;
const HEADERS: f32 = 0.45;
/// Size of a key unit at 96 DPI for a new window
const DEFAULT_UNIT_96DPI: f32 = 48.0;
/// Resize handles at the window edges, in pixels at 96 DPI
const GRAB_96DPI: i32 = 8;

/// Size of the whole window content in key units
fn content_units(options: &OskOptions) -> (f32, f32) {
    let width = osk::keys_width(options);
    let headers = if options.finger_zones && options.number_row { HEADERS } else { 0.0 };
    (width + 2.0 * MARGIN, 5.0 + 2.0 * MARGIN + STATUS + headers)
}

/// Placement of the content in a client area: unit size and top-left corner, centred
#[derive(Clone, Copy, Debug)]
struct Frame {
    unit: f32,
    left: f32,
    top: f32,
    headers: f32,
}

impl Frame {
    fn new(options: &OskOptions, width: f32, height: f32) -> Frame {
        let (units_w, units_h) = content_units(options);
        let unit = (width / units_w).min(height / units_h).max(1.0);
        let headers = if options.finger_zones && options.number_row { HEADERS } else { 0.0 };
        Frame { unit, left: (width - units_w * unit) / 2.0, top: (height - units_h * unit) / 2.0, headers }
    }

    /// Converts key coordinates to pixels
    fn key_rect(&self, x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
        let left = self.left + (MARGIN + x) * self.unit;
        let top = self.top + (MARGIN + STATUS + self.headers + y) * self.unit;
        D2D_RECT_F { left, top, right: left + w * self.unit, bottom: top + h * self.unit }
    }

    fn status_rect(&self, units_w: f32) -> D2D_RECT_F {
        let left = self.left + MARGIN * self.unit;
        let top = self.top + MARGIN * self.unit;
        D2D_RECT_F { left, top, right: left + (units_w - 2.0 * MARGIN) * self.unit, bottom: top + STATUS * self.unit * 0.8 }
    }
}

/// Is the app theme light? (Windows setting "Choose your app mode")
pub fn system_is_light() -> bool {
    let mut value = 1u32;
    let mut size = 4u32;
    // SAFETY: the buffer is a DWORD of the given size
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    result.is_err() || value != 0
}

// ─── Window ────────────────────────────────────────────────────────────────────

struct Osk {
    hwnd: HWND,
    setup: OskSetup,
    state: OskState,
    visible: bool,
    dark: bool,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    target: Option<ID2D1HwndRenderTarget>,
    /// Who draws `target`
    target_renderer: keykind_core::config::Renderer,
    /// Text formats for the current unit size: labels, small labels, status bar and headers
    formats: Option<(f32, [IDWriteTextFormat; 4])>,
    /// Smaller, larger, close, interactive, evade and click-through buttons in client pixels, for hit testing
    buttons: [D2D_RECT_F; BUTTONS],
    /// Clicks go to the window behind; holding Ctrl makes the keyboard grabbable (never together with interactive)
    click_through: bool,
    /// Ctrl is held (or a drag started with it is still going) while click-through is on
    grabbing: bool,
    /// Moves away when the mouse comes close (not while interactive, and not over the status bar)
    evade: bool,
    /// Evade move in progress: from and to top edge, and when it started
    evade_move: Option<(i32, i32, Instant)>,
    /// Typing by clicking and touching the keys is on
    interactive: bool,
    /// Drawn keys of the last frame, for hit testing in interactive mode (same order as the accessible keys)
    key_hits: Vec<(D2D_RECT_F, Scancode, bool)>,
    /// Keys held by a pointer (mouse, finger, pen), by pointer id
    held_by_pointer: HashMap<u32, Scancode>,
    /// Modifiers tapped on their own: they stay down until the next other key is released, so one pointer can type
    /// shifted or layer 3 characters
    latched: Vec<Scancode>,
    /// A modifier went down and no other key since: releasing it latches it
    latch_candidate: Option<Scancode>,
    /// The key that repeats while held (the last non-modifier pressed)
    repeating: Option<Scancode>,
    /// The button under the mouse
    hover: Option<usize>,
    /// Layer change in progress: the state faded from, and when the fade started
    fade: Option<(OskState, Instant)>,
    /// The keys of the last drawn frame, for screen readers
    accessible: Vec<AccessibleKey>,
    /// Created when a screen reader first asks
    uia_root: Option<IRawElementProviderSimple>,
}

/// The keyboard's state for screen readers
fn accessible_state() -> Option<AccessibleState> {
    with_osk(|osk| AccessibleState { name: window_title(osk.setup.language), keys: osk.accessible.clone(), invoke: Some(invoke_from_screen_reader), keyboard: false, focus: None, set_value: None })
}

/// The status bar buttons follow the keys in the accessible list
fn invoke_from_screen_reader(index: usize) {
    with_osk(|osk| {
        let first_button = osk.accessible.len().saturating_sub(BUTTONS);
        match index.checked_sub(first_button) {
            Some(BUTTON_SMALLER) => osk.scale(1.0 / SCALE_STEP, BUTTON_SMALLER),
            Some(BUTTON_LARGER) => osk.scale(SCALE_STEP, BUTTON_LARGER),
            Some(BUTTON_CLOSE) => osk.set_visible(false),
            Some(BUTTON_INTERACTIVE) => osk.set_interactive(!osk.interactive),
            Some(BUTTON_EVADE) => osk.set_evade(!osk.evade),
            Some(BUTTON_CLICK_THROUGH) => osk.set_click_through(!osk.click_through),
            Some(_) => {}
            // A key, in interactive mode: a tap
            None => {
                if let (true, Some(&(_, scan, modifier))) = (osk.interactive, osk.key_hits.get(index)) {
                    osk.press(MOUSE_POINTER, scan, modifier);
                    osk.release(MOUSE_POINTER);
                }
            }
        }
    });
}

fn window_title(language: Language) -> String {
    // The menu item without its access key marker
    text(language, Text::MenuOsk, &[]).replace('&', "")
}

/// What a screen reader says for a key: symbols of special keys as words, Neo modifiers by name
fn spoken_name(key: &KeyView, layout: Option<&Layout>, language: Language) -> String {
    let word = |id| text(language, id, &[]);
    if let Some(modifier) = layout.and_then(|layout| layout.modifiers.get(&key.scan)) {
        return match modifier.kind {
            ModKind::Shift => word(Text::KeyShift),
            ModKind::Mod3 => "Mod3".to_string(),
            ModKind::Mod4 => "Mod4".to_string(),
            _ => key.label.clone(),
        };
    }
    match (key.scan.code, key.label.as_str()) {
        (0x0E, _) => word(Text::KeyBackspace),
        (0x1C, _) => word(Text::KeyEnter),
        (0x0F, "↹" | "⇥" | "⭾") => word(Text::KeyTab),
        (0x39, "␣" | " ") => word(Text::KeySpace),
        _ => key.label.clone(),
    }
}

fn spoken_finger(key: &KeyView, language: Language) -> String {
    let Some(finger) = key.finger else { return String::new() };
    let name = text(
        language,
        match finger {
            Finger::Pinky => Text::SpokenPinky,
            Finger::Ring => Text::SpokenRing,
            Finger::Middle => Text::SpokenMiddle,
            Finger::Index => Text::SpokenIndex,
            Finger::Thumb => return text(language, Text::SpokenThumb, &[]),
        },
        &[],
    );
    text(language, if osk::left_hand(key.scan) { Text::SpokenLeft } else { Text::SpokenRight }, &[&name])
}

/// Duration of the cross-fade when the layer changes
const FADE: Duration = Duration::from_millis(80);
const FADE_TIMER: usize = 1;
/// Watches the mouse while the keyboard evades it, and drives the move animation
const EVADE_TIMER: usize = 2;
const EVADE_INTERVAL_MS: u32 = 40;
/// How close the mouse may come before the keyboard moves, in pixels at 96 DPI
const EVADE_MARGIN_96DPI: f32 = 16.0;
const EVADE_MOVE: Duration = Duration::from_millis(160);
/// Repeats a key held on the interactive keyboard, like a physical keyboard does
const REPEAT_TIMER: usize = 3;
/// Watches Ctrl while clicks go through, so the keyboard can be grabbed
const GRAB_TIMER: usize = 4;
const GRAB_INTERVAL_MS: u32 = 50;

/// Is "Animation effects" on in Windows' accessibility settings?
pub(crate) fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    // SAFETY: the buffer is a BOOL, as SPI_GETCLIENTAREAANIMATION expects
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut enabled).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_err() || enabled.as_bool()
}

impl Osk {
    fn create(setup: OskSetup, state: OskState) -> windows::core::Result<Osk> {
        // SAFETY: the class is registered with a valid window procedure before the window is created
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("KeykindOsk"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&class);
            let title = HSTRING::from(window_title(setup.language));
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("KeykindOsk"),
                &title,
                WS_POPUP | WS_THICKFRAME,
                0,
                0,
                100,
                100,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
            // The whole window is DWM frame, so the backdrop shows wherever nothing is drawn
            let margins = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let backdrop = DWMSBT_MAINWINDOW;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4);
        };
        let (d2d, dwrite) = crate::paint::factories()?;
        let mut osk = Osk {
            hwnd,
            setup,
            state,
            visible: false,
            dark: false,
            d2d,
            dwrite,
            target: None,
            target_renderer: crate::paint::renderer(),
            formats: None,
            buttons: [D2D_RECT_F::default(); BUTTONS],
            click_through: false,
            grabbing: false,
            evade: false,
            evade_move: None,
            hover: None,
            interactive: false,
            key_hits: Vec::new(),
            held_by_pointer: HashMap::new(),
            latched: Vec::new(),
            latch_candidate: None,
            repeating: None,
            fade: None,
            accessible: Vec::new(),
            uia_root: None,
        };
        osk.apply_appearance();
        osk.apply_window_style();
        if !osk.restore_placement() {
            osk.place_default();
        }
        Ok(osk)
    }

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        self.hover = None;
        if !visible {
            self.release_all();
        }
        self.update_evade_timer();
        self.update_grab_timer();
        VISIBILITY_LISTENER.with(|cell| {
            if let Some(listener) = cell.borrow().as_ref() {
                listener(visible);
            }
        });
        // SAFETY: plain FFI calls with our own window
        unsafe {
            if visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                self.redraw();
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    /// Starts a cross-fade from the current state, unless animations are off in Windows
    fn start_fade(&mut self) {
        if self.visible && animations_enabled() {
            self.fade = Some((self.state, Instant::now()));
            // SAFETY: our own window; about 60 frames per second
            unsafe { SetTimer(Some(self.hwnd), FADE_TIMER, 15, None) };
        }
    }

    fn redraw(&self) {
        if self.visible {
            // SAFETY: our own window
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        }
    }

    fn apply_appearance(&mut self) {
        self.dark = match self.setup.appearance {
            AppearanceSetting::System => !system_is_light(),
            AppearanceSetting::Light => false,
            AppearanceSetting::Dark => true,
        };
        let dark: BOOL = self.dark.into();
        // SAFETY: plain FFI call, the value is a BOOL
        let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4) };
    }

    fn dpi(&self) -> f32 {
        // SAFETY: plain FFI call
        (unsafe { GetDpiForWindow(self.hwnd) }).max(96) as f32
    }

    /// Centred at the bottom of the monitor's work area, like the D version
    /// Puts the window where it was last time, if that's still on a screen. Only the width is stored; the height
    /// follows from the aspect ratio, which can have changed (numpad, ortholinear).
    fn restore_placement(&mut self) -> bool {
        let Some(path) = &self.setup.window_file else { return false };
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
        let number = |key: &str| json.get(key).and_then(serde_json::Value::as_i64).and_then(|v| i32::try_from(v).ok());
        let (Some(left), Some(top), Some(width)) = (number("left"), number("top"), number("width")) else { return false };
        self.interactive = json.get("interactive").and_then(serde_json::Value::as_bool).unwrap_or(false);
        self.evade = json.get("evade").and_then(serde_json::Value::as_bool).unwrap_or(false);
        self.click_through = !self.interactive && json.get("clickThrough").and_then(serde_json::Value::as_bool).unwrap_or(false);
        self.apply_window_style();
        let height = self.height_for_width(width);
        let rect = RECT { left, top, right: left + width, bottom: top + height };
        // SAFETY: plain FFI calls with valid pointers and our own window
        unsafe {
            // Gone after a monitor was unplugged or the resolution changed: use the default place instead
            if MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_invalid() || width < 100 {
                return false;
            }
            SetWindowPos(self.hwnd, None, left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
        }
    }

    /// Remembers position and width for the next start
    fn save_placement(&self) {
        let Some(path) = &self.setup.window_file else { return };
        let mut rect = RECT::default();
        // SAFETY: our own window
        if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_err() {
            return;
        }
        let json = serde_json::json!({
            "left": rect.left,
            "top": rect.top,
            "width": rect.right - rect.left,
            "interactive": self.interactive,
            "evade": self.evade,
            "clickThrough": self.click_through,
        });
        if let Err(e) = std::fs::write(path, format!("{json:#}\n")) {
            debug_log!("Could not save the on-screen keyboard's position: {e}");
        }
    }

    fn place_default(&self) {
        let (units_w, units_h) = content_units(&self.setup.options);
        let scale = DEFAULT_UNIT_96DPI * self.dpi() / 96.0;
        let (width, height) = ((units_w * scale) as i32, (units_h * scale) as i32);
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let work = info.rcWork;
            let offset = (8.0 * self.dpi() / 96.0) as i32;
            let _ = SetWindowPos(
                self.hwnd,
                None,
                work.left + (work.right - work.left - width) / 2,
                work.bottom - height - offset,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Keeps the width and adapts the height, e.g. after the numpad was switched on
    fn fit_aspect_ratio(&self) {
        let mut rect = RECT::default();
        // SAFETY: plain FFI calls with our own window
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut rect);
            let height = self.height_for_width(rect.right - rect.left);
            let _ = SetWindowPos(self.hwnd, None, rect.left, rect.bottom - height, rect.right - rect.left, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Makes the keyboard larger or smaller by `factor` around the button with this index, so the button stays under
    /// the mouse and repeated clicks work. Stays on the screen.
    fn scale(&self, factor: f32, button: usize) {
        let mut rect = RECT::default();
        // SAFETY: plain FFI calls with our own window and valid pointers
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut rect);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let work = info.rcWork;
            let (units_w, _) = content_units(&self.setup.options);
            let min_width = (units_w * MIN_UNIT_96DPI * self.dpi() / 96.0) as i32;
            let max_width = (work.right - work.left).min(((work.bottom - work.top) as f32 * self.width_per_height()) as i32);
            let width = (((rect.right - rect.left) as f32 * factor).round() as i32).clamp(min_width, max_width.max(min_width));
            let height = self.height_for_width(width);
            // Everything inside scales with the window, so the anchor keeps its relative position
            let b = self.buttons[button];
            let (ax, ay) = (rect.left as f32 + (b.left + b.right) / 2.0, rect.top as f32 + (b.top + b.bottom) / 2.0);
            let actual = width as f32 / (rect.right - rect.left).max(1) as f32;
            let left = ((ax - (ax - rect.left as f32) * actual).round() as i32).clamp(work.left, (work.right - width).max(work.left));
            let top = ((ay - (ay - rect.top as f32) * actual).round() as i32).clamp(work.top, (work.bottom - height).max(work.top));
            let _ = SetWindowPos(self.hwnd, None, left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        // WM_SIZE can't redraw while the keyboard is borrowed here, and shrinking exposes nothing that Windows would
        // repaint on its own
        self.redraw();
        self.save_placement();
    }

    fn width_per_height(&self) -> f32 {
        let (units_w, units_h) = content_units(&self.setup.options);
        units_w / units_h
    }

    fn height_for_width(&self, width: i32) -> i32 {
        let (units_w, units_h) = content_units(&self.setup.options);
        (width as f32 * units_h / units_w).round() as i32
    }

    fn appearance(&self) -> Appearance {
        if self.dark { Appearance::Dark } else { Appearance::Light }
    }

    /// The plain colour Windows draws instead of Mica when transparency is off. Pressed keys are tinted over it.
    fn ground(&self) -> Rgba {
        if self.dark { Rgba::rgb(0x20, 0x20, 0x20) } else { Rgba::rgb(0xf3, 0xf3, 0xf3) }
    }

    // ─── Drawing ───────────────────────────────────────────────────────────────

    fn paint(&mut self) -> windows::core::Result<()> {
        let mut client = RECT::default();
        // SAFETY: our own window
        unsafe { GetClientRect(self.hwnd, &mut client)? };
        let size = D2D_SIZE_U { width: (client.right - client.left).max(1) as u32, height: (client.bottom - client.top).max(1) as u32 };
        // A new renderer was chosen (settings reloaded)
        if self.target_renderer != crate::paint::renderer() {
            self.target = None;
        }
        let target = match &self.target {
            Some(target) => {
                // SAFETY: valid render target
                unsafe { target.Resize(&size)? };
                target.clone()
            }
            None => {
                let properties = crate::paint::target_properties();
                let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: size, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
                // SAFETY: valid factory and properties
                let target = unsafe { self.d2d.CreateHwndRenderTarget(&properties, &hwnd_properties)? };
                self.target = Some(target.clone());
                self.target_renderer = crate::paint::renderer();
                target
            }
        };

        let layouts = Arc::clone(&self.setup.layouts);
        let layout = self.state.layout.and_then(|i| layouts.get(i));
        let mirror_map = Arc::clone(&self.setup.mirror_map);
        let input = SceneInput {
            layout,
            layer: self.state.layer.max(1),
            capslock: self.state.capslock,
            appearance: self.appearance(),
            ground: self.ground(),
            language: self.setup.language,
            pressed: self.state.pressed,
            mirror: self.state.mirroring.then_some(Mirror { key: self.setup.mirror_key, map: &mirror_map }),
        };
        let scene = osk::scene(&input, &self.setup.options);
        // The scene faded from, and how far the fade is (0 to 1). Only when the keys are the same, so a layout change
        // doesn't blend unrelated keys.
        let fade = self.fade.and_then(|(from, start)| {
            let progress = start.elapsed().as_secs_f32() / FADE.as_secs_f32();
            let old_layout = from.layout.and_then(|i| layouts.get(i));
            let old_mirror = from.mirroring.then_some(Mirror { key: self.setup.mirror_key, map: &mirror_map });
            let old_input = SceneInput { layout: old_layout, layer: from.layer.max(1), capslock: from.capslock, mirror: old_mirror, ..input };
            let old = osk::scene(&old_input, &self.setup.options);
            let same_keys = old.keys.len() == scene.keys.len() && old.keys.iter().zip(&scene.keys).all(|(a, b)| a.scan == b.scan);
            (progress < 1.0 && same_keys).then_some((old, progress))
        });
        if fade.is_none() && self.fade.take().is_some() {
            // SAFETY: our own window and timer
            let _ = unsafe { KillTimer(Some(self.hwnd), FADE_TIMER) };
        }
        let frame = Frame::new(&self.setup.options, size.width as f32, size.height as f32);
        let formats = self.formats(frame.unit)?;
        let (units_w, _) = content_units(&self.setup.options);
        let status = frame.status_rect(units_w);
        let layout_name = layout.map(|layout| layout.name.clone());
        let language = self.setup.language;
        let modifiers = layout.map(|layout| &layout.modifiers);
        self.key_hits = scene
            .keys
            .iter()
            .filter(|key| !key.label.trim().is_empty())
            .map(|key| {
                let r = frame.key_rect(key.x, key.y, key.w, key.h);
                (r, key.scan, modifiers.is_some_and(|m| m.contains_key(&key.scan)))
            })
            .collect();
        let interactive = self.interactive;
        self.accessible = scene
            .keys
            .iter()
            .filter(|key| !key.label.trim().is_empty())
            .map(|key| {
                let r = frame.key_rect(key.x, key.y, key.w, key.h);
                AccessibleKey {
                    id: format!("key-{}", key.scan),
                    name: spoken_name(key, layout, language),
                    description: spoken_finger(key, language),
                    status: if key.held { text(language, Text::SpokenHeld, &[]) } else { String::new() },
                    left: r.left,
                    top: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                    invokable: interactive,
                    value: None,
                }
            })
            .collect();

        // SAFETY: drawing between BeginDraw and EndDraw on a valid target
        let result = unsafe {
            target.BeginDraw();
            target.Clear(Some(&color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })));
            let rt: &ID2D1RenderTarget = &target;
            self.buttons = draw_status(rt, &self.dwrite, &formats[2], &scene, status, layout_name.as_deref(), &self.state, self.setup.language, self.dark, self.hover, self.interactive, self.evade, &self.setup.evade_hotkey, (self.click_through, self.grabbing))?;
            for header in &scene.headers {
                draw_header(rt, &formats[3], &frame, header, self.setup.language)?;
            }
            for (i, key) in scene.keys.iter().enumerate() {
                let from = fade.as_ref().map(|(old, progress)| (&old.keys[i], *progress));
                draw_key(rt, &self.d2d, &formats, &frame, key, from)?;
            }
            draw_split(rt, &frame, &scene)?;
            target.EndDraw(None, None)
        };
        let buttons = [Text::OskSmaller, Text::OskLarger, Text::OskClose, Text::OskInteractive, Text::OskEvade, Text::OskClickThrough];
        for (i, (rect, name)) in self.buttons.iter().zip(buttons).enumerate() {
            self.accessible.push(AccessibleKey {
                id: format!("button-{i}"),
                name: text(language, name, &[]),
                description: String::new(),
                status: String::new(),
                left: rect.left,
                top: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
                invokable: true,
                value: None,
            });
        }
        if result.is_err() {
            // The device was lost (e.g. driver update): recreate everything on the next paint
            self.target = None;
        }
        result
    }

    fn formats(&mut self, unit: f32) -> windows::core::Result<[IDWriteTextFormat; 4]> {
        if let Some((cached, formats)) = &self.formats {
            if (*cached - unit).abs() < 0.01 {
                return Ok(formats.clone());
            }
        }
        let make = |size: f32| -> windows::core::Result<IDWriteTextFormat> {
            // SAFETY: valid factory and strings
            unsafe {
                let format = self.dwrite.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(format)
            }
        };
        let formats = [make(0.45 * unit)?, make(0.30 * unit)?, make(0.27 * unit)?, make(0.22 * unit)?];
        self.formats = Some((unit, formats.clone()));
        Ok(formats)
    }

    // ─── Input ─────────────────────────────────────────────────────────────────

    fn hit_test(&self, screen: POINT) -> LRESULT {
        let mut rect = RECT::default();
        // SAFETY: our own window
        let _ = unsafe { GetWindowRect(self.hwnd, &mut rect) };
        let (x, y) = (screen.x - rect.left, screen.y - rect.top);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let grab = (GRAB_96DPI as f32 * self.dpi() / 96.0) as i32;
        let (left, right, top, bottom) = (x < grab, x >= w - grab, y < grab, y >= h - grab);
        let hit = match (left, right, top, bottom) {
            (true, _, true, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTLEFT,
            (_, true, ..) => HTRIGHT,
            (_, _, true, _) => HTTOP,
            (.., true) => HTBOTTOM,
            _ if self.button_at(x as f32, y as f32).is_some() => HTCLIENT,
            _ if self.interactive && self.key_at(x as f32, y as f32).is_some() => HTCLIENT,
            // Everything else drags the window
            _ => HTCAPTION,
        };
        LRESULT(hit as isize)
    }

    fn button_at(&self, x: f32, y: f32) -> Option<usize> {
        self.buttons.iter().position(|rect| contains(*rect, x, y))
    }

    fn key_at(&self, x: f32, y: f32) -> Option<(Scancode, bool)> {
        self.key_hits.iter().find(|(rect, _, _)| contains(*rect, x, y)).map(|(_, scan, modifier)| (*scan, *modifier))
    }

    /// Below full opacity the window is layered and Windows blends it as a whole (like Windows Terminal's opacity),
    /// which works with transparency effects off too. Click-through adds WS_EX_TRANSPARENT, which only lets clicks
    /// through on layered windows. Fully opaque windows without click-through stay unlayered.
    fn apply_window_style(&self) {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED, WS_EX_TRANSPARENT};
        let opacity = self.setup.opacity.clamp(keykind_core::config::MIN_OSK_OPACITY, 1.0);
        let transparent = self.click_through && !self.grabbing;
        let layered = opacity < 1.0 || transparent;
        // SAFETY: our own window
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let mut wanted = style & !((WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize);
            if layered {
                wanted |= WS_EX_LAYERED.0 as isize;
            }
            if transparent {
                wanted |= WS_EX_TRANSPARENT.0 as isize;
            }
            if wanted != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, wanted);
            }
            if layered {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), (opacity * 255.0).round() as u8, LWA_ALPHA);
            }
        }
    }

    fn set_click_through(&mut self, click_through: bool) {
        self.click_through = click_through;
        if click_through && self.interactive {
            self.interactive = false;
            self.release_all();
        }
        self.grabbing = false;
        self.apply_window_style();
        self.update_grab_timer();
        self.save_placement();
        self.redraw();
    }

    fn update_grab_timer(&self) {
        // SAFETY: our own window and timer
        unsafe {
            if self.click_through && self.visible {
                SetTimer(Some(self.hwnd), GRAB_TIMER, GRAB_INTERVAL_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), GRAB_TIMER);
            }
        }
    }

    /// Called by the timer while clicks go through: Ctrl makes the keyboard grabbable, and it stays so until the
    /// mouse button of a drag started with Ctrl is released
    fn grab_tick(&mut self) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON};
        // SAFETY: plain FFI calls
        let (ctrl, button) = unsafe { (GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0, GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0) };
        let grabbing = ctrl || (self.grabbing && button);
        if grabbing != self.grabbing {
            self.grabbing = grabbing;
            self.apply_window_style();
            self.redraw();
        }
    }

    fn set_interactive(&mut self, interactive: bool) {
        self.interactive = interactive;
        if interactive && self.click_through {
            self.click_through = false;
            self.grabbing = false;
            self.apply_window_style();
            self.update_grab_timer();
        }
        if !interactive {
            self.release_all();
        }
        self.save_placement();
        self.redraw();
    }

    fn set_evade(&mut self, evade: bool) {
        self.evade = evade;
        self.update_evade_timer();
        self.save_placement();
        self.redraw();
    }

    fn update_evade_timer(&mut self) {
        // SAFETY: our own window and timer
        unsafe {
            if self.evade && self.visible {
                SetTimer(Some(self.hwnd), EVADE_TIMER, EVADE_INTERVAL_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), EVADE_TIMER);
                self.evade_move = None;
            }
        }
    }

    /// Called by the timer: continues a move, or starts one when the mouse comes close. Over the status bar the
    /// keyboard stays, so its buttons and the drag area remain reachable; same while a mouse button is held.
    fn evade_tick(&mut self) {
        let mut rect = RECT::default();
        let mut cursor = POINT::default();
        // SAFETY: plain FFI calls with valid pointers and our own window
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut rect);
            let _ = GetCursorPos(&mut cursor);
        }
        if let Some((from, to, start)) = self.evade_move {
            let t = (start.elapsed().as_secs_f32() / EVADE_MOVE.as_secs_f32()).min(1.0);
            // Ease out: fast start, gentle stop
            let eased = 1.0 - (1.0 - t).powi(3);
            let top = from + ((to - from) as f32 * eased).round() as i32;
            // SAFETY: our own window
            let _ = unsafe { SetWindowPos(self.hwnd, None, rect.left, top, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE) };
            if t >= 1.0 {
                self.evade_move = None;
                self.save_placement();
            }
            return;
        }
        // SAFETY: plain FFI call
        let button_held = unsafe { GetKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        if self.interactive || button_held {
            return;
        }
        let margin = (EVADE_MARGIN_96DPI * self.dpi() / 96.0) as i32;
        let near = cursor.x >= rect.left - margin && cursor.x < rect.right + margin && cursor.y >= rect.top - margin && cursor.y < rect.bottom + margin;
        let status = self.status_bar_bottom();
        let over_status_bar = cursor.x >= rect.left && cursor.x < rect.right && cursor.y >= rect.top && cursor.y < rect.top + status;
        if !near || over_status_bar {
            return;
        }
        // To the other half of the screen, keeping the horizontal position
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: valid pointer
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
        let work = info.rcWork;
        let height = rect.bottom - rect.top;
        let offset = (8.0 * self.dpi() / 96.0) as i32;
        let in_lower_half = (rect.top + rect.bottom) / 2 > (work.top + work.bottom) / 2;
        let to = if in_lower_half { work.top + offset } else { work.bottom - height - offset };
        // Nowhere to go (the keyboard fills the screen) or the mouse would be under it again
        if to == rect.top || (cursor.y >= to - margin && cursor.y < to + height + margin) {
            return;
        }
        if animations_enabled() {
            self.evade_move = Some((rect.top, to, Instant::now()));
            // SAFETY: our own window and timer; smooth while moving
            unsafe { SetTimer(Some(self.hwnd), EVADE_TIMER, 15, None) };
        } else {
            // SAFETY: our own window
            let _ = unsafe { SetWindowPos(self.hwnd, None, rect.left, to, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE) };
            self.save_placement();
        }
    }

    /// Height of the status bar from the window's top edge, in pixels
    fn status_bar_bottom(&self) -> i32 {
        self.buttons.iter().map(|b| b.bottom).fold(0.0, f32::max).round() as i32 + (6.0 * self.dpi() / 96.0) as i32
    }

    /// A pointer went down on a key
    fn press(&mut self, pointer: u32, scan: Scancode, modifier: bool) {
        if let Some(previous) = self.held_by_pointer.remove(&pointer) {
            send_key(previous, false);
        }
        // Tapping a latched modifier again releases it
        if let Some(i) = self.latched.iter().position(|latched| *latched == scan) {
            self.latched.remove(i);
            send_key(scan, false);
            return;
        }
        self.latch_candidate = modifier.then_some(scan);
        self.held_by_pointer.insert(pointer, scan);
        send_key(scan, true);
        if !modifier {
            self.start_repeat(scan);
        }
    }

    /// After the keyboard delay from the Windows settings, the key repeats at the keyboard speed from there
    fn start_repeat(&mut self, scan: Scancode) {
        self.repeating = Some(scan);
        let mut delay = 1u32;
        // SAFETY: valid out pointer of the documented size; 0 to 3 means 250 to 1000 ms
        let _ = unsafe { SystemParametersInfoW(SPI_GETKEYBOARDDELAY, 0, Some((&raw mut delay).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        // SAFETY: our own window and timer
        unsafe { SetTimer(Some(self.hwnd), REPEAT_TIMER, 250 * (delay.min(3) + 1), None) };
    }

    /// Called by the timer: sends the held key again and continues at the repeat rate
    fn repeat(&mut self) {
        let Some(scan) = self.repeating.filter(|scan| self.held_by_pointer.values().any(|held| held == scan)) else {
            self.stop_repeat();
            return;
        };
        send_key(scan, true);
        let mut speed = 31u32;
        // SAFETY: valid out pointer; 0 to 31 means about 2.5 to 30 repetitions per second
        let _ = unsafe { SystemParametersInfoW(SPI_GETKEYBOARDSPEED, 0, Some((&raw mut speed).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        let per_second = 2.5 + speed.min(31) as f32 * (27.5 / 31.0);
        // SAFETY: our own window and timer (replaces the delay with the rate)
        unsafe { SetTimer(Some(self.hwnd), REPEAT_TIMER, (1000.0 / per_second) as u32, None) };
    }

    fn stop_repeat(&mut self) {
        if self.repeating.take().is_some() {
            // SAFETY: our own window and timer
            let _ = unsafe { KillTimer(Some(self.hwnd), REPEAT_TIMER) };
        }
    }

    /// The pointer that pressed a key went up (or was lost)
    fn release(&mut self, pointer: u32) {
        let Some(scan) = self.held_by_pointer.remove(&pointer) else { return };
        if self.repeating == Some(scan) {
            self.stop_repeat();
        }
        let modifier = self.key_hits.iter().any(|(_, s, m)| *s == scan && *m);
        if modifier && self.latch_candidate == Some(scan) {
            // Tapped on its own: stays down for the next key
            self.latch_candidate = None;
            self.latched.push(scan);
            return;
        }
        send_key(scan, false);
        if !modifier {
            for latched in std::mem::take(&mut self.latched) {
                send_key(latched, false);
            }
        }
    }

    fn release_all(&mut self) {
        self.stop_repeat();
        for (_, scan) in std::mem::take(&mut self.held_by_pointer) {
            send_key(scan, false);
        }
        for scan in std::mem::take(&mut self.latched) {
            send_key(scan, false);
        }
        self.latch_candidate = None;
    }

    /// Keeps the aspect ratio while the user resizes
    fn sizing(&self, edge: u32, rect: &mut RECT) {
        let (units_w, units_h) = content_units(&self.setup.options);
        let vertical = matches!(edge, WMSZ_TOP | WMSZ_BOTTOM);
        if vertical {
            let width = ((rect.bottom - rect.top) as f32 * units_w / units_h).round() as i32;
            rect.right = rect.left + width;
        } else {
            let height = self.height_for_width(rect.right - rect.left);
            if matches!(edge, WMSZ_TOPLEFT | WMSZ_TOPRIGHT) {
                rect.top = rect.bottom - height;
            } else {
                rect.bottom = rect.top + height;
            }
        }
    }
}

fn contains(rect: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

// ─── Drawing ───────────────────────────────────────────────────────────────────

/// Draws a key. During a layer change `from` is the same key before the change and the fade's progress: colours blend
/// and the old label fades out while the new one fades in.
unsafe fn draw_key(
    rt: &ID2D1RenderTarget,
    d2d: &ID2D1Factory,
    formats: &[IDWriteTextFormat; 4],
    frame: &Frame,
    key: &KeyView,
    from: Option<(&KeyView, f32)>,
) -> windows::core::Result<()> {
    let blended;
    let key = match from {
        Some((old, t)) => {
            blended = KeyView { fill: old.fill.mix(key.fill, t), border: old.border.mix(key.border, t), ..key.clone() };
            &blended
        }
        None => key,
    };
    let u = frame.unit;
    let pad = osk::PADDING * u;
    let radius = osk::CORNER_RADIUS * u;
    let outer = frame.key_rect(key.x, key.y, key.w, key.h);
    let inner = D2D_RECT_F { left: outer.left + pad, top: outer.top + pad, right: outer.right - pad, bottom: outer.bottom - pad };
    let format = if key.label.chars().count() > 2 { &formats[1] } else { &formats[0] };

    // SAFETY: valid render target inside BeginDraw
    unsafe {
        let label_rect = match key.shape {
            Shape::Rect => {
                rounded(rt, inner, radius, key.fill, Some(key.border))?;
                inner
            }
            Shape::IsoReturn => {
                // Union of the upper part (full width, first row) and the lower part (narrower, both rows)
                let upper = frame.key_rect(key.x, key.y, key.w, 1.0);
                let lower = frame.key_rect(key.x + 0.25, key.y, key.w - 0.25, key.h);
                let rr = |r: D2D_RECT_F| D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: r.left + pad, top: r.top + pad, right: r.right - pad, bottom: r.bottom - pad },
                    radiusX: radius,
                    radiusY: radius,
                };
                let a: ID2D1Geometry = d2d.CreateRoundedRectangleGeometry(&rr(upper))?.into();
                let b: ID2D1Geometry = d2d.CreateRoundedRectangleGeometry(&rr(lower))?.into();
                let path = d2d.CreatePathGeometry()?;
                let sink = path.Open()?;
                a.CombineWithGeometry(&b, D2D1_COMBINE_MODE_UNION, None, 0.25, &sink)?;
                sink.Close()?;
                rt.FillGeometry(&path, &rt.CreateSolidColorBrush(&color(key.fill), None)?, None);
                rt.DrawGeometry(&path, &rt.CreateSolidColorBrush(&color(key.border), None)?, 1.0, None);
                D2D_RECT_F { left: lower.left, top: lower.top + 0.5 * u, right: lower.right, bottom: lower.top + 1.5 * u }
            }
        };

        match key.mark {
            Some(Mark::Bar(c)) => {
                let bar = D2D_RECT_F { left: inner.left + radius * 0.6, top: inner.bottom - 0.065 * u, right: inner.right - radius * 0.6, bottom: inner.bottom };
                rt.FillRectangle(&bar, &rt.CreateSolidColorBrush(&color(c), None)?);
            }
            Some(Mark::Nub(c)) => {
                let cx = (inner.left + inner.right) / 2.0;
                let nub = D2D_RECT_F { left: cx - 0.15 * u, top: inner.bottom - 0.19 * u, right: cx + 0.15 * u, bottom: inner.bottom - 0.125 * u };
                rounded(rt, nub, 0.03 * u, c, None)?;
            }
            Some(Mark::Ring(c)) => {
                let width = 0.055 * u;
                let ring = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: inner.left + width / 2.0, top: inner.top + width / 2.0, right: inner.right - width / 2.0, bottom: inner.bottom - width / 2.0 },
                    radiusX: radius,
                    radiusY: radius,
                };
                rt.DrawRoundedRectangle(&ring, &rt.CreateSolidColorBrush(&color(c), None)?, width, None);
            }
            None => {}
        }

        match from {
            Some((old, t)) if old.label != key.label || old.label_color != key.label_color => {
                let old_format = if old.label.chars().count() > 2 { &formats[1] } else { &formats[0] };
                label(rt, old_format, &old.label, label_rect, old.label_color.with_alpha(old.label_color.a * (1.0 - t)))?;
                label(rt, format, &key.label, label_rect, key.label_color.with_alpha(key.label_color.a * t))?;
            }
            _ => label(rt, format, &key.label, label_rect, key.label_color)?,
        }
        if key.underline {
            let cx = (label_rect.left + label_rect.right) / 2.0;
            let y = (label_rect.top + label_rect.bottom) / 2.0 + 0.24 * u;
            let line = D2D_RECT_F { left: cx - 0.14 * u, top: y, right: cx + 0.14 * u, bottom: y + 0.045 * u };
            rt.FillRectangle(&line, &rt.CreateSolidColorBrush(&color(key.label_color), None)?);
        }
    }
    Ok(())
}

unsafe fn draw_header(rt: &ID2D1RenderTarget, format: &IDWriteTextFormat, frame: &Frame, header: &osk::Header, language: Language) -> windows::core::Result<()> {
    let u = frame.unit;
    let keys = frame.key_rect(header.x, 0.0, header.w, 1.0);
    let rect = D2D_RECT_F { left: keys.left + osk::PADDING * u, top: keys.top - HEADERS * u, right: keys.right - osk::PADDING * u, bottom: keys.top - 0.05 * u };
    let name = text(
        language,
        match header.finger {
            Finger::Pinky => Text::FingerPinky,
            Finger::Ring => Text::FingerRing,
            Finger::Middle => Text::FingerMiddle,
            Finger::Index | Finger::Thumb => Text::FingerIndex,
        },
        &[],
    );
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        let text_rect = D2D_RECT_F { bottom: rect.bottom - 0.08 * u, ..rect };
        label(rt, format, &name, text_rect, header.text_color)?;
        let bar = D2D_RECT_F { top: rect.bottom - 0.065 * u, ..rect };
        rt.FillRectangle(&bar, &rt.CreateSolidColorBrush(&color(header.bar), None)?);
    }
    Ok(())
}

/// Status bar: layout name, layer, Mod4 lock and one-handed mode as chips, and buttons to make the keyboard smaller
/// or larger and to close it. Returns the buttons' rectangles.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_status(
    rt: &ID2D1RenderTarget,
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    scene: &Scene,
    rect: D2D_RECT_F,
    layout_name: Option<&str>,
    state: &OskState,
    language: Language,
    dark: bool,
    hover: Option<usize>,
    interactive: bool,
    evade: bool,
    evade_hotkey: &str,
    (click_through, grabbing): (bool, bool),
) -> windows::core::Result<[D2D_RECT_F; BUTTONS]> {
    let height = rect.bottom - rect.top;
    let neutral = if dark { Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.10) } else { Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.06) };
    let mut chips: Vec<(String, Rgba, Rgba)> = Vec::new();
    if let Some(name) = layout_name {
        chips.push((name.to_string(), neutral, scene.text));
    }
    chips.push((text(language, Text::OskLayer, &[&state.layer.max(1)]), scene.accent, scene.accent_text));
    if state.mod4_lock {
        chips.push((text(language, Text::OskMod4Lock, &[]), Rgba::oklch(0.4966, 0.1286, 49.39), Rgba::oklch(1.0, 0.0, 0.0)));
    }
    if state.one_handed {
        // Accent while the mirror key is held, like a held modifier
        let (fill, fg) = if state.mirroring { (scene.accent, scene.accent_text) } else { (neutral, scene.text) };
        chips.push((text(language, Text::FlyoutOneHanded, &[]), fill, fg));
    }
    // How to grab the keyboard while clicks go through; accent while Ctrl is held
    if click_through {
        let (fill, fg) = if grabbing { (scene.accent, scene.accent_text) } else { (neutral, scene.text) };
        chips.push((text(language, Text::OskClickThroughHint, &[]), fill, fg));
    }

    let mut x = rect.left;
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        for (caption, fill, fg) in &chips {
            let width = measure(dwrite, format, caption)? + height * 0.9;
            let chip = D2D_RECT_F { left: x, top: rect.top, right: x + width, bottom: rect.bottom };
            rounded(rt, chip, height / 2.0, *fill, None)?;
            label(rt, format, caption, chip, *fg)?;
            x += width + height * 0.3;
        }
        // − and + form one size control on a pill; × stands apart like a title bar's close button
        let width = height * 1.25;
        let gap = height * 0.45;
        let close = D2D_RECT_F { left: rect.right - width, ..rect };
        let larger = D2D_RECT_F { left: close.left - gap - width, right: close.left - gap, ..rect };
        let smaller = D2D_RECT_F { left: larger.left - width, right: larger.left, ..rect };
        let pill = D2D_RECT_F { left: smaller.left, right: larger.right, ..rect };
        // "Klickbar": typing by clicking and touching the keys, accent while on
        let toggle_text = text(language, Text::OskInteractive, &[]);
        let toggle_width = measure(dwrite, format, &toggle_text)? + height * 0.9;
        let toggle = D2D_RECT_F { left: smaller.left - gap - toggle_width, right: smaller.left - gap, ..rect };
        let (toggle_fill, toggle_fg) = if interactive { (scene.accent, scene.accent_text) } else { (neutral, scene.text) };
        rounded(rt, toggle, height / 2.0, if hover == Some(BUTTON_INTERACTIVE) && !interactive { neutral.with_alpha(neutral.a * 2.0) } else { toggle_fill }, None)?;
        label(rt, format, &toggle_text, toggle, toggle_fg)?;
        // "Ausweichen": moves away from the mouse, accent while on
        // with its shortcut after the caption, a little quieter (like the flyout's tiles)
        let evade_text = text(language, Text::OskEvade, &[]);
        let caption_width = measure(dwrite, format, &evade_text)?;
        let shortcut_width = if evade_hotkey.is_empty() { 0.0 } else { measure(dwrite, format, evade_hotkey)? + height * 0.35 };
        let evade_width = caption_width + shortcut_width + height * 0.9;
        let evade_rect = D2D_RECT_F { left: toggle.left - height * 0.3 - evade_width, right: toggle.left - height * 0.3, ..rect };
        let (evade_fill, evade_fg) = if evade { (scene.accent, scene.accent_text) } else { (neutral, scene.text) };
        rounded(rt, evade_rect, height / 2.0, if hover == Some(BUTTON_EVADE) && !evade { neutral.with_alpha(neutral.a * 2.0) } else { evade_fill }, None)?;
        let caption_rect = D2D_RECT_F { left: evade_rect.left + height * 0.45, right: evade_rect.left + height * 0.45 + caption_width, ..rect };
        label(rt, format, &evade_text, caption_rect, evade_fg)?;
        if !evade_hotkey.is_empty() {
            let shortcut_rect = D2D_RECT_F { left: caption_rect.right + height * 0.35, right: evade_rect.right - height * 0.45, ..rect };
            label(rt, format, evade_hotkey, shortcut_rect, evade_fg.with_alpha(0.7))?;
        }
        // "Durchklicken": clicks go to the window behind, accent while on
        let through_text = text(language, Text::OskClickThrough, &[]);
        let through_width = measure(dwrite, format, &through_text)? + height * 0.9;
        let through = D2D_RECT_F { left: evade_rect.left - height * 0.3 - through_width, right: evade_rect.left - height * 0.3, ..rect };
        let (through_fill, through_fg) = if click_through { (scene.accent, scene.accent_text) } else { (neutral, scene.text) };
        rounded(rt, through, height / 2.0, if hover == Some(BUTTON_CLICK_THROUGH) && !click_through { neutral.with_alpha(neutral.a * 2.0) } else { through_fill }, None)?;
        label(rt, format, &through_text, through, through_fg)?;
        rounded(rt, pill, height / 2.0, neutral, None)?;
        let divider = rt.CreateSolidColorBrush(&color(scene.text.with_alpha(0.25)), None)?;
        rt.DrawLine(Vector2 { X: larger.left, Y: rect.top + height * 0.25 }, Vector2 { X: larger.left, Y: rect.bottom - height * 0.25 }, &divider, 1.0, None);
        for (i, (glyph, rect)) in ["−", "+", "✕"].into_iter().zip([smaller, larger, close]).enumerate() {
            let hovered = hover == Some(i);
            let fg = match (hovered, i) {
                (true, BUTTON_CLOSE) => {
                    rounded(rt, rect, height * 0.25, Rgba::oklch(0.5361, 0.1912, 30.07), None)?;
                    Rgba::oklch(1.0, 0.0, 0.0)
                }
                (true, _) => {
                    // The hovered half of the pill gets darker (lighter in dark mode)
                    rounded(rt, rect, height / 2.0, neutral, None)?;
                    scene.text
                }
                _ => scene.text,
            };
            label(rt, format, glyph, rect, fg)?;
        }
        Ok([smaller, larger, close, toggle, evade_rect, through])
    }
}

/// The thin line between the left and right hand's keys
unsafe fn draw_split(rt: &ID2D1RenderTarget, frame: &Frame, scene: &Scene) -> windows::core::Result<()> {
    let point = |(x, y): (f32, f32)| {
        let r = frame.key_rect(x, y, 0.0, 0.0);
        Vector2 { X: r.left, Y: r.top }
    };
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        let brush = rt.CreateSolidColorBrush(&color(scene.text.with_alpha(0.45)), None)?;
        let width = (0.035 * frame.unit).max(1.0);
        for pair in scene.split.windows(2) {
            rt.DrawLine(point(pair[0]), point(pair[1]), &brush, width, None);
        }
    }
    Ok(())
}

// ─── Window procedure ──────────────────────────────────────────────────────────

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // The whole window is client area: no frame, the backdrop goes to the edges
        WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0),
        WM_NCHITTEST => {
            let point = POINT { x: i32::from(lparam.0 as u16 as i16), y: i32::from((lparam.0 >> 16) as u16 as i16) };
            if let Some(hit) = with_osk(|osk| osk.hit_test(point)) {
                return hit;
            }
        }
        // A screen reader asks for the keyboard's accessibility tree
        WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
            let root = with_osk(|osk| osk.uia_root.get_or_insert_with(|| uia::Root::create(hwnd, accessible_state)).clone());
            if let Some(root) = root {
                // SAFETY: answers WM_GETOBJECT with our provider
                return unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) };
            }
        }
        // Never take the focus from the window the user types in
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SIZING => {
            // SAFETY: for WM_SIZING, lparam points to the proposed window rectangle
            let rect = unsafe { &mut *(lparam.0 as *mut RECT) };
            with_osk(|osk| osk.sizing(wparam.0 as u32, rect));
            return LRESULT(1);
        }
        WM_SIZE => {
            with_osk(|osk| osk.redraw());
        }
        // The user finished dragging or resizing
        WM_EXITSIZEMOVE => {
            with_osk(|osk| osk.save_placement());
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: standard paint cycle on our own window
            unsafe {
                BeginPaint(hwnd, &mut paint);
                #[cfg(debug_assertions)]
                let started = Instant::now();
                with_osk(|osk| {
                    if let Err(e) = osk.paint() {
                        debug_log!("Could not draw the on-screen keyboard: {e}");
                    }
                });
                #[cfg(debug_assertions)]
                PAINT_STATS.with(|cell| {
                    let (frames, total, longest) = cell.get();
                    let took = started.elapsed();
                    cell.set((frames + 1, total + took, longest.max(took)));
                });
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            with_osk(|osk| osk.redraw());
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == GRAB_TIMER => {
            with_osk(Osk::grab_tick);
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == REPEAT_TIMER => {
            with_osk(Osk::repeat);
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == EVADE_TIMER => {
            with_osk(|osk| {
                let moving = osk.evade_move.is_some();
                osk.evade_tick();
                // Back to the slow watch interval after a move
                if moving && osk.evade_move.is_none() {
                    osk.update_evade_timer();
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_osk(|osk| {
                if let (true, None, Some((scan, modifier))) = (osk.interactive, osk.button_at(x, y), osk.key_at(x, y)) {
                    osk.press(MOUSE_POINTER, scan, modifier);
                    // SAFETY: our own window; keeps the release even if the mouse leaves the key
                    unsafe { SetCapture(hwnd) };
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_osk(|osk| {
                if osk.held_by_pointer.contains_key(&MOUSE_POINTER) {
                    osk.release(MOUSE_POINTER);
                    // SAFETY: plain FFI call
                    let _ = unsafe { ReleaseCapture() };
                    return;
                }
                match osk.button_at(x, y) {
                    Some(BUTTON_SMALLER) => osk.scale(1.0 / SCALE_STEP, BUTTON_SMALLER),
                    Some(BUTTON_LARGER) => osk.scale(SCALE_STEP, BUTTON_LARGER),
                    Some(BUTTON_CLOSE) => osk.set_visible(false),
                    Some(BUTTON_INTERACTIVE) => osk.set_interactive(!osk.interactive),
                    Some(BUTTON_EVADE) => osk.set_evade(!osk.evade),
                    Some(BUTTON_CLICK_THROUGH) => osk.set_click_through(!osk.click_through),
                    _ => {}
                }
            });
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_osk(|osk| osk.release(MOUSE_POINTER));
        }
        // Touch and pen: every finger is its own pointer, so one finger can hold M3 while another taps. The mouse is
        // left to the messages above.
        WM_POINTERDOWN | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {
            let pointer = u32::from(wparam.0 as u16);
            let mut kind = POINTER_INPUT_TYPE::default();
            // SAFETY: plain FFI call with a valid out pointer
            let is_mouse = unsafe { GetPointerType(pointer, &mut kind) }.is_ok() && kind == PT_MOUSE;
            if !is_mouse {
                let mut point = POINT { x: i32::from(lparam.0 as u16 as i16), y: i32::from((lparam.0 >> 16) as u16 as i16) };
                // SAFETY: our own window
                let _ = unsafe { ScreenToClient(hwnd, &mut point) };
                let handled = with_osk(|osk| match msg {
                    WM_POINTERDOWN => match (osk.interactive, osk.key_at(point.x as f32, point.y as f32)) {
                        (true, Some((scan, modifier))) => {
                            osk.press(pointer, scan, modifier);
                            true
                        }
                        _ => false,
                    },
                    _ => {
                        let held = osk.held_by_pointer.contains_key(&pointer);
                        osk.release(pointer);
                        held
                    }
                });
                if handled == Some(true) {
                    return LRESULT(0);
                }
            }
        }
        // Only the buttons are client area, so mouse moves arrive only over them
        WM_MOUSEMOVE => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_osk(|osk| {
                let hover = osk.button_at(x, y);
                if hover != osk.hover {
                    let tracking = osk.hover.is_some();
                    osk.hover = hover;
                    if hover.is_some() && !tracking {
                        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        // SAFETY: valid structure for our own window
                        let _ = unsafe { TrackMouseEvent(&mut track) };
                    }
                    osk.redraw();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_osk(|osk| {
                if osk.hover.is_some() {
                    osk.hover = None;
                    osk.redraw();
                }
            });
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            // SAFETY: for WM_DPICHANGED, lparam points to the suggested window rectangle
            let r = unsafe { &*(lparam.0 as *const RECT) };
            // SAFETY: our own window
            let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
            return LRESULT(0);
        }
        // "ImmersiveColorSet": light or dark changed
        // SAFETY: for WM_SETTINGCHANGE, a non-null lparam points to a null-terminated string
        WM_SETTINGCHANGE if lparam.0 != 0 && unsafe { PCWSTR(lparam.0 as *const u16).to_string() }.is_ok_and(|s| s == "ImmersiveColorSet") => {
            with_osk(|osk| {
                osk.apply_appearance();
                osk.redraw();
            });
        }
        // Alt+F4 and WM_CLOSE from other programs only hide the keyboard (#103)
        WM_CLOSE => {
            with_osk(|osk| osk.set_visible(false));
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
