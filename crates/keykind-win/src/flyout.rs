//! The tray flyout (approved design B, "slim header with switch"), opened by a left click on the tray icon.
//!
//! A small Direct2D window with Acrylic behind it, like Windows' own quick settings: a slim header with the name, the
//! active layout, layer and Mod4 lock, and the on/off switch (its hotkey in the tooltip); tiles below it, the keyboard
//! layout as a split tile whose arrow opens the layout page (standalone mode only), the on-screen keyboard and
//! one-handed mode; a footer band with the settings and quitting. The layout page (approved design "Layout wählen",
//! variant B with a search field) has a search field and the layouts in collapsible groups that scroll on their own.
//! Unlike the OSK it takes the focus, so it works with the keyboard (Tab, arrows, Enter, Space, Esc, typing to
//! search), and it closes when it loses the focus. Screen readers can read and press every control and type into the
//! search field. Actions are posted to the tray window, which handles them like its menu commands. Lives on the UI
//! thread.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use keykind_core::layout::LayoutGroup;
use keykind_core::localization::{text, Language, Text};
use keykind_core::osk::Rgba;
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ScreenToClient, ValidateRect, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW,
    TTM_POP, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DELETE, VK_DOWN, VK_END,
    VK_CONTROL, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow, CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT,
    COMPOSITIONFORM,
};
use windows::Win32::UI::Input::Pointer::GetPointerType;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowPos, ShowWindow, CW_USEDEFAULT, HWND_TOPMOST, IDC_ARROW, POINTER_INPUT_TYPE, PT_PEN, PT_TOUCH, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_HIDE, WA_INACTIVE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_GETOBJECT, WM_IME_COMPOSITION, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE, WM_SETTINGCHANGE,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::paint::{color, label, measure, rounded, wide};
use crate::uia::{self, AccessibleKey, AccessibleState};

// ─── Interface ─────────────────────────────────────────────────────────────────

/// Posted to the tray window, `WPARAM` is a [`FlyoutAction::code`]
pub const WM_FLYOUT_ACTION: u32 = WM_APP + 17;

/// Posted to the flyout itself: tell screen readers that the focus moved to the control `WPARAM`, once the flyout's
/// state isn't borrowed any more (UI Automation may ask for it while the event is raised)
const WM_FOCUS_EVENT: u32 = WM_APP + 18;

/// Posted to the flyout by the frame clock once per screen refresh while it slides
const WM_FRAME: u32 = WM_APP + 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlyoutAction {
    ToggleEnabled,
    ToggleOsk,
    ToggleOneHanded,
    OpenSettings,
    Quit,
    /// Run the downloaded update
    InstallUpdate,
    /// Choose the standalone layout with this index
    Layout(usize),
}

impl FlyoutAction {
    pub fn code(self) -> usize {
        match self {
            FlyoutAction::ToggleEnabled => 1,
            FlyoutAction::ToggleOsk => 2,
            FlyoutAction::ToggleOneHanded => 3,
            FlyoutAction::OpenSettings => 4,
            FlyoutAction::Quit => 5,
            FlyoutAction::InstallUpdate => 6,
            FlyoutAction::Layout(index) => 100 + index,
        }
    }

    pub fn from_code(code: usize) -> Option<FlyoutAction> {
        Some(match code {
            1 => FlyoutAction::ToggleEnabled,
            2 => FlyoutAction::ToggleOsk,
            3 => FlyoutAction::ToggleOneHanded,
            4 => FlyoutAction::OpenSettings,
            5 => FlyoutAction::Quit,
            6 => FlyoutAction::InstallUpdate,
            100.. => FlyoutAction::Layout(code - 100),
            _ => return None,
        })
    }
}

/// What the flyout shows, provided by the tray
#[derive(Clone, Debug, PartialEq)]
pub struct FlyoutData {
    pub language: Language,
    pub dark: bool,
    pub enabled: bool,
    /// Label of the on/off hotkey, e.g. "Shift+Pause"; empty if there is none
    pub activation_hotkey: String,
    /// Shortcuts shown in the tiles' tooltips, e.g. "M3+F1"
    pub osk_hotkey: String,
    pub one_handed_hotkey: String,
    /// Name of the active layout, e.g. "Neo"; empty if there is none
    pub layout: String,
    /// Why Keykind isn't working right now (paused, bypassed); shown instead of the layer
    pub notice: Option<String>,
    /// Standalone layouts to choose from, with their group on the layout page; empty when the layout is chosen in
    /// Windows
    pub layouts: Vec<(String, LayoutGroup)>,
    pub selected_layout: Option<usize>,
    pub osk_visible: bool,
    pub one_handed: bool,
    pub layer: usize,
    pub mod4_lock: bool,
    /// A downloaded update waiting to be installed, e.g. "1.99.1"
    pub update: Option<String>,
}

thread_local! {
    static FLYOUT: RefCell<Option<Flyout>> = const { RefCell::new(None) };
}

thread_local! {
    /// Where the panel's top-left corner is in the client area while the window shows only part of it (sliding out of
    /// a taskbar at the top or left); mouse positions are moved by it
    static SHIFT: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

fn with_flyout<R>(f: impl FnOnce(&mut Flyout) -> R) -> Option<R> {
    FLYOUT.with(|cell| cell.try_borrow_mut().ok().and_then(|mut flyout| flyout.as_mut().map(f)))
}

/// Opens the flyout above the tray icon's anchor point, or closes it if it's open. A click on the tray icon first
/// takes the focus from an open flyout (which closes it), so a close just before counts as "was open".
pub fn toggle(owner: HWND, anchor: POINT, data: FlyoutData) {
    let handled = with_flyout(|flyout| {
        if flyout.visible || flyout.hidden_at.elapsed() < Duration::from_millis(300) {
            flyout.hide();
        } else {
            flyout.data = data.clone();
            flyout.show(anchor);
        }
    });
    if handled.is_some() {
        return;
    }
    match Flyout::create(owner, data) {
        Ok(flyout) => {
            FLYOUT.with(|cell| *cell.borrow_mut() = Some(flyout));
            with_flyout(|flyout| flyout.show(anchor));
        }
        Err(e) => debug_log!("Could not create the flyout: {e}"),
    }
}

/// Creates the flyout hidden and readies its fonts and drawing surface, so the first click on the tray icon doesn't
/// wait for them
pub fn prepare(owner: HWND, data: FlyoutData) {
    if with_flyout(|_| ()).is_some() {
        return;
    }
    match Flyout::create(owner, data) {
        Ok(mut flyout) => {
            if let Err(e) = flyout.paint() {
                debug_log!("Could not prepare the flyout: {e}");
            }
            FLYOUT.with(|cell| *cell.borrow_mut() = Some(flyout));
        }
        Err(e) => debug_log!("Could not create the flyout: {e}"),
    }
}

/// Keeps the flyout open when it loses the focus (the debug preview runs without foreground rights)
#[cfg(debug_assertions)]
pub fn set_pinned(pinned: bool) {
    PINNED.with(|cell| cell.set(pinned));
}

thread_local! {
    static PINNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the debug preview: is the window visible, and where
#[cfg(debug_assertions)]
pub fn debug_state() -> String {
    with_flyout(|flyout| {
        let mut rect = RECT::default();
        // SAFETY: plain FFI calls with our own window
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(flyout.hwnd, &mut rect);
            let visible = windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(flyout.hwnd).as_bool();
            let window = windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(flyout.hwnd)).as_bool();
            let (frames, slowest) = flyout.frames;
            format!(
                "hwnd {:?} exists {window} visible {visible} (flag {}) rect {},{} {}x{}, {frames} slide frames, slowest {:.1} ms",
                flyout.hwnd.0,
                flyout.visible,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                slowest.as_secs_f32() * 1000.0
            )
        }
    })
    .unwrap_or_else(|| "no flyout".to_string())
}

/// For the debug preview: closes the flyout the way a click elsewhere does
#[cfg(debug_assertions)]
pub fn debug_hide() {
    with_flyout(Flyout::hide);
}

/// For the memory report: drops the drawing surface (`false`) or draws again while hidden (`true`)
#[cfg(debug_assertions)]
pub fn debug_surface(draw: bool) {
    with_flyout(|flyout| {
        if draw {
            let _ = flyout.paint();
        } else {
            flyout.target = None;
        }
    });
}

/// For the memory report: drops the flyout with everything Direct2D (the window stays, hidden)
#[cfg(debug_assertions)]
pub fn debug_drop() {
    FLYOUT.with(|cell| cell.borrow_mut().take());
}

/// For the debug preview: shows the layout page
#[cfg(debug_assertions)]
pub fn debug_open_layouts() {
    with_flyout(|flyout| {
        if flyout.page != Page::Layouts {
            flyout.open_page(Page::Layouts);
        }
    });
}

/// For the debug preview: types into the layout page's search field
#[cfg(debug_assertions)]
pub fn debug_search(query: &str) {
    with_flyout(|flyout| {
        flyout.focus_search();
        flyout.set_search(query.to_string(), query.len());
    });
}

/// New state while the flyout is open (e.g. after one of its actions)
pub fn update(data: FlyoutData) {
    with_flyout(|flyout| {
        if flyout.visible && flyout.data != data {
            flyout.data = data;
            flyout.apply_appearance();
            flyout.place();
            flyout.redraw();
        }
    });
}

// ─── Motion ────────────────────────────────────────────────────────────────────

// Windows 11's taskbar flyouts slide out of the taskbar. Durations and curves are Fluent's, from "Timing and easing"
// (learn.microsoft.com/windows/apps/design/motion/timing-and-easing): WinUI's ControlNormalAnimationDuration and the
// "Fast Out, Slow In" curve for entering, ControlFastAnimationDuration and "Slow Out, Fast In" for leaving.
const OPEN_DURATION: Duration = Duration::from_millis(250);
const OPEN_EASING: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const CLOSE_DURATION: Duration = Duration::from_millis(167);
const CLOSE_EASING: [f32; 4] = [1.0, 0.0, 1.0, 1.0];

/// The edge of the monitor the taskbar is on, which the flyout slides out of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

/// The side the taskbar takes from the work area; with an auto-hiding taskbar (nothing taken) the monitor edge nearest
/// the tray icon. Ties go to the first side.
/// Top left corner of the open flyout: next to the taskbar, centred on the tray icon along it and kept inside the work
/// area with its gap. Without an anchor (no tray icon position) it goes to the corner, like Windows' quick settings.
fn position(work: RECT, edge: Edge, anchor: POINT, width: i32, height: i32, gap: i32) -> (i32, i32) {
    let along = |centre: i32, low: i32, high: i32, size: i32| (centre - size / 2).min(high - size - gap).max(low + gap);
    let known = anchor != POINT::default();
    match edge {
        Edge::Bottom | Edge::Top => {
            let x = if known { along(anchor.x, work.left, work.right, width) } else { (work.right - width - gap).max(work.left + gap) };
            let y = if edge == Edge::Top { work.top + gap } else { (work.bottom - height - gap).max(work.top + gap) };
            (x, y)
        }
        Edge::Left | Edge::Right => {
            let x = if edge == Edge::Left { work.left + gap } else { (work.right - width - gap).max(work.left + gap) };
            let y = if known { along(anchor.y, work.top, work.bottom, height) } else { (work.bottom - height - gap).max(work.top + gap) };
            (x, y)
        }
    }
}

fn taskbar_edge(monitor: RECT, work: RECT, anchor: POINT) -> Edge {
    let best = |sides: [(Edge, i32); 4], better: fn(i32, i32) -> bool| sides.into_iter().reduce(|a, b| if better(b.1, a.1) { b } else { a }).expect("four sides");
    let insets = [(Edge::Bottom, monitor.bottom - work.bottom), (Edge::Top, work.top - monitor.top), (Edge::Left, work.left - monitor.left), (Edge::Right, monitor.right - work.right)];
    let (edge, inset) = best(insets, |b, a| b > a);
    if inset > 0 {
        return edge;
    }
    let distances = [(Edge::Bottom, monitor.bottom - anchor.y), (Edge::Top, anchor.y - monitor.top), (Edge::Left, anchor.x - monitor.left), (Edge::Right, monitor.right - anchor.x)];
    best(distances, |b, a| b < a).0
}

/// How far the open window at `open` must move into the taskbar at `edge` to be hidden behind the work area's edge
fn travel(open: RECT, work: RECT, edge: Edge) -> i32 {
    match edge {
        Edge::Bottom => work.bottom - open.top,
        Edge::Top => open.bottom - work.top,
        Edge::Left => open.right - work.left,
        Edge::Right => work.right - open.left,
    }
    .max(0)
}

/// The window's rectangle when the flyout is moved `offset` pixels into the taskbar, cut off at the work area's edge
/// (it never covers the taskbar), and where the panel's top-left corner is in that window
fn visible_part(open: RECT, work: RECT, edge: Edge, offset: i32) -> (RECT, (i32, i32)) {
    let mut panel = open;
    match edge {
        Edge::Bottom => (panel.top, panel.bottom) = (open.top + offset, open.bottom + offset),
        Edge::Top => (panel.top, panel.bottom) = (open.top - offset, open.bottom - offset),
        Edge::Left => (panel.left, panel.right) = (open.left - offset, open.right - offset),
        Edge::Right => (panel.left, panel.right) = (open.left + offset, open.right + offset),
    }
    let mut window = panel;
    match edge {
        Edge::Bottom => window.bottom = window.bottom.min(work.bottom),
        Edge::Top => window.top = window.top.max(work.top),
        Edge::Left => window.left = window.left.max(work.left),
        Edge::Right => window.right = window.right.min(work.right),
    }
    (window, (panel.left - window.left, panel.top - window.top))
}

/// The CSS `cubic-bezier(x1, y1, x2, y2)` curve at the time `t` (0 to 1)
fn cubic_bezier([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    let curve = |a: f32, b: f32, u: f32| 3.0 * (1.0 - u) * (1.0 - u) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u;
    // x grows with u for control points between 0 and 1, so halving finds the u for t
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..32 {
        let mid = (low + high) / 2.0;
        if curve(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(y1, y2, (low + high) / 2.0)
}

/// A slide in progress: opening (out of the taskbar) or closing (back into it), from `from` pixels inside it
#[derive(Clone, Copy)]
struct Motion {
    closing: bool,
    from: f32,
    start: Instant,
}

static TICKING: AtomicBool = AtomicBool::new(false);
static FRAME_POSTED: AtomicBool = AtomicBool::new(false);

/// Starts the frame clock: a thread that waits for each composition of the screen (DwmFlush, so frames follow the
/// display's refresh instead of the coarse timer) and posts WM_FRAME, one at a time. `false` if no thread started.
fn start_frame_clock(hwnd: HWND) -> bool {
    if TICKING.swap(true, Ordering::AcqRel) {
        return true;
    }
    let window = hwnd.0 as isize;
    let clock = std::thread::Builder::new().name("flyout frames".to_string()).spawn(move || {
        while TICKING.load(Ordering::Acquire) {
            let before = Instant::now();
            // SAFETY: plain FFI call. Without composition it returns at once, so the clock sleeps instead.
            if unsafe { DwmFlush() }.is_err() || before.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(8));
            }
            if !FRAME_POSTED.swap(true, Ordering::AcqRel) {
                // SAFETY: posting to a window handle; one that's gone just fails
                if unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_FRAME, WPARAM(0), LPARAM(0)) }.is_err() {
                    FRAME_POSTED.store(false, Ordering::Release);
                    TICKING.store(false, Ordering::Release);
                }
            }
        }
    });
    if clock.is_err() {
        TICKING.store(false, Ordering::Release);
    }
    clock.is_ok()
}

// ─── Controls ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// "On" and a toggle switch at the right of the header
    Switch,
    /// Main part of the keyboard layout tile: switches to the next layout
    SplitMain,
    /// Arrow part of the keyboard layout tile: opens the layout page
    SplitArrow,
    Tile,
    /// Text button in the footer band
    Button,
    Back,
    /// The layout page's search field
    Search,
    /// Header of a layout group: opens and closes it
    Group,
    /// A layout in its group; the current one has an accent bar
    Item,
    /// Informative line below the header, e.g. a waiting update
    Banner,
}

/// What a control does when pressed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Action(FlyoutAction),
    OpenLayouts,
    Back,
    /// Takes the keyboard focus (the search field)
    Focus,
    /// Opens or closes the group with this index
    ToggleGroup(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Layouts,
}

#[derive(Clone, Debug)]
struct Control {
    kind: Kind,
    command: Command,
    /// Where it reacts to the mouse
    rect: D2D_RECT_F,
    /// The whole tile around the parts of the split tile; `rect` for everything else
    frame: D2D_RECT_F,
    /// The scrolling box of a layout group; only the part inside it is drawn and reacts
    clip: Option<D2D_RECT_F>,
    /// Index of the layout group of a group header or layout
    group: Option<usize>,
    /// Name for screen readers, and the visible label where there is one
    caption: String,
    /// Secondary visible text: "On"/"Off" next to the switch, "Install now" on the banner, a group's count
    detail: String,
    /// Shown on mouse hover and read as the description, e.g. the hotkey
    tooltip: String,
    icon: Option<Icon>,
    on: bool,
    /// Spoken by screen readers
    status: String,
}

impl Control {
    fn new(kind: Kind, command: Command, rect: D2D_RECT_F, caption: String) -> Control {
        Control {
            kind,
            command,
            rect,
            frame: rect,
            clip: None,
            group: None,
            caption,
            detail: String::new(),
            tooltip: String::new(),
            icon: None,
            on: false,
            status: String::new(),
        }
    }

    /// Identifies the control across layouts, to keep the focus on it
    fn key(&self) -> (Kind, Command) {
        (self.kind, self.command)
    }

    fn in_list(&self) -> bool {
        matches!(self.kind, Kind::Group | Kind::Item)
    }
}

/// A press that may become a drag of a group's list (mouse, touch or pen)
#[derive(Clone, Copy, Debug)]
struct Press {
    y: f32,
    /// The control under the press, drawn pressed while the pointer stays on it
    index: Option<usize>,
    /// The group whose list is under the press, and its scroll position then
    group: Option<usize>,
    scroll: f32,
    dragging: bool,
}

/// Not exported by the windows crate
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;

/// Measurements in pixels at 96 DPI, from the Windows 11 quick settings
const WIDTH: f32 = 360.0;
const PADDING: f32 = 24.0;
const PADDING_TOP: f32 = 20.0;
/// Between the header, the banner and the tiles
const GAP: f32 = 20.0;
const TILE_WIDTH: f32 = 96.0;
const TILE_HEIGHT: f32 = 48.0;
const TILE_GAP: f32 = 12.0;
const RADIUS: f32 = 4.0;
/// Width of the arrow part of the split tile
const SPLIT_ARROW: f32 = 36.0;
/// Label below a tile: gap, height, width
const TILE_LABEL: (f32, f32, f32) = (6.0, 16.0, 104.0);
const HEADER_HEIGHT: f32 = 40.0;
const FOOTER: f32 = 48.0;
/// The layout page: its padding, the height of a group header and of a layout, the most layouts a group shows
/// before it scrolls, and the page's greatest height
const PAGE_PADDING: f32 = 12.0;
const ROW: f32 = 36.0;
const GROUP_ROWS: f32 = 5.0;
const PAGE_MAX_HEIGHT: f32 = 480.0;
/// Rows a mouse wheel notch scrolls
const WHEEL_ROWS: f32 = 3.0;

/// A line icon in a 16 × 16 box, drawn like the design's SVGs: a stroke with round caps and joins
#[derive(Clone, Copy, Debug, PartialEq)]
struct Icon {
    /// SVG path data (M, L, H, V, A, Z and their relative forms)
    path: &'static str,
    stroke: f32,
}

const ICON_LAYERS: Icon = Icon { path: "M8 2l6 3-6 3-6-3z M2 8.2l6 3 6-3 M2 11.2l6 3 6-3", stroke: 1.2 };
const ICON_CHEVRON: Icon = Icon { path: "M6 3.5l4.5 4.5L6 12.5", stroke: 1.4 };
const ICON_KEYBOARD: Icon = Icon {
    path: "M3 4h10a1.5 1.5 0 0 1 1.5 1.5v5.5a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5V5.5A1.5 1.5 0 0 1 3 4z \
           M4 6.6h.01M6.7 6.6h.01M9.3 6.6h.01M12 6.6h.01M4 9.8h.01M12 9.8h.01M6 9.8h4",
    stroke: 1.2,
};
const ICON_HAND: Icon = Icon {
    path: "M6 8.6V3a1 1 0 0 1 2 0v4.8M8 6.8a1 1 0 0 1 2 0v1.2M10 7.3a1 1 0 0 1 2 0V10a4 4 0 0 1-4 4h-.6a3.4 3.4 0 0 1-2.7-1.3L3 10.5a1 1 0 0 1 1.5-1.3L6 10.6",
    stroke: 1.2,
};
const ICON_SETTINGS: Icon = Icon {
    path: "M5.8 8a2.2 2.2 0 1 0 4.4 0a2.2 2.2 0 1 0-4.4 0z M3.4 8a4.6 4.6 0 1 0 9.2 0a4.6 4.6 0 1 0-9.2 0z \
           M8 1.4v1.9M8 12.7v1.9M1.4 8h1.9M12.7 8h1.9M3.3 3.3l1.4 1.4M11.3 11.3l1.4 1.4M3.3 12.7l1.4-1.4M11.3 4.7l1.4-1.4",
    stroke: 1.2,
};
const ICON_QUIT: Icon = Icon { path: "M6.5 2.5H3.5v11h3 M9.5 5l3 3-3 3 M12.5 8H6", stroke: 1.2 };
const ICON_BACK: Icon = Icon { path: "M10 3.5L5.5 8l4.5 4.5", stroke: 1.3 };
const ICON_SEARCH: Icon = Icon { path: "M2.5 7a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0z M10.4 10.4l3.6 3.6", stroke: 1.3 };
const ICON_GROUP_OPEN: Icon = Icon { path: "M3.5 6l4.5 4.5L12.5 6", stroke: 1.6 };
const ICON_GROUP_CLOSED: Icon = Icon { path: "M6 3.5l4.5 4.5L6 12.5", stroke: 1.6 };

/// The layout groups in the order of the page
const GROUPS: [(LayoutGroup, Text); 3] =
    [(LayoutGroup::NeoFamily, Text::FlyoutGroupNeo), (LayoutGroup::Other, Text::FlyoutGroupOther), (LayoutGroup::Own, Text::FlyoutGroupOwn)];

fn group_index(group: LayoutGroup) -> usize {
    GROUPS.iter().position(|(g, _)| *g == group).unwrap_or(1)
}

/// The flyout's colours as named tokens. The neutrals are the WinUI 3 theme resources of the same names (Windows'
/// own flyouts use them), written as OKLCH: white or black with the resource's alpha, greys by their lightness. The
/// accent comes from the user's Windows accent colour (see [`crate::theme::accent_palette`]).
struct Palette {
    /// Laid over the system backdrop: the transient-window backdrop is WinUI's lighter "Default" Acrylic, Windows'
    /// quick settings use the darker "Base" Acrylic (dark tint #202020, light tint #F3F3F3)
    tint: Rgba,
    /// Painted instead of Acrylic when transparency effects are off: SolidBackgroundFillColorQuarternary (dark
    /// #2C2C2C) or SolidBackgroundFillColorTertiary (light #F9F9F9)
    panel: Rgba,
    /// The footer band without transparency: SolidBackgroundFillColorBase (#202020) or …Secondary (#EEEEEE)
    footer: Rgba,
    /// The footer band over Acrylic: as much darker than the panel as in Windows' quick settings
    footer_tint: Rgba,
    /// The 1 px window border DWM draws: SurfaceStrokeColorDefault over the panel (dark), SurfaceStrokeColorFlyout
    /// over the panel (light)
    border: Rgba,
    /// TextFillColorPrimary, TextFillColorSecondary
    text: Rgba,
    text_secondary: Rgba,
    /// ControlFillColorDefault, …Secondary (hover), …Tertiary (pressed): tiles and the search field
    control_fill: Rgba,
    control_fill_hover: Rgba,
    control_fill_pressed: Rgba,
    /// ControlFillColorInputActive: the search field with the focus
    input_active: Rgba,
    /// ControlStrokeColorDefault: the tiles' and the search field's border
    control_stroke: Rgba,
    /// ControlStrongStrokeColorDefault: the search field's underline, the switch's border when off
    strong_stroke: Rgba,
    /// ControlStrongFillColorDefault: the switch's knob when off, the scroll thumb
    strong_fill: Rgba,
    /// SubtleFillColorSecondary (hover, the current layout), SubtleFillColorTertiary (pressed): footer buttons,
    /// group headers, layouts, back
    subtle_hover: Rgba,
    subtle_pressed: Rgba,
    /// DividerStrokeColorDefault
    divider: Rgba,
    /// AccentFillColorDefault, …Secondary (hover), …Tertiary (pressed), TextOnAccentFillColorPrimary
    accent: Rgba,
    accent_hover: Rgba,
    accent_pressed: Rgba,
    on_accent: Rgba,
}

fn palette(dark: bool, accent: &AccentShades) -> Palette {
    let (white, black) = (Rgba::oklch(1.0, 0.0, 0.0), Rgba::oklch(0.0, 0.0, 0.0));
    // Dark themes fill with a light shade of the accent, light themes with a dark one, as Windows does
    let fill = if dark { accent.light2 } else { accent.dark1 };
    let on_accent = if contrast(fill, black) >= contrast(fill, white) { black } else { white };
    let accent_tokens = (fill, fill.with_alpha(0.9), fill.with_alpha(0.8), on_accent);
    if dark {
        Palette {
            tint: Rgba::oklch(0.2434, 0.0, 0.0).with_alpha(0.5),
            panel: Rgba::oklch(0.2929, 0.0, 0.0),
            footer: Rgba::oklch(0.2434, 0.0, 0.0),
            footer_tint: black.with_alpha(0.25),
            border: Rgba::oklch(0.405, 0.0, 0.0),
            text: white,
            text_secondary: white.with_alpha(0.786),
            control_fill: white.with_alpha(0.0605),
            control_fill_hover: white.with_alpha(0.0837),
            control_fill_pressed: white.with_alpha(0.0326),
            input_active: Rgba::oklch(0.2350, 0.0, 0.0).with_alpha(0.70),
            control_stroke: white.with_alpha(0.0698),
            strong_stroke: white.with_alpha(0.5442),
            strong_fill: white.with_alpha(0.5442),
            subtle_hover: white.with_alpha(0.0605),
            subtle_pressed: white.with_alpha(0.0419),
            divider: white.with_alpha(0.0837),
            accent: accent_tokens.0,
            accent_hover: accent_tokens.1,
            accent_pressed: accent_tokens.2,
            on_accent: accent_tokens.3,
        }
    } else {
        Palette {
            tint: Rgba::oklch(0.9642, 0.0, 0.0).with_alpha(0.4),
            panel: Rgba::oklch(0.9821, 0.0, 0.0),
            footer: Rgba::oklch(0.9491, 0.0, 0.0),
            footer_tint: black.with_alpha(0.045),
            border: Rgba::oklch(0.9189, 0.0, 0.0),
            text: black.with_alpha(0.8956),
            text_secondary: black.with_alpha(0.6196),
            control_fill: white.with_alpha(0.70),
            control_fill_hover: Rgba::oklch(0.9821, 0.0, 0.0).with_alpha(0.50),
            control_fill_pressed: Rgba::oklch(0.9821, 0.0, 0.0).with_alpha(0.30),
            input_active: white,
            control_stroke: black.with_alpha(0.0578),
            strong_stroke: black.with_alpha(0.4458),
            strong_fill: black.with_alpha(0.4458),
            subtle_hover: black.with_alpha(0.0373),
            subtle_pressed: black.with_alpha(0.0241),
            divider: black.with_alpha(0.0803),
            accent: accent_tokens.0,
            accent_hover: accent_tokens.1,
            accent_pressed: accent_tokens.2,
            on_accent: accent_tokens.3,
        }
    }
}

/// The shades of the Windows accent colour (UISettings' AccentLight3 to AccentDark3)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccentShades {
    pub light3: Rgba,
    pub light2: Rgba,
    pub light1: Rgba,
    pub accent: Rgba,
    pub dark1: Rgba,
    pub dark2: Rgba,
    pub dark3: Rgba,
}

impl AccentShades {
    /// Keykind's Petrol, for when Windows' accent can't be read
    fn petrol() -> AccentShades {
        AccentShades::from_oklch(0.48, 0.10, 212.0)
    }

    /// Shades around one colour, for the preview's `accent=#RRGGBB` and Petrol: same chroma and hue, the lightness
    /// steps of Windows' default blue palette (#99EBFF … #001A68)
    fn from_oklch(lightness: f32, chroma: f32, hue: f32) -> AccentShades {
        let shade = |l: f32| Rgba::oklch(l, chroma, hue);
        AccentShades {
            light3: shade(0.90),
            light2: shade(0.79),
            light1: shade(0.66),
            accent: shade(lightness),
            dark1: shade(0.50),
            dark2: shade(0.38),
            dark3: shade(0.28),
        }
    }

    fn from_rgb(c: Rgba) -> AccentShades {
        let (l, chroma, hue) = to_oklch(c);
        AccentShades::from_oklch(l, chroma, hue)
    }
}

/// sRGB to OKLCH (lightness 0 to 1, chroma, hue in degrees), the inverse of [`Rgba::oklch`]
fn to_oklch(c: Rgba) -> (f32, f32, f32) {
    let linear = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let lightness = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (lightness, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}

/// WCAG contrast ratio of two opaque colours
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let luminance = |c: Rgba| {
        let linear = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

thread_local! {
    /// The preview's `accent=#RRGGBB`
    static ACCENT_OVERRIDE: std::cell::Cell<Option<Rgba>> = const { std::cell::Cell::new(None) };
}

/// For the preview: shades around this colour instead of the Windows accent
#[cfg(debug_assertions)]
pub fn debug_set_accent(c: Rgba) {
    ACCENT_OVERRIDE.with(|cell| cell.set(Some(c)));
}

/// The accent shades to draw with: the preview's, Windows', or Petrol
fn current_accent() -> AccentShades {
    match ACCENT_OVERRIDE.with(std::cell::Cell::get) {
        Some(c) => AccentShades::from_rgb(c),
        None => crate::theme::accent_palette().unwrap_or_else(AccentShades::petrol),
    }
}

/// Where `query` occurs in `name`, ignoring case: start and length in UTF-16 units (for DirectWrite)
fn find_ignoring_case(name: &str, query: &str) -> Option<(usize, usize)> {
    let wanted: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if wanted.is_empty() {
        return None;
    }
    let chars: Vec<char> = name.chars().collect();
    let utf16 = |chars: &[char]| chars.iter().map(|c| c.len_utf16()).sum::<usize>();
    (0..chars.len()).find_map(|start| {
        let mut lowered = Vec::new();
        let mut end = start;
        while lowered.len() < wanted.len() && end < chars.len() {
            lowered.extend(chars[end].to_lowercase());
            end += 1;
        }
        (lowered == wanted).then(|| (utf16(&chars[..start]), utf16(&chars[start..end])))
    })
}

/// Shares `available` height among lists that need `needs`: small lists get what they need, the rest is split evenly,
/// and every list keeps at least `least` (or its need, if smaller)
fn share_heights(needs: &[f32], available: f32, least: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..needs.len()).collect();
    order.sort_by(|a, b| needs[*a].total_cmp(&needs[*b]));
    let mut heights = vec![0.0; needs.len()];
    let mut remaining = available.max(0.0);
    for (n, &i) in order.iter().enumerate() {
        let share = remaining / (order.len() - n) as f32;
        heights[i] = needs[i].min(share.max(least));
        remaining = (remaining - heights[i]).max(0.0);
    }
    heights
}

/// The first line of the clipboard's text, trimmed and without control characters; `None` without text
fn clipboard_line() -> Option<String> {
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    // SAFETY: the clipboard is closed again; the locked memory is a NUL-terminated UTF-16 string while locked
    unsafe {
        OpenClipboard(None).ok()?;
        let text = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let global = windows::Win32::Foundation::HGLOBAL(handle.0);
            let ptr = GlobalLock(global).cast::<u16>();
            if ptr.is_null() {
                return None;
            }
            let mut len = 0;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(global);
            Some(text)
        })();
        let _ = CloseClipboard();
        text.map(|t| first_line(&t))
    }
}

/// The first line of `text`, trimmed, without control characters
fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\t').collect::<String>().replace('\t', " ").trim().to_string()
}

// ─── Window ────────────────────────────────────────────────────────────────────

struct Formats {
    scale: f32,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    body_right: IDWriteTextFormat,
    small: IDWriteTextFormat,
    small_bold: IDWriteTextFormat,
    small_right: IDWriteTextFormat,
    small_centered: IDWriteTextFormat,
}

struct Flyout {
    hwnd: HWND,
    owner: HWND,
    data: FlyoutData,
    visible: bool,
    hidden_at: Instant,
    /// The tray icon's anchor point of the last opening
    anchor: POINT,
    page: Page,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    /// Round caps and joins for the icons
    stroke: ID2D1StrokeStyle,
    target: Option<ID2D1HwndRenderTarget>,
    /// Who draws `target`
    target_renderer: keykind_core::config::Renderer,
    formats: Option<Formats>,
    controls: Vec<Control>,
    /// Height of the current page
    height: f32,
    /// Height of the work area without the gaps, which no page exceeds
    max_height: f32,
    focus: Option<usize>,
    hover: Option<usize>,
    tracking_mouse: bool,
    uia_root: Option<IRawElementProviderSimple>,
    /// The tooltip window and the tools it knows: control index, rectangle, text
    tooltip: Option<HWND>,
    tools: Vec<(usize, RECT, String)>,
    /// Scale of the monitor of the last placing
    dpi_scale: Option<f32>,
    /// The Windows accent's shades, read again when Windows' colours change
    accent: AccentShades,
    /// The layout page's search text and the caret in it (a byte index)
    search: String,
    caret: usize,
    /// Ctrl+A selected the whole text: typing or pasting replaces it, Backspace and Delete clear it
    all_selected: bool,
    /// The first half of a character outside the basic plane, typed as two WM_CHAR
    pending_surrogate: Option<u16>,
    /// Which groups are open, and which were before the search opened every group with a match
    open_groups: [bool; 3],
    open_before_search: Option<[bool; 3]>,
    /// Scroll position of each group's list
    group_scroll: [f32; 3],
    /// The scrolling boxes of the open groups: group, box, height of its whole list
    boxes: Vec<(usize, D2D_RECT_F, f32)>,
    /// Where "No layout found" goes
    hint: Option<D2D_RECT_F>,
    press: Option<Press>,
    /// Where the window is when fully open, the work area, and the taskbar edge it slides out of
    open_rect: RECT,
    work: RECT,
    edge: Edge,
    /// How far it is moved into the taskbar: 0 when open
    offset: f32,
    motion: Option<Motion>,
    cloaked: bool,
    /// Frames the slides drew and the slowest one, for the preview
    frames: (u32, Duration),
}

impl Flyout {
    fn create(owner: HWND, data: FlyoutData) -> windows::core::Result<Flyout> {
        // SAFETY: the class is registered with a valid window procedure before the window is created
        let (hwnd, tooltip) = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("KeykindFlyout"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("KeykindFlyout"), w!("Keykind"), WS_POPUP, 0, 0, 10, 10, Some(owner), None, Some(instance.into()), None)?;
            // Tooltips come from the common controls; the tooltip subclasses the flyout to see the mouse
            let controls = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_WIN95_CLASSES };
            let _ = InitCommonControlsEx(&controls);
            let style = WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX);
            let tooltip = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, TOOLTIPS_CLASSW, PCWSTR::null(), style, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, Some(hwnd), None, Some(instance.into()), None).ok();
            (hwnd, tooltip)
        };
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
            let margins = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            // Acrylic, the material of Windows' own flyouts. Without transparency effects it's a plain grey, which
            // `paint` covers with the panel colour.
            let backdrop = DWMSBT_TRANSIENTWINDOW;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4);
        };
        let (d2d, dwrite) = crate::paint::factories()?;
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        // SAFETY: valid factory and properties
        let stroke = unsafe { d2d.CreateStrokeStyle(&properties, None)? };
        let flyout = Flyout {
            hwnd,
            owner,
            data,
            visible: false,
            hidden_at: Instant::now() - Duration::from_secs(1),
            anchor: POINT::default(),
            page: Page::Main,
            d2d,
            dwrite,
            stroke,
            target: None,
            target_renderer: crate::paint::renderer(),
            formats: None,
            controls: Vec::new(),
            height: 0.0,
            max_height: f32::INFINITY,
            focus: None,
            hover: None,
            tracking_mouse: false,
            uia_root: None,
            tooltip,
            tools: Vec::new(),
            dpi_scale: None,
            accent: current_accent(),
            search: String::new(),
            caret: 0,
            all_selected: false,
            pending_surrogate: None,
            open_groups: [true, false, false],
            open_before_search: None,
            group_scroll: [0.0; 3],
            boxes: Vec::new(),
            hint: None,
            press: None,
            open_rect: RECT::default(),
            work: RECT::default(),
            edge: Edge::Bottom,
            offset: 0.0,
            motion: None,
            cloaked: false,
            frames: (0, Duration::ZERO),
        };
        flyout.apply_appearance();
        Ok(flyout)
    }

    /// The DPI of the monitor it was last placed on, or of the window before the first placing
    fn scale(&self) -> f32 {
        // SAFETY: plain FFI call
        self.dpi_scale.unwrap_or_else(|| (unsafe { GetDpiForWindow(self.hwnd) }).max(96) as f32 / 96.0)
    }

    fn apply_appearance(&self) {
        let dark: BOOL = self.data.dark.into();
        // The border as Windows' quick settings have it, not the accent border windows get when "Show accent colour on
        // title bars and window borders" is on
        let border = palette(self.data.dark, &self.accent).border;
        let colorref = u32::from((border.r * 255.0).round() as u8) | u32::from((border.g * 255.0).round() as u8) << 8 | u32::from((border.b * 255.0).round() as u8) << 16;
        // SAFETY: plain FFI calls, the values are a BOOL and a COLORREF
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, (&raw const colorref).cast(), 4);
        }
    }

    /// Windows' colours changed (accent, light or dark): read the accent again
    fn colors_changed(&mut self) {
        self.accent = current_accent();
        self.apply_appearance();
        self.redraw();
    }

    fn show(&mut self, anchor: POINT) {
        self.focus = None;
        self.hover = None;
        self.press = None;
        self.page = Page::Main;
        self.anchor = anchor;
        self.accent = current_accent();
        self.apply_appearance();
        let animate = crate::osk::animations_enabled();
        // Opened again while sliding back: it turns around where it is
        let turning = animate && self.motion.is_some_and(|m| m.closing);
        self.motion = None;
        // Hidden from the screen until it's drawn, so it never shows up as an empty grey box
        if !turning {
            self.cloak(true);
            self.offset = if animate { f32::MAX } else { 0.0 };
        }
        let showing = self.place();
        let r = self.open_rect;
        debug_log!("Flyout at {},{} {}x{} (anchor {},{}, work area {:?}, taskbar {:?}, scale {})", r.left, r.top, r.right - r.left, r.bottom - r.top, anchor.x, anchor.y, self.work, self.edge, self.scale());
        if let Err(e) = self.paint() {
            debug_log!("Could not draw the flyout: {e}");
        }
        // SAFETY: our own window; it was just drawn. Activated before it appears: the acrylic background only shows on
        // the active window, an inactive one first appears in plain grey. It has the keyboard focus (and answers
        // screen readers) from here on, while it slides.
        unsafe {
            let _ = ValidateRect(Some(self.hwnd), None);
            let _ = SetForegroundWindow(self.hwnd);
        }
        if self.offset > 0.0 {
            self.motion = Some(Motion { closing: false, from: self.offset, start: Instant::now() });
            if !start_frame_clock(self.hwnd) {
                self.motion = None;
                self.move_to(0.0);
                let _ = self.paint();
            }
        }
        if showing || self.motion.is_none() {
            self.cloak(false);
        }
        self.visible = true;
    }

    fn cloak(&mut self, cloak: bool) {
        if self.cloaked == cloak {
            return;
        }
        self.cloaked = cloak;
        let value: BOOL = cloak.into();
        // SAFETY: plain FFI call, the value is a BOOL
        let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_CLOAK, (&raw const value).cast(), 4) };
    }

    /// Sizes the window to the page and puts it in the work area's corner at the taskbar's end, 12 pixels from the
    /// edge and the taskbar, like Windows' quick settings; moved into the taskbar by `offset`. Whether any of it is on
    /// screen.
    fn place(&mut self) -> bool {
        let anchor = self.anchor;
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
            let _ = GetMonitorInfoW(monitor, &mut info);
            // Sized for the monitor it opens on, which may have another DPI than where the window was before
            let (mut dpi, mut unused) = (0u32, 0u32);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused).is_ok() {
                self.dpi_scale = Some(dpi.max(96) as f32 / 96.0);
            }
        }
        let scale = self.scale();
        // Some sizes come from the text formats: made for this monitor's DPI before measuring
        if let Err(e) = self.formats(scale) {
            debug_log!("Could not make the flyout's fonts: {e}");
        }
        let work = info.rcWork;
        let gap = (12.0 * scale) as i32;
        self.max_height = ((work.bottom - work.top - 2 * gap).max(1)) as f32;
        self.layout_controls(scale);
        // Never taller or wider than the work area with its gaps, never above or left of it
        let width = ((WIDTH * scale) as i32).min(work.right - work.left - 2 * gap).max(1);
        let height = (self.height.ceil() as i32).min(work.bottom - work.top - 2 * gap).max(1);
        // The taskbar's edge comes from the work area, not from the anchor's height
        let edge = taskbar_edge(info.rcMonitor, work, anchor);
        let (x, y) = position(work, edge, anchor, width, height, gap);
        (self.open_rect, self.work, self.edge) = (RECT { left: x, top: y, right: x + width, bottom: y + height }, work, edge);
        self.move_to(self.offset)
    }

    /// Moves the window `offset` pixels into the taskbar, the part beyond the work area cut off. Whether any of it is
    /// on screen; if not, it's cloaked.
    fn move_to(&mut self, offset: f32) -> bool {
        self.offset = offset.clamp(0.0, travel(self.open_rect, self.work, self.edge) as f32);
        let (mut rect, shift) = visible_part(self.open_rect, self.work, self.edge, self.offset.round() as i32);
        let showing = rect.right > rect.left && rect.bottom > rect.top;
        SHIFT.with(|cell| cell.set((shift.0 as f32, shift.1 as f32)));
        if !showing {
            self.cloak(true);
            // Still shown (cloaked), so it can take the focus
            rect.right = rect.right.max(rect.left + 1);
            rect.bottom = rect.bottom.max(rect.top + 1);
        }
        // SAFETY: our own window
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, SWP_SHOWWINDOW | SWP_NOACTIVATE) };
        showing
    }

    /// One frame of the slide; whether it goes on
    fn step(&mut self) -> bool {
        let Some(motion) = self.motion else { return false };
        let began = Instant::now();
        let (duration, easing) = if motion.closing { (CLOSE_DURATION, CLOSE_EASING) } else { (OPEN_DURATION, OPEN_EASING) };
        let progress = (motion.start.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0);
        let to = if motion.closing { travel(self.open_rect, self.work, self.edge) as f32 } else { 0.0 };
        let showing = self.move_to(motion.from + (to - motion.from) * cubic_bezier(easing, progress));
        if progress >= 1.0 {
            self.motion = None;
            if motion.closing {
                self.finish_hiding();
                return false;
            }
        }
        if showing {
            if let Err(e) = self.paint() {
                debug_log!("Could not draw the flyout: {e}");
            }
            // SAFETY: our own window, just drawn
            let _ = unsafe { ValidateRect(Some(self.hwnd), None) };
            self.cloak(false);
        }
        self.frames = (self.frames.0 + 1, self.frames.1.max(began.elapsed()));
        self.motion.is_some()
    }

    /// Closes it: slides back into the taskbar, unless animations are off in Windows
    fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.hidden_at = Instant::now();
            self.press = None;
            if let Some(tooltip) = self.tooltip {
                // SAFETY: our own tooltip window
                unsafe { SendMessageW(tooltip, TTM_POP, None, None) };
            }
            if crate::osk::animations_enabled() && !self.cloaked {
                self.motion = Some(Motion { closing: true, from: self.offset, start: Instant::now() });
                if start_frame_clock(self.hwnd) {
                    return;
                }
            }
            self.finish_hiding();
        }
    }

    fn finish_hiding(&mut self) {
        self.motion = None;
        self.offset = 0.0;
        SHIFT.with(|cell| cell.set((0.0, 0.0)));
        // SAFETY: our own window
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    fn redraw(&self) {
        // SAFETY: our own window
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn t(&self, id: Text) -> String {
        text(self.data.language, id, &[])
    }

    fn on_off(&self, on: bool) -> String {
        self.t(if on { Text::FlyoutOn } else { Text::FlyoutOff })
    }

    /// The line below the name: layout, then the layer and Mod4 lock, or why Keykind isn't working
    fn status_line(&self) -> String {
        let data = &self.data;
        let mut parts = Vec::new();
        if !data.layout.is_empty() {
            parts.push(data.layout.clone());
        }
        match &data.notice {
            Some(notice) => parts.push(notice.clone()),
            None => {
                parts.push(text(data.language, Text::OskLayer, &[&data.layer.max(1)]));
                parts.push(self.t(if data.mod4_lock { Text::FlyoutMod4LockOn } else { Text::FlyoutMod4LockOff }));
            }
        }
        parts.join(" · ")
    }

    /// Places every control of the current page; positions in client pixels. The focus stays on the same control.
    fn layout_controls(&mut self, s: f32) {
        if self.data.layouts.is_empty() {
            self.page = Page::Main;
        }
        let focused = self.focus.and_then(|i| self.controls.get(i)).map(Control::key);
        let (controls, height) = match self.page {
            Page::Main => {
                self.boxes.clear();
                self.hint = None;
                self.main_controls(s)
            }
            Page::Layouts => self.layout_page_controls(s),
        };
        self.controls = controls;
        self.height = height;
        // A layout the search hides gives the focus to the search field
        self.focus = focused.map(|key| {
            self.controls.iter().position(|c| c.key() == key).or_else(|| self.controls.iter().position(|c| c.kind == Kind::Search)).unwrap_or(0)
        });
        self.hover = self.hover.filter(|&i| i < self.controls.len());
        self.sync_tooltips();
    }

    fn measured(&self, format: impl Fn(&Formats) -> &IDWriteTextFormat, caption: &str, fallback: f32) -> f32 {
        // SAFETY: valid factory and format
        self.formats.as_ref().and_then(|f| unsafe { measure(&self.dwrite, format(f), caption) }.ok()).unwrap_or(fallback)
    }

    /// The footer band's text buttons with an icon, settings at the left, quitting at the right; `y` is the band's top
    fn footer_controls(&self, s: f32, y: f32) -> [Control; 2] {
        let width = WIDTH * s;
        let footer = |action, caption: String, icon, right_aligned: bool| {
            let button_width = self.measured(|f| &f.small, &caption, 70.0 * s) + 40.0 * s;
            let (left, right) = if right_aligned { (width - 12.0 * s - button_width, width - 12.0 * s) } else { (16.0 * s, 16.0 * s + button_width) };
            let rect = D2D_RECT_F { left, top: y + 6.0 * s, right, bottom: y + 42.0 * s };
            Control { icon: Some(icon), ..Control::new(Kind::Button, Command::Action(action), rect, caption) }
        };
        [footer(FlyoutAction::OpenSettings, self.t(Text::FlyoutSettings), ICON_SETTINGS, false), footer(FlyoutAction::Quit, self.t(Text::FlyoutQuit), ICON_QUIT, true)]
    }

    fn main_controls(&self, s: f32) -> (Vec<Control>, f32) {
        let (pad, width) = (PADDING * s, WIDTH * s);
        let data = &self.data;
        let mut controls = Vec::new();

        // Header: the switch at the right, its label as wide as the wider of "On" and "Off" so it doesn't move
        let top = PADDING_TOP * s;
        let (on, off) = (self.t(Text::FlyoutSwitchOn), self.t(Text::FlyoutSwitchOff));
        let label_width = self.measured(|f| &f.body, &on, 20.0 * s).max(self.measured(|f| &f.body, &off, 24.0 * s));
        let switch_width = label_width + (2.0 + 10.0 + 40.0 + 2.0) * s;
        let rect = D2D_RECT_F { left: width - pad - switch_width, top, right: width - pad, bottom: top + HEADER_HEIGHT * s };
        controls.push(Control {
            detail: if data.enabled { on } else { off },
            tooltip: if data.activation_hotkey.is_empty() { String::new() } else { text(data.language, Text::FlyoutToggleHint, &[&data.activation_hotkey]) },
            on: data.enabled,
            status: self.on_off(data.enabled),
            ..Control::new(Kind::Switch, Command::Action(FlyoutAction::ToggleEnabled), rect, "Keykind".to_string())
        });
        let mut y = top + (HEADER_HEIGHT + GAP) * s;

        if let Some(version) = &data.update {
            let caption = text(data.language, Text::FlyoutUpdate, &[version]);
            let rect = D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 40.0 * s };
            controls.push(Control {
                status: caption.clone(),
                detail: self.t(Text::UpdateInstallNow),
                icon: Some(ICON_CHEVRON),
                ..Control::new(Kind::Banner, Command::Action(FlyoutAction::InstallUpdate), rect, caption)
            });
            y += (40.0 + GAP) * s;
        }

        // Tiles in columns of 96 with 12 between them, labels below
        let cell = |column: usize| {
            let left = pad + column as f32 * (TILE_WIDTH + TILE_GAP) * s;
            D2D_RECT_F { left, top: y, right: left + TILE_WIDTH * s, bottom: y + TILE_HEIGHT * s }
        };
        let mut column = 0;
        if !data.layouts.is_empty() {
            let frame = cell(column);
            column += 1;
            let chosen = data.selected_layout.and_then(|i| data.layouts.get(i)).map(|(name, _)| name.clone()).unwrap_or_default();
            // The main part goes on to the next layout, like the main part of Windows' Wi-Fi tile switches it
            let next = data.selected_layout.map_or(0, |i| (i + 1) % data.layouts.len());
            let (command, tooltip) = if data.layouts.len() > 1 {
                (Command::Action(FlyoutAction::Layout(next)), self.t(Text::FlyoutNextLayout))
            } else {
                (Command::OpenLayouts, String::new())
            };
            let main = D2D_RECT_F { right: frame.right - (SPLIT_ARROW + 1.0) * s, ..frame };
            // In the accent colour while Keykind is remapping, like the Wi-Fi tile while connected
            let on = data.enabled && data.notice.is_none();
            controls.push(Control { frame, tooltip, status: chosen, on, icon: Some(ICON_LAYERS), ..Control::new(Kind::SplitMain, command, main, self.t(Text::FlyoutLayout)) });
            let arrow = D2D_RECT_F { left: frame.right - SPLIT_ARROW * s, ..frame };
            controls.push(Control { frame, on, icon: Some(ICON_CHEVRON), ..Control::new(Kind::SplitArrow, Command::OpenLayouts, arrow, self.t(Text::FlyoutChooseLayout)) });
        }
        let tiles = [
            (FlyoutAction::ToggleOsk, Text::FlyoutOsk, ICON_KEYBOARD, data.osk_visible, &data.osk_hotkey),
            (FlyoutAction::ToggleOneHanded, Text::FlyoutOneHanded, ICON_HAND, data.one_handed, &data.one_handed_hotkey),
        ];
        for (action, caption, icon, on, hotkey) in tiles {
            let rect = cell(column);
            column += 1;
            controls.push(Control {
                tooltip: hotkey.clone(),
                icon: Some(icon),
                on,
                status: self.on_off(on),
                ..Control::new(Kind::Tile, Command::Action(action), rect, self.t(caption))
            });
        }
        y += (TILE_HEIGHT + TILE_LABEL.0 + TILE_LABEL.1 + PADDING) * s;
        controls.extend(self.footer_controls(s, y));
        (controls, y + FOOTER * s)
    }

    /// The search text without spaces around it; empty when not searching
    fn query(&self) -> &str {
        self.search.trim()
    }

    /// The layout page: back button and title, the search field, the groups (open ones with their layouts in a box
    /// that scrolls), the footer band. Open groups share the room up to the page's greatest height.
    fn layout_page_controls(&mut self, s: f32) -> (Vec<Control>, f32) {
        let (pad, width, row) = (PAGE_PADDING * s, WIDTH * s, ROW * s);
        let back = D2D_RECT_F { left: pad, top: pad + 2.0 * s, right: pad + 36.0 * s, bottom: pad + 38.0 * s };
        let mut controls = vec![Control { icon: Some(ICON_BACK), ..Control::new(Kind::Back, Command::Back, back, self.t(Text::FlyoutBack)) }];
        let mut y = pad + 48.0 * s;
        let field = D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 36.0 * s };
        controls.push(Control { icon: Some(ICON_SEARCH), ..Control::new(Kind::Search, Command::Focus, field, self.t(Text::FlyoutSearch)) });
        y += 48.0 * s;

        // The groups with their (matching) layouts; empty groups aren't shown
        let query = self.query().to_string();
        let searching = !query.is_empty();
        let groups: Vec<(usize, Vec<usize>)> = (0..GROUPS.len())
            .map(|g| {
                let members = self
                    .data
                    .layouts
                    .iter()
                    .enumerate()
                    .filter(|(_, (name, group))| group_index(*group) == g && (!searching || find_ignoring_case(name, &query).is_some()))
                    .map(|(i, _)| i)
                    .collect();
                (g, members)
            })
            .filter(|(_, members): &(usize, Vec<usize>)| !members.is_empty())
            .collect();
        let open: Vec<bool> = groups.iter().map(|(g, _)| searching || self.open_groups[*g]).collect();
        let hint_height = if searching && groups.is_empty() { row } else { 0.0 };
        let open_count = open.iter().filter(|o| **o).count() as f32;
        let fixed = y + groups.len() as f32 * row + open_count * 4.0 * s + hint_height + pad + FOOTER * s;
        let needs: Vec<f32> = groups.iter().zip(&open).map(|((_, members), &o)| if o { (members.len() as f32 * row).min(GROUP_ROWS * row) } else { 0.0 }).collect();
        let heights = share_heights(&needs, (PAGE_MAX_HEIGHT * s).min(self.max_height) - fixed, row);

        self.boxes.clear();
        for (((g, members), is_open), box_height) in groups.iter().zip(&open).zip(heights) {
            let (g, is_open) = (*g, *is_open);
            let header = D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + row };
            controls.push(Control {
                group: Some(g),
                detail: members.len().to_string(),
                icon: Some(if is_open { ICON_GROUP_OPEN } else { ICON_GROUP_CLOSED }),
                on: is_open,
                status: self.t(if is_open { Text::FlyoutExpanded } else { Text::FlyoutCollapsed }),
                ..Control::new(Kind::Group, Command::ToggleGroup(g), header, self.t(GROUPS[g].1))
            });
            y += row;
            if !is_open {
                continue;
            }
            let view = D2D_RECT_F { left: pad + 12.0 * s, top: y, right: width - pad, bottom: y + box_height };
            let content = members.len() as f32 * row;
            self.group_scroll[g] = self.group_scroll[g].clamp(0.0, (content - box_height).max(0.0));
            for (j, &i) in members.iter().enumerate() {
                let top = y + j as f32 * row - self.group_scroll[g];
                let rect = D2D_RECT_F { left: view.left, top, right: view.right - 10.0 * s, bottom: top + row };
                let on = self.data.selected_layout == Some(i);
                controls.push(Control {
                    clip: Some(view),
                    group: Some(g),
                    on,
                    status: if on { self.t(Text::FlyoutSelected) } else { String::new() },
                    ..Control::new(Kind::Item, Command::Action(FlyoutAction::Layout(i)), rect, self.data.layouts[i].0.clone())
                });
            }
            self.boxes.push((g, view, content));
            y += box_height + 4.0 * s;
        }
        self.hint = (hint_height > 0.0).then_some(D2D_RECT_F { left: pad + 12.0 * s, top: y, right: width - pad, bottom: y + hint_height });
        y += hint_height + pad;
        controls.extend(self.footer_controls(s, y));
        (controls, y + FOOTER * s)
    }

    /// Hands the controls with a tooltip to the tooltip window, when they changed
    fn sync_tooltips(&mut self) {
        let Some(tooltip) = self.tooltip else { return };
        let tools: Vec<(usize, RECT, String)> = self
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.tooltip.is_empty())
            .map(|(i, c)| (i, RECT { left: c.rect.left as i32, top: c.rect.top as i32, right: c.rect.right as i32, bottom: c.rect.bottom as i32 }, c.tooltip.clone()))
            .collect();
        if tools == self.tools {
            return;
        }
        // Up to lParam: the size the common controls before version 6 accept, which Keykind uses (no manifest entry)
        let size = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
        // SAFETY: our own tooltip window; the structures and the text live until SendMessageW returns (it copies the text)
        unsafe {
            for (id, _, _) in &self.tools {
                let info = TTTOOLINFOW { cbSize: size, hwnd: self.hwnd, uId: *id, ..Default::default() };
                SendMessageW(tooltip, TTM_DELTOOLW, None, Some(LPARAM(&raw const info as isize)));
            }
            for (id, rect, caption) in &tools {
                let mut wide: Vec<u16> = caption.encode_utf16().chain(std::iter::once(0)).collect();
                let info = TTTOOLINFOW { cbSize: size, uFlags: TTF_SUBCLASS, hwnd: self.hwnd, uId: *id, rect: *rect, lpszText: PWSTR(wide.as_mut_ptr()), ..Default::default() };
                SendMessageW(tooltip, TTM_ADDTOOLW, None, Some(LPARAM(&raw const info as isize)));
            }
        }
        self.tools = tools;
    }

    fn formats(&mut self, s: f32) -> windows::core::Result<()> {
        if self.formats.as_ref().is_some_and(|f| (f.scale - s).abs() < 0.01) {
            return Ok(());
        }
        let make = |size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT| -> windows::core::Result<IDWriteTextFormat> {
            // SAFETY: valid factory and strings
            unsafe {
                let format = self.dwrite.CreateTextFormat(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, w!(""))?;
                format.SetTextAlignment(align)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                // Long layout names end in "…" instead of running into the switch
                let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(&trimming, &ellipsis)?;
                Ok(format)
            }
        };
        self.formats = Some(Formats {
            scale: s,
            title: make(14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            body: make(14.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            body_right: make(14.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            small: make(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            small_bold: make(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            small_right: make(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            small_centered: make(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        });
        Ok(())
    }

    // ─── Drawing ───────────────────────────────────────────────────────────────

    fn paint(&mut self) -> windows::core::Result<()> {
        let s = self.scale();
        self.formats(s)?;
        // Some widths depend on the text formats, so place the controls again now that they exist
        self.layout_controls(s);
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
        let colors = palette(self.data.dark, &self.accent);
        let formats = self.formats.as_ref().expect("created above");
        let painter = Painter {
            rt: &target,
            d2d: &self.d2d,
            dwrite: &self.dwrite,
            stroke: &self.stroke,
            formats,
            colors: &colors,
            s,
            search: &self.search,
            all_selected: self.all_selected,
            caret: self.caret,
            query: self.query(),
        };
        let (pad, width) = (PADDING * s, WIDTH * s);
        // The window may be shorter than the page (a small work area): the footer stays at the bottom
        // While it slides only part of the window is on screen: the page keeps the height of the open window
        let room = if self.offset > 0.0 { (self.open_rect.bottom - self.open_rect.top) as f32 } else { size.height as f32 };
        let height = self.height.min(room);
        let shift = SHIFT.with(Cell::get);

        // SAFETY: drawing between BeginDraw and EndDraw on a valid target
        let result = unsafe {
            target.BeginDraw();
            let acrylic = crate::theme::transparency_enabled();
            target.Clear(Some(&color(if acrylic { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } } else { colors.panel })));
            let rt: &ID2D1RenderTarget = &target;
            rt.SetTransform(&Matrix3x2::translation(shift.0, shift.1));
            if acrylic {
                let all = D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: height };
                rt.FillRectangle(&all, &rt.CreateSolidColorBrush(&color(colors.tint), None)?);
            }

            // Footer band with a divider above it
            let footer_top = height - FOOTER * s;
            let band = D2D_RECT_F { left: 0.0, top: footer_top, right: width, bottom: height };
            rt.FillRectangle(&band, &rt.CreateSolidColorBrush(&color(if acrylic { colors.footer_tint } else { colors.footer }), None)?);
            let line = D2D_RECT_F { bottom: footer_top + 1.0, ..band };
            rt.FillRectangle(&line, &rt.CreateSolidColorBrush(&color(colors.divider), None)?);

            match self.page {
                Page::Main => {
                    // Name and status line, centred on the switch
                    let right = self.controls.first().map_or(width - pad, |c| c.rect.left - 12.0 * s);
                    let top = (PADDING_TOP + 1.0) * s;
                    label(rt, &formats.title, "Keykind", D2D_RECT_F { left: pad, top, right, bottom: top + 20.0 * s }, colors.text)?;
                    let line = D2D_RECT_F { left: pad, top: top + 22.0 * s, right, bottom: top + 38.0 * s };
                    label(rt, &formats.small, &self.status_line(), line, colors.text_secondary)?;
                }
                Page::Layouts => {
                    let title = D2D_RECT_F { left: (PAGE_PADDING + 40.0) * s, top: PAGE_PADDING * s, right: width - pad, bottom: (PAGE_PADDING + 40.0) * s };
                    label(rt, &formats.title, &self.t(Text::FlyoutLayout), title, colors.text)?;
                    if let Some(hint) = self.hint {
                        label(rt, &formats.small, &self.t(Text::FlyoutNoMatch), hint, colors.text_secondary)?;
                    }
                }
            }

            // Controls in the content area: the window may cut them off above the footer
            let content = D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: footer_top };
            for (i, control) in self.controls.iter().enumerate() {
                let clip = if control.kind == Kind::Button { None } else { Some(control.clip.unwrap_or(content)) };
                if let Some(clip) = clip {
                    rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                }
                let focused = self.focus == Some(i);
                let hovered = self.hover == Some(i);
                let pressed = hovered && self.press.is_some_and(|press| !press.dragging && press.index == Some(i));
                painter.control(control, hovered, pressed, focused)?;
                // The search field shows its focus with its accent underline
                if focused && control.kind != Kind::Search {
                    let r = control.rect;
                    let grow = if control.clip.is_some() { -s } else { 2.0 * s };
                    let ring = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: r.left - grow, top: r.top - grow, right: r.right + grow, bottom: r.bottom + grow },
                        radiusX: RADIUS * s + grow,
                        radiusY: RADIUS * s + grow,
                    };
                    rt.DrawRoundedRectangle(&ring, &rt.CreateSolidColorBrush(&color(colors.text), None)?, 2.0 * s, None);
                }
                if clip.is_some() {
                    rt.PopAxisAlignedClip();
                }
            }

            // Where each scrolling list is, as in the design: a thin thumb at the right of the box
            for &(g, view, content) in &self.boxes {
                let view_height = view.bottom - view.top;
                if content > view_height + 0.5 {
                    let track = view_height - 8.0 * s;
                    let thumb = (track * view_height / content).max(24.0 * s).min(track);
                    let top = view.top + 4.0 * s + (track - thumb) * self.group_scroll[g] / (content - view_height);
                    let bar = D2D_RECT_F { left: view.right - 5.0 * s, top, right: view.right - 2.0 * s, bottom: top + thumb };
                    rounded(rt, bar, 1.5 * s, colors.strong_fill, None)?;
                }
            }
            target.EndDraw(None, None)
        };
        if result.is_err() {
            self.target = None;
        }
        result
    }

    // ─── Input ─────────────────────────────────────────────────────────────────

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let inside = |r: &D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        self.controls.iter().position(|c| inside(&c.rect) && c.clip.is_none_or(|clip| inside(&clip)))
    }

    fn activate(&mut self, index: usize) {
        let Some(control) = self.controls.get(index).cloned() else { return };
        match control.command {
            Command::OpenLayouts => self.open_page(Page::Layouts),
            Command::Back => self.open_page(Page::Main),
            Command::Focus => {
                self.caret = self.search.len();
                self.set_focus(Some(index));
            }
            Command::ToggleGroup(g) => self.toggle_group(g, None),
            Command::Action(action) => {
                self.post(action);
                match action {
                    FlyoutAction::OpenSettings | FlyoutAction::Quit => self.hide(),
                    FlyoutAction::Layout(_) if self.page == Page::Layouts => self.open_page(Page::Main),
                    _ => {}
                }
            }
        }
    }

    /// Switches the page. The layout page starts without a search and with only the current layout's group open,
    /// scrolled to it. Keyboard focus moves to the chosen layout, or back to the arrow that opened the page.
    fn open_page(&mut self, page: Page) {
        let keyboard = self.focus.is_some();
        self.page = page;
        self.hover = None;
        self.press = None;
        if page == Page::Layouts {
            self.search.clear();
            self.caret = 0;
            self.all_selected = false;
            self.open_before_search = None;
            self.group_scroll = [0.0; 3];
            let current = self.data.selected_layout.and_then(|i| self.data.layouts.get(i)).map_or(0, |(_, group)| group_index(*group));
            self.open_groups = std::array::from_fn(|g| g == current);
        }
        self.focus = None;
        self.place();
        let target = match page {
            Page::Layouts => self.controls.iter().position(|c| c.kind == Kind::Item && c.on),
            Page::Main => self.controls.iter().position(|c| c.kind == Kind::SplitArrow),
        };
        if let Some(index) = target {
            self.scroll_into_view(index);
        }
        if keyboard {
            self.set_focus(Some(target.unwrap_or(0)));
        }
        self.redraw();
    }

    /// Opens or closes a group (not while searching, when every group with a match is open); `focus_header` puts the
    /// keyboard focus on its header afterwards
    fn toggle_group(&mut self, g: usize, open: Option<bool>) {
        if !self.query().is_empty() {
            return;
        }
        let was_list = self.focus.and_then(|i| self.controls.get(i)).is_some_and(Control::in_list);
        self.open_groups[g] = open.unwrap_or(!self.open_groups[g]);
        self.place();
        if was_list {
            let header = self.controls.iter().position(|c| c.kind == Kind::Group && c.group == Some(g));
            self.set_focus(header);
        }
        self.redraw();
    }

    fn post(&self, action: FlyoutAction) {
        // SAFETY: plain FFI call to the tray window
        let _ = unsafe { PostMessageW(Some(self.owner), WM_FLYOUT_ACTION, WPARAM(action.code()), LPARAM(0)) };
    }

    /// Moves the keyboard focus, scrolls a layout into its box, and tells screen readers
    fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        if let Some(index) = focus {
            self.scroll_into_view(index);
            // SAFETY: plain FFI call to our own window
            let _ = unsafe { PostMessageW(Some(self.hwnd), WM_FOCUS_EVENT, WPARAM(index), LPARAM(0)) };
        }
        self.redraw();
    }

    /// Scrolls a layout's group so the layout is inside the box
    fn scroll_into_view(&mut self, index: usize) {
        let Some((Some(clip), Some(g), rect)) = self.controls.get(index).map(|c| (c.clip, c.group, c.rect)) else { return };
        let delta = if rect.top < clip.top { rect.top - clip.top } else if rect.bottom > clip.bottom { rect.bottom - clip.bottom } else { 0.0 };
        if delta != 0.0 {
            self.group_scroll[g] += delta;
            self.layout_controls(self.scale());
        }
    }

    fn move_focus(&mut self, forward: bool) {
        let count = self.controls.len();
        if count == 0 {
            return;
        }
        let next = match (self.focus, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(i), true) => (i + 1) % count,
            (Some(i), false) => (i + count - 1) % count,
        };
        self.set_focus(Some(next));
    }

    /// Tab: every control on the main page; on the layout page back, search, the list (as one stop: the focused or
    /// current layout), settings, quit
    fn tab(&mut self, forward: bool) {
        if self.page != Page::Layouts {
            self.move_focus(forward);
            return;
        }
        let focused = self.focus.filter(|&i| self.controls.get(i).is_some_and(Control::in_list));
        let list = focused
            .or_else(|| self.controls.iter().position(|c| c.kind == Kind::Item && c.on))
            .or_else(|| self.controls.iter().position(Control::in_list));
        let mut stops: Vec<usize> = self.controls.iter().enumerate().filter(|(_, c)| !c.in_list()).map(|(i, _)| i).collect();
        if let Some(list) = list {
            let at = stops.iter().position(|&i| i > list).unwrap_or(stops.len());
            stops.insert(at, list);
        }
        let current = self.focus.and_then(|f| stops.iter().position(|&i| i == f || (Some(f) == focused && i == list.unwrap_or(usize::MAX))));
        let next = match (current, forward) {
            (None, true) => 0,
            (None, false) => stops.len() - 1,
            (Some(i), true) => (i + 1) % stops.len(),
            (Some(i), false) => (i + stops.len() - 1) % stops.len(),
        };
        self.set_focus(Some(stops[next]));
    }

    /// Esc and Backspace go back from the layout page; Esc closes the main page
    fn escape(&mut self, close: bool) {
        match self.page {
            Page::Layouts => self.open_page(Page::Main),
            Page::Main if close => self.hide(),
            Page::Main => {}
        }
    }

    fn focused_kind(&self) -> Option<Kind> {
        self.focus.and_then(|i| self.controls.get(i)).map(|c| c.kind)
    }

    fn focus_search(&mut self) {
        if self.focused_kind() != Some(Kind::Search) {
            self.caret = self.search.len();
            let search = self.controls.iter().position(|c| c.kind == Kind::Search);
            self.set_focus(search);
        }
    }

    /// New search text: the first search remembers which groups were open, clearing it brings them back
    fn set_search(&mut self, search: String, caret: usize) {
        let (was, now) = (!self.query().is_empty(), !search.trim().is_empty());
        if !was && now {
            self.open_before_search = Some(self.open_groups);
        }
        if was && !now {
            if let Some(open) = self.open_before_search.take() {
                self.open_groups = open;
            }
        }
        self.search = search;
        self.all_selected = false;
        self.caret = caret.min(self.search.len());
        self.group_scroll = [0.0; 3];
        self.place();
        if !now {
            if let Some(current) = self.controls.iter().position(|c| c.kind == Kind::Item && c.on) {
                self.scroll_into_view(current);
            }
        }
        self.redraw();
    }

    fn insert(&mut self, typed: &str) {
        // A selection (all of it) is replaced
        let (mut search, caret) = if self.all_selected { (String::new(), 0) } else { (self.search.clone(), self.caret) };
        search.insert_str(caret, typed);
        self.set_search(search, caret + typed.len());
    }

    /// Ctrl+V: the first line of the clipboard's text, trimmed
    fn paste(&mut self) {
        if self.page != Page::Layouts {
            return;
        }
        if let Some(text) = clipboard_line() {
            self.focus_search();
            if !text.is_empty() {
                self.insert(&text);
            }
            self.redraw();
        }
    }

    /// Where the IME's composition window goes: the search field's caret, in client pixels (x, bottom of the text)
    fn caret_point(&self) -> Option<POINT> {
        let r = self.controls.iter().find(|c| c.kind == Kind::Search)?.rect;
        let s = self.scale();
        let area_width = r.right - r.left - 44.0 * s;
        let caret_x = self.measured(|f| &f.body, &self.search[..self.caret], 0.0);
        let shift = (caret_x - area_width + 2.0 * s).max(0.0);
        Some(POINT { x: (r.left + 34.0 * s + caret_x - shift) as i32, y: ((r.top + r.bottom) / 2.0 + 9.0 * s) as i32 })
    }

    /// Tells the IME where to put its composition and candidate windows (physical pixels, like all our coordinates)
    fn place_ime_windows(&self) {
        let Some(point) = self.caret_point() else { return };
        // SAFETY: plain FFI calls with valid structs; the context is released
        unsafe {
            let context = ImmGetContext(self.hwnd);
            if context.is_invalid() {
                return;
            }
            let composition = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: point, rcArea: Default::default() };
            let _ = ImmSetCompositionWindow(context, &composition);
            let candidate = CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_CANDIDATEPOS, ptCurrentPos: point, rcArea: Default::default() };
            let _ = ImmSetCandidateWindow(context, &candidate);
            let _ = ImmReleaseContext(self.hwnd, context);
        }
    }

    /// A character typed on the layout page goes into the search field, wherever the focus is
    fn char_typed(&mut self, unit: u16) {
        if self.page != Page::Layouts {
            return;
        }
        let typed = match (self.pending_surrogate.take(), unit) {
            (_, 0xD800..=0xDBFF) => {
                self.pending_surrogate = Some(unit);
                return;
            }
            (Some(high), 0xDC00..=0xDFFF) => String::from_utf16(&[high, unit]).ok(),
            (_, 0x20..) if unit != 0x7F => String::from_utf16(&[unit]).ok(),
            _ => None,
        };
        let Some(typed) = typed else { return };
        // A space that doesn't go after text is Space pressing a button
        if typed == " " && self.focused_kind() != Some(Kind::Search) {
            return;
        }
        self.focus_search();
        self.insert(&typed);
    }

    /// Caret movement and deletion in the search field
    fn edit_search(&mut self, key: u16) {
        if self.all_selected {
            // The selection is all of the text: Backspace and Delete remove it, movement ends it
            if key == VK_BACK.0 || key == VK_DELETE.0 {
                self.set_search(String::new(), 0);
            } else {
                self.all_selected = false;
                self.caret = if key == VK_LEFT.0 || key == VK_HOME.0 { 0 } else { self.search.len() };
            }
            self.redraw();
            return;
        }
        let before = self.search[..self.caret].chars().next_back().map_or(0, char::len_utf8);
        let after = self.search[self.caret..].chars().next().map_or(0, char::len_utf8);
        match key {
            k if k == VK_LEFT.0 => self.caret -= before,
            k if k == VK_RIGHT.0 => self.caret += after,
            k if k == VK_HOME.0 => self.caret = 0,
            k if k == VK_END.0 => self.caret = self.search.len(),
            k if k == VK_BACK.0 && before > 0 => {
                let mut search = self.search.clone();
                search.replace_range(self.caret - before..self.caret, "");
                self.set_search(search, self.caret - before);
            }
            k if k == VK_DELETE.0 && after > 0 => {
                let mut search = self.search.clone();
                search.replace_range(self.caret..self.caret + after, "");
                self.set_search(search, self.caret);
            }
            _ => {}
        }
        self.redraw();
    }

    fn key_down(&mut self, key: u16) {
        let kind = self.focused_kind();
        let in_search = kind == Some(Kind::Search);
        let in_list = self.focus.and_then(|i| self.controls.get(i)).is_some_and(Control::in_list);
        let group = self.focus.and_then(|i| self.controls.get(i)).and_then(|c| c.group);
        let list: Vec<usize> = self.controls.iter().enumerate().filter(|(_, c)| c.in_list()).map(|(i, _)| i).collect();
        // SAFETY: plain FFI call
        let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        match key {
            k if ctrl && k == u16::from(b'V') => self.paste(),
            k if ctrl && k == u16::from(b'A') && self.page == Page::Layouts => {
                self.focus_search();
                self.all_selected = !self.search.is_empty();
                self.redraw();
            }
            k if k == VK_TAB.0 => {
                // SAFETY: plain FFI call
                let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                self.tab(!back);
            }
            k if in_search && [VK_LEFT.0, VK_RIGHT.0, VK_HOME.0, VK_END.0, VK_BACK.0, VK_DELETE.0].contains(&k) => self.edit_search(k),
            // Left closes the group (from a layout or its header), Right opens it
            k if k == VK_LEFT.0 && in_list && group.is_some_and(|g| self.open_groups[g]) && self.query().is_empty() => self.toggle_group(group.unwrap_or(0), Some(false)),
            k if k == VK_RIGHT.0 && kind == Some(Kind::Group) && group.is_some_and(|g| !self.open_groups[g]) => self.toggle_group(group.unwrap_or(0), Some(true)),
            k if k == VK_RIGHT.0 || k == VK_DOWN.0 => self.move_focus(true),
            k if k == VK_LEFT.0 || k == VK_UP.0 => self.move_focus(false),
            // Home, End, Page Up and Page Down move in the layout list
            k if [VK_HOME.0, VK_END.0, VK_PRIOR.0, VK_NEXT.0].contains(&k) && !list.is_empty() => {
                let at = self.focus.and_then(|f| list.iter().position(|&i| i == f));
                let last = list.len() - 1;
                let page = GROUP_ROWS as usize;
                let next = match k {
                    k if k == VK_HOME.0 => 0,
                    k if k == VK_END.0 => last,
                    k if k == VK_PRIOR.0 => at.map_or(0, |a| a.saturating_sub(page)),
                    _ => at.map_or(0, |a| (a + page).min(last)),
                };
                self.set_focus(Some(list[next]));
            }
            // Enter in the search field chooses the first match
            k if k == VK_RETURN.0 && in_search => {
                if let Some(first) = self.controls.iter().position(|c| c.kind == Kind::Item).filter(|_| !self.query().is_empty()) {
                    self.activate(first);
                }
            }
            k if (k == VK_RETURN.0 || k == VK_SPACE.0) && !in_search => {
                if let Some(index) = self.focus {
                    self.activate(index);
                }
            }
            // Esc clears the search first, then goes back
            k if k == VK_ESCAPE.0 && self.page == Page::Layouts && !self.search.is_empty() => self.set_search(String::new(), 0),
            k if k == VK_ESCAPE.0 => self.escape(true),
            k if k == VK_BACK.0 && self.page == Page::Layouts && !self.search.is_empty() => {
                self.focus_search();
                self.edit_search(k);
            }
            k if k == VK_BACK.0 => self.escape(false),
            _ => {}
        }
    }

    /// Scrolls the list under the point by a wheel `delta` (120 per notch)
    fn wheel(&mut self, x: f32, y: f32, delta: f32) {
        let s = self.scale();
        let Some(&(g, _, _)) = self.boxes.iter().find(|(_, view, _)| x >= view.left && x < view.right && y >= view.top && y < view.bottom) else { return };
        self.group_scroll[g] -= delta / 120.0 * WHEEL_ROWS * ROW * s;
        self.layout_controls(s);
        self.hover = self.hit(x, y);
        self.redraw();
    }

    fn pointer_down(&mut self, x: f32, y: f32) {
        let group = self.boxes.iter().find(|(_, view, content)| x >= view.left && x < view.right && y >= view.top && y < view.bottom && *content > view.bottom - view.top).map(|(g, _, _)| *g);
        self.press = Some(Press { y, index: self.hit(x, y), group, scroll: group.map_or(0.0, |g| self.group_scroll[g]), dragging: false });
        self.redraw();
    }

    /// Drags a group's list once the press moved a few pixels
    fn pointer_move(&mut self, y: f32) {
        let s = self.scale();
        let Some(press) = self.press.as_mut() else { return };
        let Some(g) = press.group else { return };
        if !press.dragging && (y - press.y).abs() > 4.0 * s {
            press.dragging = true;
        }
        if press.dragging {
            let scroll = press.scroll - (y - press.y);
            self.group_scroll[g] = scroll;
            self.hover = None;
            self.layout_controls(s);
            self.redraw();
        }
    }

    /// A press that wasn't a drag clicks the control under it
    fn pointer_up(&mut self, x: f32, y: f32) {
        let dragged = self.press.take().is_some_and(|press| press.dragging);
        if dragged {
            return;
        }
        if let Some(index) = self.hit(x, y) {
            if self.controls[index].kind != Kind::Search {
                self.focus = None;
            }
            self.activate(index);
        }
    }

    fn accessible(&self) -> AccessibleState {
        let keys = self
            .controls
            .iter()
            .enumerate()
            .map(|(i, c)| AccessibleKey {
                id: format!("flyout-{i}"),
                name: c.caption.clone(),
                description: c.tooltip.clone(),
                status: c.status.clone(),
                left: c.rect.left,
                top: c.rect.top,
                width: c.rect.right - c.rect.left,
                height: c.rect.bottom - c.rect.top,
                invokable: c.kind != Kind::Search,
                value: (c.kind == Kind::Search).then(|| self.search.clone()),
            })
            .collect();
        let name = match self.page {
            Page::Main => "Keykind".to_string(),
            Page::Layouts => self.t(Text::FlyoutLayout),
        };
        AccessibleState { name, keys, invoke: Some(invoke_from_screen_reader), keyboard: true, focus: self.focus, set_value: Some(set_value_from_screen_reader) }
    }
}

fn invoke_from_screen_reader(index: usize) {
    with_flyout(|flyout| flyout.activate(index));
}

fn set_value_from_screen_reader(_index: usize, value: String) {
    with_flyout(|flyout| {
        flyout.focus_search();
        let caret = value.len();
        flyout.set_search(value, caret);
    });
}

fn accessible_state() -> Option<AccessibleState> {
    with_flyout(|flyout| flyout.accessible())
}

// ─── Icons ─────────────────────────────────────────────────────────────────────

/// A piece of an icon outline in its 16 × 16 box, absolute
#[derive(Clone, Copy, Debug, PartialEq)]
enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Arc { x: f32, y: f32, rx: f32, ry: f32, rotation: f32, large: bool, clockwise: bool },
    Close,
}

/// Reads the SVG path data the icons use: M, L, H, V, A and Z, relative in lower case, repeated arguments
fn parse_path(path: &str) -> Vec<Segment> {
    let bytes = path.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < bytes.len() && (bytes[*i] == b' ' || bytes[*i] == b',' || bytes[*i].is_ascii_whitespace()) {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Option<f32> {
        skip(i);
        let start = *i;
        if *i < bytes.len() && (bytes[*i] == b'-' || bytes[*i] == b'+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < bytes.len() && (bytes[*i].is_ascii_digit() || (bytes[*i] == b'.' && !dot)) {
            dot |= bytes[*i] == b'.';
            *i += 1;
        }
        path.get(start..*i)?.parse().ok()
    };
    let mut segments = Vec::new();
    let (mut x, mut y, mut start) = (0.0, 0.0, (0.0, 0.0));
    let mut command = b'M';
    let mut closed = false;
    loop {
        skip(&mut i);
        let Some(&c) = bytes.get(i) else { break };
        if c.is_ascii_alphabetic() {
            command = c;
            i += 1;
            if c.eq_ignore_ascii_case(&b'z') {
                segments.push(Segment::Close);
                (x, y) = start;
                closed = true;
                continue;
            }
        } else if command.eq_ignore_ascii_case(&b'z') {
            break;
        }
        let relative = command.is_ascii_lowercase();
        let (ox, oy) = if relative { (x, y) } else { (0.0, 0.0) };
        let upper = command.to_ascii_uppercase();
        // Drawing on after a Z starts a new figure where the last one began
        if closed && upper != b'M' {
            segments.push(Segment::Move(x, y));
        }
        closed = false;
        let parsed = match upper {
            b'M' | b'L' => number(&mut i).zip(number(&mut i)).map(|(px, py)| {
                (x, y) = (px + ox, py + oy);
                if upper == b'M' {
                    start = (x, y);
                    // Further pairs after a move are lines
                    command = if relative { b'l' } else { b'L' };
                    Segment::Move(x, y)
                } else {
                    Segment::Line(x, y)
                }
            }),
            b'H' => number(&mut i).map(|px| {
                x = px + ox;
                Segment::Line(x, y)
            }),
            b'V' => number(&mut i).map(|py| {
                y = py + oy;
                Segment::Line(x, y)
            }),
            b'A' => (|| {
                let (rx, ry, rotation) = (number(&mut i)?, number(&mut i)?, number(&mut i)?);
                let (large, sweep) = (number(&mut i)?, number(&mut i)?);
                let (px, py) = (number(&mut i)?, number(&mut i)?);
                (x, y) = (px + ox, py + oy);
                Some(Segment::Arc { x, y, rx, ry, rotation, large: large != 0.0, clockwise: sweep != 0.0 })
            })(),
            _ => None,
        };
        match parsed {
            Some(segment) => segments.push(segment),
            None => break,
        }
    }
    segments
}

struct Painter<'a> {
    rt: &'a ID2D1RenderTarget,
    d2d: &'a ID2D1Factory,
    dwrite: &'a IDWriteFactory,
    stroke: &'a ID2D1StrokeStyle,
    formats: &'a Formats,
    colors: &'a Palette,
    s: f32,
    /// The search field's text and caret, and the trimmed text the layouts are filtered by
    search: &'a str,
    caret: usize,
    all_selected: bool,
    query: &'a str,
}

impl Painter<'_> {
    /// Draws `icon` `size` pixels big, centred on `rect`
    unsafe fn icon(&self, icon: Icon, rect: D2D_RECT_F, size: f32, c: Rgba) -> windows::core::Result<()> {
        let k = size / 16.0;
        let (left, top) = ((rect.left + rect.right - size) / 2.0, (rect.top + rect.bottom - size) / 2.0);
        let point = |x: f32, y: f32| Vector2 { X: left + x * k, Y: top + y * k };
        // SAFETY: valid factory and render target inside BeginDraw; the sink is closed before the geometry is drawn
        unsafe {
            let geometry: ID2D1PathGeometry = self.d2d.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            let (mut open, mut current) = (false, (0.0, 0.0));
            for segment in parse_path(icon.path) {
                match segment {
                    Segment::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_HOLLOW);
                        (open, current) = (true, (x, y));
                    }
                    Segment::Line(x, y) | Segment::Arc { x, y, .. } => {
                        if !open {
                            sink.BeginFigure(point(current.0, current.1), D2D1_FIGURE_BEGIN_HOLLOW);
                            open = true;
                        }
                        if let Segment::Arc { rx, ry, rotation, large, clockwise, .. } = segment {
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: point(x, y),
                                size: D2D_SIZE_F { width: rx * k, height: ry * k },
                                rotationAngle: rotation,
                                sweepDirection: if clockwise { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                                arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                            });
                        } else {
                            sink.AddLine(point(x, y));
                        }
                        current = (x, y);
                    }
                    Segment::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            self.rt.DrawGeometry(&geometry, &self.rt.CreateSolidColorBrush(&color(c), None)?, icon.stroke * k, self.stroke);
        }
        Ok(())
    }

    /// The hover overlay of one part of the split tile, rounded where the part meets the tile's corners
    unsafe fn part_hover(&self, control: &Control, fill: Rgba) -> windows::core::Result<()> {
        // SAFETY: valid render target inside BeginDraw; the clip is popped again
        unsafe {
            self.rt.PushAxisAlignedClip(&control.rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let result = rounded(self.rt, control.frame, RADIUS * self.s, fill, None);
            self.rt.PopAxisAlignedClip();
            result
        }
    }

    /// The label below a tile
    unsafe fn tile_label(&self, control: &Control) -> windows::core::Result<()> {
        let (gap, height, width) = TILE_LABEL;
        let (f, s) = (control.frame, self.s);
        let middle = (f.left + f.right) / 2.0;
        let rect = D2D_RECT_F { left: middle - width / 2.0 * s, top: f.bottom + gap * s, right: middle + width / 2.0 * s, bottom: f.bottom + (gap + height) * s };
        // SAFETY: valid render target inside BeginDraw
        unsafe { label(self.rt, &self.formats.small_centered, &control.caption, rect, self.colors.text) }
    }

    /// Text at the left of `rect`, its part that matches the search in semibold
    unsafe fn highlighted(&self, caption: &str, rect: D2D_RECT_F, c: Rgba) -> windows::core::Result<()> {
        // SAFETY: valid factory, format and render target inside BeginDraw
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide(caption), &self.formats.body, (rect.right - rect.left).max(1.0), rect.bottom - rect.top)?;
            if let Some((start, length)) = find_ignoring_case(caption, self.query) {
                layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_RANGE { startPosition: start as u32, length: length as u32 })?;
            }
            self.rt.DrawTextLayout(Vector2 { X: rect.left, Y: rect.top }, &layout, &self.rt.CreateSolidColorBrush(&color(c), None)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
        Ok(())
    }

    /// The search field: icon, text or placeholder, the caret when focused; the text scrolls to keep the caret seen
    unsafe fn search_field(&self, control: &Control, hovered: bool, focused: bool) -> windows::core::Result<()> {
        let (r, s, colors) = (control.rect, self.s, self.colors);
        // SAFETY: valid factory, format and render target inside BeginDraw; the clip is popped again
        unsafe {
            let fill = if focused { colors.input_active } else if hovered { colors.control_fill_hover } else { colors.control_fill };
            rounded(self.rt, r, RADIUS * s, fill, Some(colors.control_stroke))?;
            // The underline: 2 accent pixels with the focus, 1 strong stroke pixel without
            let (thickness, underline) = if focused { (2.0 * s, colors.accent) } else { (1.0 * s, colors.strong_stroke) };
            self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let bottom = D2D_RECT_F { top: r.bottom - thickness, ..r };
            self.rt.FillRectangle(&bottom, &self.rt.CreateSolidColorBrush(&color(underline), None)?);
            self.rt.PopAxisAlignedClip();
            let symbol = D2D_RECT_F { left: r.left + 10.0 * s, right: r.left + 26.0 * s, ..r };
            self.icon(control.icon.unwrap_or(ICON_SEARCH), symbol, 16.0 * s, colors.text_secondary)?;
            let area = D2D_RECT_F { left: r.left + 34.0 * s, right: r.right - 10.0 * s, ..r };
            if self.search.is_empty() {
                label(self.rt, &self.formats.body, &control.caption, area, colors.text_secondary)?;
            }
            let caret_x = measure(self.dwrite, &self.formats.body, &self.search[..self.caret])?;
            let shift = (caret_x - (area.right - area.left) + 2.0 * s).max(0.0);
            self.rt.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            if self.all_selected && !self.search.is_empty() {
                let middle = (r.top + r.bottom) / 2.0;
                let end = measure(self.dwrite, &self.formats.body, self.search)?;
                let selection = D2D_RECT_F { left: area.left - shift, top: middle - 9.0 * s, right: area.left - shift + end, bottom: middle + 9.0 * s };
                self.rt.FillRectangle(&selection, &self.rt.CreateSolidColorBrush(&color(Rgba { a: 0.35, ..colors.accent }), None)?);
            }
            if !self.search.is_empty() {
                let layout = self.dwrite.CreateTextLayout(&wide(self.search), &self.formats.body, 10_000.0, r.bottom - r.top)?;
                self.rt.DrawTextLayout(Vector2 { X: area.left - shift, Y: r.top }, &layout, &self.rt.CreateSolidColorBrush(&color(colors.text), None)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            }
            if focused {
                let x = (area.left + caret_x - shift).round();
                let middle = (r.top + r.bottom) / 2.0;
                let caret = D2D_RECT_F { left: x, top: middle - 9.0 * s, right: x + s.max(1.0), bottom: middle + 9.0 * s };
                self.rt.FillRectangle(&caret, &self.rt.CreateSolidColorBrush(&color(colors.text), None)?);
            }
            self.rt.PopAxisAlignedClip();
        }
        Ok(())
    }

    unsafe fn control(&self, control: &Control, hovered: bool, pressed: bool, focused: bool) -> windows::core::Result<()> {
        let (r, s, colors, formats) = (control.rect, self.s, self.colors, self.formats);
        let icon = control.icon.unwrap_or(ICON_CHEVRON);
        // Subtle controls (no fill of their own) under the pointer
        let subtle = if pressed { colors.subtle_pressed } else { colors.subtle_hover };
        // SAFETY: valid render target inside BeginDraw
        unsafe {
            match control.kind {
                Kind::Switch => {
                    // Label, then the track, centred in a 40 high row
                    let middle = (r.top + r.bottom) / 2.0;
                    let track = D2D_RECT_F { left: r.right - 42.0 * s, top: middle - 10.0 * s, right: r.right - 2.0 * s, bottom: middle + 10.0 * s };
                    let caption = D2D_RECT_F { left: r.left, right: track.left - 10.0 * s, ..r };
                    label(self.rt, &formats.body_right, &control.detail, caption, colors.text)?;
                    let knob_x = if control.on {
                        rounded(self.rt, track, 10.0 * s, if pressed { colors.accent_pressed } else if hovered { colors.accent_hover } else { colors.accent }, None)?;
                        track.right - 10.0 * s
                    } else {
                        rounded(self.rt, track, 10.0 * s, if hovered { colors.control_fill_hover } else { colors.control_fill }, Some(colors.strong_stroke))?;
                        track.left + 10.0 * s
                    };
                    let knob = D2D1_ELLIPSE { point: Vector2 { X: knob_x, Y: middle }, radiusX: 6.0 * s, radiusY: 6.0 * s };
                    self.rt.FillEllipse(&knob, &self.rt.CreateSolidColorBrush(&color(if control.on { colors.on_accent } else { colors.strong_fill }), None)?);
                }
                Kind::Banner => {
                    // Calm accent tint: information, not a warning
                    rounded(self.rt, r, RADIUS * s, colors.accent.with_alpha(if pressed { 0.15 } else if hovered { 0.30 } else { 0.20 }), Some(colors.accent.with_alpha(0.5)))?;
                    let caption = D2D_RECT_F { left: r.left + 12.0 * s, right: r.right - 34.0 * s, ..r };
                    label(self.rt, &formats.small, &control.caption, caption, colors.text)?;
                    label(self.rt, &formats.body_right, &control.detail, caption, colors.text)?;
                    let chevron = D2D_RECT_F { left: r.right - 32.0 * s, right: r.right - 8.0 * s, ..r };
                    self.icon(icon, chevron, 14.0 * s, colors.text)?;
                }
                Kind::SplitMain => {
                    // The whole tile, then this part; in the accent colour while on, like a Tile
                    let (fill, border, fg) = if control.on { (colors.accent, colors.accent, colors.on_accent) } else { (colors.control_fill, colors.control_stroke, colors.text) };
                    rounded(self.rt, control.frame, RADIUS * s, fill, Some(border))?;
                    if hovered || pressed {
                        let over = match (control.on, pressed) {
                            (true, true) => colors.accent_pressed,
                            (true, false) => colors.accent_hover,
                            (false, _) => subtle,
                        };
                        self.part_hover(control, over)?;
                    }
                    self.icon(icon, r, 16.0 * s, fg)?;
                    self.tile_label(control)?;
                }
                Kind::SplitArrow => {
                    if hovered || pressed {
                        let over = match (control.on, pressed) {
                            (true, true) => colors.accent_pressed,
                            (true, false) => colors.accent_hover,
                            (false, _) => subtle,
                        };
                        self.part_hover(control, over)?;
                    }
                    // The divider between the parts: on the accent a faint line in the text colour on it
                    let divider = if control.on { colors.on_accent.with_alpha(0.35) } else { colors.divider };
                    let line = D2D_RECT_F { left: r.left - 1.0 * s, top: r.top + 12.0 * s, right: r.left, bottom: r.bottom - 12.0 * s };
                    self.rt.FillRectangle(&line, &self.rt.CreateSolidColorBrush(&color(divider), None)?);
                    self.icon(icon, r, 14.0 * s, if control.on { colors.on_accent } else { colors.text })?;
                }
                Kind::Tile => {
                    let (fill, border, fg) = match (control.on, pressed, hovered) {
                        (true, true, _) => (colors.accent_pressed, colors.accent_pressed, colors.on_accent),
                        (true, false, true) => (colors.accent_hover, colors.accent_hover, colors.on_accent),
                        (true, false, false) => (colors.accent, colors.accent, colors.on_accent),
                        (false, true, _) => (colors.control_fill_pressed, colors.control_stroke, colors.text_secondary),
                        (false, false, true) => (colors.control_fill_hover, colors.control_stroke, colors.text),
                        (false, false, false) => (colors.control_fill, colors.control_stroke, colors.text),
                    };
                    rounded(self.rt, r, RADIUS * s, fill, Some(border))?;
                    self.icon(icon, r, 16.0 * s, fg)?;
                    self.tile_label(control)?;
                }
                Kind::Button => {
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, subtle, None)?;
                    }
                    let symbol = D2D_RECT_F { left: r.left + 8.0 * s, right: r.left + 24.0 * s, ..r };
                    self.icon(icon, symbol, 16.0 * s, colors.text)?;
                    let caption = D2D_RECT_F { left: r.left + 32.0 * s, right: r.right - 4.0 * s, ..r };
                    label(self.rt, &formats.small, &control.caption, caption, colors.text)?;
                }
                Kind::Back => {
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, subtle, None)?;
                    }
                    self.icon(icon, r, 16.0 * s, colors.text)?;
                }
                Kind::Search => self.search_field(control, hovered, focused)?,
                Kind::Group => {
                    // Chevron, name in semibold, the number of layouts at the right
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, subtle, None)?;
                    }
                    let chevron = D2D_RECT_F { left: r.left + 8.0 * s, right: r.left + 20.0 * s, ..r };
                    self.icon(icon, chevron, 12.0 * s, colors.text)?;
                    let caption = D2D_RECT_F { left: r.left + 28.0 * s, right: r.right - 12.0 * s, ..r };
                    label(self.rt, &formats.small_right, &control.detail, caption, colors.text_secondary)?;
                    label(self.rt, &formats.small_bold, &control.caption, D2D_RECT_F { right: caption.right - 32.0 * s, ..caption }, colors.text)?;
                }
                Kind::Item => {
                    // The current layout: a hover tint and an accent bar at its left
                    if control.on {
                        rounded(self.rt, r, RADIUS * s, colors.subtle_hover, None)?;
                        let middle = (r.top + r.bottom) / 2.0;
                        let bar = D2D_RECT_F { left: r.left, top: middle - 8.0 * s, right: r.left + 3.0 * s, bottom: middle + 8.0 * s };
                        rounded(self.rt, bar, 1.5 * s, colors.accent, None)?;
                    }
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, subtle, None)?;
                    }
                    let caption = D2D_RECT_F { left: r.left + 15.0 * s, right: r.right - 12.0 * s, ..r };
                    self.highlighted(&control.caption, caption, colors.text)?;
                }
            }
        }
        Ok(())
    }
}

// ─── Window procedure ──────────────────────────────────────────────────────────

/// Client coordinates of a mouse message
fn client_point(lparam: LPARAM) -> (f32, f32) {
    let shift = SHIFT.with(Cell::get);
    (f32::from(lparam.0 as u16 as i16) - shift.0, f32::from((lparam.0 >> 16) as u16 as i16) - shift.1)
}

/// Client coordinates of a message with screen coordinates (wheel, pointer)
fn screen_point(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let mut point = POINT { x: i32::from(lparam.0 as u16 as i16), y: i32::from((lparam.0 >> 16) as u16 as i16) };
    // SAFETY: our own window
    let _ = unsafe { ScreenToClient(hwnd, &mut point) };
    let shift = SHIFT.with(Cell::get);
    (point.x as f32 - shift.0, point.y as f32 - shift.1)
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: standard paint cycle on our own window
            unsafe {
                BeginPaint(hwnd, &mut paint);
                with_flyout(|flyout| {
                    if let Err(e) = flyout.paint() {
                        debug_log!("Could not draw the flyout: {e}");
                    }
                });
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        WM_FRAME => {
            FRAME_POSTED.store(false, Ordering::Release);
            // Busy flyout state (a message during one of its calls): the next frame catches up
            let running = FLYOUT.with(|cell| cell.try_borrow_mut().map_or(true, |mut flyout| flyout.as_mut().is_some_and(Flyout::step)));
            if !running {
                TICKING.store(false, Ordering::Release);
            }
            return LRESULT(0);
        }
        // Closes when another window gets the focus, like Windows' own flyouts
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && !PINNED.with(|cell| cell.get()) => {
            with_flyout(Flyout::hide);
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            with_flyout(|flyout| {
                if !flyout.tracking_mouse {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    // SAFETY: valid structure for our own window
                    flyout.tracking_mouse = unsafe { TrackMouseEvent(&mut track) }.is_ok();
                }
                flyout.pointer_move(y);
                let hover = if flyout.press.is_some_and(|press| press.dragging) { None } else { flyout.hit(x, y) };
                if hover != flyout.hover {
                    flyout.hover = hover;
                    flyout.redraw();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_flyout(|flyout| {
                flyout.tracking_mouse = false;
                flyout.hover = None;
                flyout.redraw();
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            with_flyout(|flyout| flyout.visible.then(|| flyout.pointer_down(x, y)));
            // SAFETY: our own window; the capture keeps a drag going outside it
            unsafe { SetCapture(hwnd) };
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = client_point(lparam);
            // SAFETY: plain FFI call
            let _ = unsafe { ReleaseCapture() };
            with_flyout(|flyout| flyout.pointer_up(x, y));
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let (x, y) = screen_point(hwnd, lparam);
            let delta = f32::from((wparam.0 >> 16) as u16 as i16);
            with_flyout(|flyout| flyout.wheel(x, y, delta));
            return LRESULT(0);
        }
        // Touch and pen: a tap clicks, a drag scrolls a group's list
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            let mut kind = POINTER_INPUT_TYPE::default();
            // SAFETY: plain FFI call with a valid out pointer
            let known = unsafe { GetPointerType((wparam.0 & 0xFFFF) as u32, &mut kind) }.is_ok();
            if known && (kind == PT_TOUCH || kind == PT_PEN) {
                let (x, y) = screen_point(hwnd, lparam);
                with_flyout(|flyout| match msg {
                    WM_POINTERDOWN => flyout.pointer_down(x, y),
                    WM_POINTERUPDATE => flyout.pointer_move(y),
                    _ => flyout.pointer_up(x, y),
                });
                return LRESULT(0);
            }
        }
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            // Not while it slides away
            with_flyout(|flyout| flyout.visible.then(|| flyout.key_down(key)));
            return LRESULT(0);
        }
        WM_CHAR => {
            let unit = wparam.0 as u16;
            with_flyout(|flyout| flyout.visible.then(|| flyout.char_typed(unit)));
            return LRESULT(0);
        }
        WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION => {
            with_flyout(|flyout| flyout.place_ime_windows());
        }
        WM_FOCUS_EVENT => {
            uia::focus_changed(hwnd, accessible_state, wparam.0);
            return LRESULT(0);
        }
        WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
            let root = with_flyout(|flyout| flyout.uia_root.get_or_insert_with(|| uia::Root::create(hwnd, accessible_state)).clone());
            if let Some(root) = root {
                // SAFETY: answers WM_GETOBJECT with our provider
                return unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) };
            }
        }
        // Transparency effects, light or dark, or the accent colour may have changed
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            with_flyout(Flyout::colors_changed);
        }
        WM_CLOSE => {
            with_flyout(Flyout::hide);
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: passes the unchanged arguments on
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_text_is_one_trimmed_line() {
        assert_eq!(first_line("  Neo 2 \r\nsecond"), "Neo 2");
        assert_eq!(first_line("\n\nx"), "");
        assert_eq!(first_line("a\tb\u{7}"), "a b");
        assert_eq!(first_line(""), "");
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn opens_above_the_tray_icon() {
        let work = rect(0, 0, 1920, 1020);
        // Centred on the icon
        assert_eq!(position(work, Edge::Bottom, POINT { x: 1500, y: 1050 }, 450, 530, 15), (1275, 475));
        // Near the right edge: kept inside with the gap
        assert_eq!(position(work, Edge::Bottom, POINT { x: 1900, y: 1050 }, 450, 530, 15), (1455, 475));
        // Near the left edge
        assert_eq!(position(work, Edge::Bottom, POINT { x: 10, y: 1050 }, 450, 530, 15), (15, 475));
        // Taskbar on the left: centred vertically on the icon
        assert_eq!(position(rect(60, 0, 1920, 1080), Edge::Left, POINT { x: 30, y: 500 }, 450, 530, 15), (75, 235));
        // No anchor: the corner
        assert_eq!(position(work, Edge::Bottom, POINT::default(), 450, 530, 15), (1455, 475));
    }

    #[test]
    fn taskbar_edge_from_the_work_area() {
        let monitor = rect(0, 0, 1920, 1080);
        let anchor = POINT { x: 1800, y: 1050 };
        assert_eq!(taskbar_edge(monitor, rect(0, 0, 1920, 1020), anchor), Edge::Bottom);
        assert_eq!(taskbar_edge(monitor, rect(0, 60, 1920, 1080), anchor), Edge::Top);
        assert_eq!(taskbar_edge(monitor, rect(60, 0, 1920, 1080), anchor), Edge::Left);
        assert_eq!(taskbar_edge(monitor, rect(0, 0, 1860, 1080), anchor), Edge::Right);
        // Auto-hiding: the edge nearest the icon
        assert_eq!(taskbar_edge(monitor, monitor, anchor), Edge::Bottom);
        assert_eq!(taskbar_edge(monitor, monitor, POINT { x: 1900, y: 500 }), Edge::Right);
    }

    #[test]
    fn slides_behind_the_work_area_edge() {
        // 1920×1080 at 125 %: the preview's 1455,475 450×530
        let (work, open) = (rect(0, 0, 1920, 1020), rect(1455, 475, 1905, 1005));
        assert_eq!(travel(open, work, Edge::Bottom), 545);
        assert_eq!(visible_part(open, work, Edge::Bottom, 0), (open, (0, 0)));
        assert_eq!(visible_part(open, work, Edge::Bottom, 100), (rect(1455, 575, 1905, 1020), (0, 0)));
        let (window, _) = visible_part(open, work, Edge::Bottom, 545);
        assert_eq!(window.bottom - window.top, 0);
        // At the top the panel's lower part shows, shifted up in the window
        let (work, open) = (rect(0, 60, 1920, 1080), rect(1455, 75, 1905, 605));
        assert_eq!(visible_part(open, work, Edge::Top, 100), (rect(1455, 60, 1905, 505), (0, -85)));
        let (work, open) = (rect(60, 0, 1920, 1080), rect(75, 535, 525, 1065));
        assert_eq!(visible_part(open, work, Edge::Left, 100), (rect(60, 535, 425, 1065), (-85, 0)));
    }

    #[test]
    fn fluent_curves() {
        for easing in [OPEN_EASING, CLOSE_EASING, [0.1, 0.9, 0.2, 1.0]] {
            assert!(cubic_bezier(easing, 0.0).abs() < 1e-3);
            assert!((cubic_bezier(easing, 1.0) - 1.0).abs() < 1e-3);
        }
        // Decelerating: over half the way in the first fifth of the time; accelerating: hardly moved at half time
        assert!(cubic_bezier(OPEN_EASING, 0.2) > 0.6);
        assert!(cubic_bezier(CLOSE_EASING, 0.5) < 0.15);
        // cubic-bezier(0, 0, 0, 1) is y = 3(1-u)u² + u³ at x = u³
        let u: f32 = 0.5;
        assert!((cubic_bezier(OPEN_EASING, u * u * u) - (3.0 * (1.0 - u) * u * u + u * u * u)).abs() < 1e-3);
    }

    #[test]
    fn icon_paths_parse_completely() {
        let icons = [ICON_LAYERS, ICON_CHEVRON, ICON_KEYBOARD, ICON_HAND, ICON_SETTINGS, ICON_QUIT, ICON_BACK, ICON_SEARCH, ICON_GROUP_OPEN, ICON_GROUP_CLOSED];
        for icon in icons {
            let segments = parse_path(icon.path);
            assert!(matches!(segments.first(), Some(Segment::Move(..))), "{}", icon.path);
            // Every command letter yields at least one segment
            let commands = icon.path.bytes().filter(u8::is_ascii_alphabetic).count();
            assert!(segments.len() >= commands, "{}: {segments:?}", icon.path);
        }
    }

    #[test]
    fn relative_and_repeated_arguments() {
        assert_eq!(
            parse_path("M8 2l6 3-6 3z h1"),
            [Segment::Move(8.0, 2.0), Segment::Line(14.0, 5.0), Segment::Line(8.0, 8.0), Segment::Close, Segment::Move(8.0, 2.0), Segment::Line(9.0, 2.0)]
        );
        assert_eq!(
            parse_path("M6 3a1 1 0 0 1 2 0h-.5"),
            [Segment::Move(6.0, 3.0), Segment::Arc { x: 8.0, y: 3.0, rx: 1.0, ry: 1.0, rotation: 0.0, large: false, clockwise: true }, Segment::Line(7.5, 3.0)]
        );
    }

    #[test]
    fn search_ignores_case_and_matches_anywhere() {
        assert_eq!(find_ignoring_case("Colemak-DH + Neo-Ebenen", "cole"), Some((0, 4)));
        assert_eq!(find_ignoring_case("Colemak-DH + Neo-Ebenen", "NEO"), Some((13, 3)));
        assert_eq!(find_ignoring_case("Neo", "bone"), None);
        assert_eq!(find_ignoring_case("Neo", ""), None);
        // UTF-16 positions after characters outside the basic plane
        assert_eq!(find_ignoring_case("𝄞 Mine", "mine"), Some((3, 4)));
    }

    #[test]
    fn accent_text_has_contrast() {
        // Windows' default blue: a light shade with dark text in dark mode, a dark shade with white text in light mode
        let blue = AccentShades {
            light3: Rgba::rgb(0x99, 0xEB, 0xFF),
            light2: Rgba::rgb(0x4C, 0xC2, 0xFF),
            light1: Rgba::rgb(0x00, 0x91, 0xF8),
            accent: Rgba::rgb(0x00, 0x78, 0xD4),
            dark1: Rgba::rgb(0x00, 0x5F, 0xB8),
            dark2: Rgba::rgb(0x00, 0x42, 0x75),
            dark3: Rgba::rgb(0x00, 0x1A, 0x68),
        };
        let dark = palette(true, &blue);
        assert_eq!(dark.accent, blue.light2);
        assert_eq!(dark.on_accent, Rgba::oklch(0.0, 0.0, 0.0));
        let light = palette(false, &blue);
        assert_eq!(light.accent, blue.dark1);
        assert_eq!(light.on_accent, Rgba::oklch(1.0, 0.0, 0.0));
        for colors in [dark, light] {
            assert!(contrast(colors.accent, colors.on_accent) >= 4.5);
        }
        // Simulated and fallback accents too
        for shades in [AccentShades::petrol(), AccentShades::from_rgb(Rgba::rgb(0xE8, 0x11, 0x23)), AccentShades::from_rgb(Rgba::rgb(0xFF, 0xB9, 0x00))] {
            for dark in [true, false] {
                let colors = palette(dark, &shades);
                assert!(contrast(colors.accent, colors.on_accent) >= 4.5, "{shades:?} {dark}");
            }
        }
    }

    #[test]
    fn oklch_round_trip() {
        // Inside the sRGB gamut, so nothing is clipped
        let (l, c, h) = to_oklch(Rgba::oklch(0.62, 0.08, 205.0));
        assert!((l - 0.62).abs() < 0.002 && (c - 0.08).abs() < 0.002 && (h - 205.0).abs() < 0.5, "{l} {c} {h}");
    }

    #[test]
    fn open_groups_share_the_room() {
        // Small lists get what they need, the rest is split
        assert_eq!(share_heights(&[36.0, 180.0, 180.0], 252.0, 36.0), [36.0, 108.0, 108.0]);
        // Every list keeps at least one row, even without room
        assert_eq!(share_heights(&[180.0, 72.0], 0.0, 36.0), [36.0, 36.0]);
        assert_eq!(share_heights(&[108.0], 500.0, 36.0), [108.0]);
    }
}
