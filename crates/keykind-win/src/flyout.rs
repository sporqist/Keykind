//! The tray flyout (approved design B, "slim header with switch"), opened by a left click on the tray icon.
//!
//! A small Direct2D window with Acrylic behind it, like Windows' own quick settings: a slim header with the name, the
//! active layout, layer and Mod4 lock, and the on/off switch (its hotkey in the tooltip); tiles below it, the keyboard
//! layout as a split tile whose arrow opens the layout list (standalone mode only), the on-screen keyboard and
//! one-handed mode; a footer band with the settings and quitting. Unlike the OSK it takes the focus, so it works with
//! the keyboard (Tab, arrows, Enter, Space, Esc), and it closes when it loses the focus. Screen readers can read and
//! press every control. Actions are posted to the tray window, which handles them like its menu commands. Lives on the
//! UI thread.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use keykind_core::localization::{text, Language, Text};
use keykind_core::osk::Rgba;
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_ELLIPSE,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW,
    TTM_POP, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowPos, ShowWindow, CW_USEDEFAULT, HWND_TOPMOST, IDC_ARROW, SWP_SHOWWINDOW, SW_HIDE, WA_INACTIVE, WINDOW_STYLE,
    WM_ACTIVATE, WM_APP, WM_CLOSE, WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETTINGCHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_numerics::Vector2;

use crate::paint::{color, label, measure, rounded};
use crate::uia::{self, AccessibleKey, AccessibleState};

// ─── Interface ─────────────────────────────────────────────────────────────────

/// Posted to the tray window, `WPARAM` is a [`FlyoutAction::code`]
pub const WM_FLYOUT_ACTION: u32 = WM_APP + 17;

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
    /// Standalone layouts to choose from; empty when the layout is chosen in Windows
    pub layouts: Vec<String>,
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
            format!("hwnd {:?} exists {window} visible {visible} (flag {}) rect {},{} {}x{}", flyout.hwnd.0, flyout.visible, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
        }
    })
    .unwrap_or_else(|| "no flyout".to_string())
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

/// For the debug preview: shows the layout list page
#[cfg(debug_assertions)]
pub fn debug_open_layouts() {
    with_flyout(|flyout| flyout.open_page(Page::Layouts));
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

// ─── Controls ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// "On" and a toggle switch at the right of the header
    Switch,
    /// Main part of the keyboard layout tile: switches to the next layout
    SplitMain,
    /// Arrow part of the keyboard layout tile: opens the layout list
    SplitArrow,
    Tile,
    /// Text button in the footer band
    Button,
    Back,
    /// Entry of a list page, checked when it's the current choice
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
    /// Name for screen readers, and the visible label where there is one
    caption: String,
    /// Secondary visible text: "On"/"Off" next to the switch, "Install now" on the banner
    detail: String,
    /// Shown on mouse hover and read as the description, e.g. the hotkey
    tooltip: String,
    icon: Option<Icon>,
    on: bool,
    /// Spoken by screen readers
    status: String,
}

/// Not exported by the windows crate
const WM_MOUSELEAVE: u32 = 0x02A3;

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
const ICON_BACK: Icon = Icon { path: "M13 8H3M7.5 3.5L3 8l4.5 4.5", stroke: 1.2 };
const ICON_CHECK: Icon = Icon { path: "M3 8.5l3.2 3.2L13 4.8", stroke: 1.4 };

struct Palette {
    /// Painted when transparency effects are off
    panel: Rgba,
    /// The footer band when transparency effects are off
    footer: Rgba,
    /// The footer band over Acrylic: darkens the panel about as much
    footer_tint: Rgba,
    text: Rgba,
    dim: Rgba,
    fill: Rgba,
    fill_border: Rgba,
    /// Laid over a control under the mouse
    hover: Rgba,
    /// Petrol, the tiles that are on and the switch
    accent: Rgba,
    on_accent: Rgba,
    divider: Rgba,
}

/// The design's colours (Schnellmenü wie Windows 11, variant B)
fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            panel: Rgba::oklch(0.275, 0.0, 0.0),
            footer: Rgba::oklch(0.235, 0.0, 0.0),
            footer_tint: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.25),
            text: Rgba::oklch(0.97, 0.0, 0.0),
            dim: Rgba::oklch(0.80, 0.0, 0.0),
            fill: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.06),
            fill_border: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.07),
            hover: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.08),
            accent: Rgba::oklch(0.72, 0.11, 205.0),
            on_accent: Rgba::oklch(0.20, 0.03, 215.0),
            divider: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.08),
        }
    } else {
        Palette {
            panel: Rgba::oklch(0.962, 0.0, 0.0),
            footer: Rgba::oklch(0.93, 0.0, 0.0),
            footer_tint: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.045),
            text: Rgba::oklch(0.20, 0.0, 0.0),
            dim: Rgba::oklch(0.45, 0.0, 0.0),
            fill: Rgba::oklch(0.995, 0.0, 0.0),
            fill_border: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.07),
            hover: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.05),
            accent: Rgba::oklch(0.48, 0.10, 212.0),
            on_accent: Rgba::oklch(1.0, 0.0, 0.0),
            divider: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.07),
        }
    }
}

// ─── Window ────────────────────────────────────────────────────────────────────

struct Formats {
    scale: f32,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    body_right: IDWriteTextFormat,
    small: IDWriteTextFormat,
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
    focus: Option<usize>,
    hover: Option<usize>,
    tracking_mouse: bool,
    uia_root: Option<IRawElementProviderSimple>,
    /// The tooltip window and the tools it knows: control index, rectangle, text
    tooltip: Option<HWND>,
    tools: Vec<(usize, RECT, String)>,
    /// Scale of the monitor of the last placing
    dpi_scale: Option<f32>,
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
            focus: None,
            hover: None,
            tracking_mouse: false,
            uia_root: None,
            tooltip,
            tools: Vec::new(),
            dpi_scale: None,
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
        // SAFETY: plain FFI call, the value is a BOOL
        let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4) };
    }

    fn show(&mut self, anchor: POINT) {
        self.focus = None;
        self.hover = None;
        self.page = Page::Main;
        self.anchor = anchor;
        // Hidden from the screen until it's drawn, so it never shows up as an empty grey box
        self.cloak(true);
        self.place();
        if let Err(e) = self.paint() {
            debug_log!("Could not draw the flyout: {e}");
        }
        // SAFETY: our own window; it was just drawn. Activated before it appears: the acrylic background only shows on
        // the active window, an inactive one first appears in plain grey.
        unsafe {
            let _ = ValidateRect(Some(self.hwnd), None);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.cloak(false);
        self.visible = true;
    }

    fn cloak(&self, cloak: bool) {
        let value: BOOL = cloak.into();
        // SAFETY: plain FFI call, the value is a BOOL
        let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_CLOAK, (&raw const value).cast(), 4) };
    }

    /// Sizes the window to the page and puts it at the right edge of the work area, 12 pixels from the edge and the
    /// taskbar, like Windows' quick settings
    fn place(&mut self) {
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
        self.layout_controls(scale);
        let work = info.rcWork;
        let gap = (12.0 * scale) as i32;
        // Never taller or wider than the work area with its gaps, never above or left of it
        let width = ((WIDTH * scale) as i32).min(work.right - work.left - 2 * gap).max(1);
        let height = (self.height.ceil() as i32).min(work.bottom - work.top - 2 * gap).max(1);
        let x = (work.right - width - gap).max(work.left + gap);
        // Above the anchor if the taskbar is at the bottom, below it if it's at the top
        let y = if anchor.y > (work.top + work.bottom) / 2 { work.bottom - height - gap } else { work.top + gap };
        let y = y.max(work.top + gap);
        // SAFETY: our own window
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_SHOWWINDOW) };
    }

    fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.hidden_at = Instant::now();
            // SAFETY: our own windows
            unsafe {
                if let Some(tooltip) = self.tooltip {
                    SendMessageW(tooltip, TTM_POP, None, None);
                }
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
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

    /// Places every control of the current page; positions in client pixels
    fn layout_controls(&mut self, s: f32) {
        if self.data.layouts.is_empty() {
            self.page = Page::Main;
        }
        let (controls, height) = match self.page {
            Page::Main => self.main_controls(s),
            Page::Layouts => self.layout_list_controls(s),
        };
        self.controls = controls;
        self.height = height;
        self.sync_tooltips();
    }

    fn measured(&self, format: impl Fn(&Formats) -> &IDWriteTextFormat, caption: &str, fallback: f32) -> f32 {
        // SAFETY: valid factory and format
        self.formats.as_ref().and_then(|f| unsafe { measure(&self.dwrite, format(f), caption) }.ok()).unwrap_or(fallback)
    }

    fn main_controls(&self, s: f32) -> (Vec<Control>, f32) {
        let (pad, width) = (PADDING * s, WIDTH * s);
        let data = &self.data;
        let mut controls = Vec::new();
        let control = |kind, command, rect, caption: String| Control {
            kind,
            command,
            rect,
            frame: rect,
            caption,
            detail: String::new(),
            tooltip: String::new(),
            icon: None,
            on: false,
            status: String::new(),
        };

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
            ..control(Kind::Switch, Command::Action(FlyoutAction::ToggleEnabled), rect, "Keykind".to_string())
        });
        let mut y = top + (HEADER_HEIGHT + GAP) * s;

        if let Some(version) = &data.update {
            let caption = text(data.language, Text::FlyoutUpdate, &[version]);
            let rect = D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 40.0 * s };
            controls.push(Control {
                status: caption.clone(),
                detail: self.t(Text::UpdateInstallNow),
                icon: Some(ICON_CHEVRON),
                ..control(Kind::Banner, Command::Action(FlyoutAction::InstallUpdate), rect, caption)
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
            let chosen = data.selected_layout.and_then(|i| data.layouts.get(i)).cloned().unwrap_or_default();
            // The main part goes on to the next layout, like the main part of Windows' Wi-Fi tile switches it
            let next = data.selected_layout.map_or(0, |i| (i + 1) % data.layouts.len());
            let (command, tooltip) = if data.layouts.len() > 1 {
                (Command::Action(FlyoutAction::Layout(next)), self.t(Text::FlyoutNextLayout))
            } else {
                (Command::OpenLayouts, String::new())
            };
            let main = D2D_RECT_F { right: frame.right - (SPLIT_ARROW + 1.0) * s, ..frame };
            controls.push(Control { frame, tooltip, status: chosen, icon: Some(ICON_LAYERS), ..control(Kind::SplitMain, command, main, self.t(Text::FlyoutLayout)) });
            let arrow = D2D_RECT_F { left: frame.right - SPLIT_ARROW * s, ..frame };
            controls.push(Control { frame, icon: Some(ICON_CHEVRON), ..control(Kind::SplitArrow, Command::OpenLayouts, arrow, self.t(Text::FlyoutChooseLayout)) });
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
                ..control(Kind::Tile, Command::Action(action), rect, self.t(caption))
            });
        }
        y += (TILE_HEIGHT + TILE_LABEL.0 + TILE_LABEL.1 + PADDING) * s;

        // Footer band: text buttons with an icon, settings at the left, quitting at the right
        let footer = |action, caption: String, icon, right_aligned: bool| {
            let button_width = self.measured(|f| &f.small, &caption, 70.0 * s) + 40.0 * s;
            let (left, right) = if right_aligned { (width - 12.0 * s - button_width, width - 12.0 * s) } else { (16.0 * s, 16.0 * s + button_width) };
            let rect = D2D_RECT_F { left, top: y + 6.0 * s, right, bottom: y + 42.0 * s };
            Control { icon: Some(icon), ..control(Kind::Button, Command::Action(action), rect, caption) }
        };
        controls.push(footer(FlyoutAction::OpenSettings, self.t(Text::FlyoutSettings), ICON_SETTINGS, false));
        controls.push(footer(FlyoutAction::Quit, self.t(Text::FlyoutQuit), ICON_QUIT, true));
        (controls, y + FOOTER * s)
    }

    /// Back button, then one entry per layout
    fn layout_list_controls(&self, s: f32) -> (Vec<Control>, f32) {
        let (edge, width) = (16.0 * s, WIDTH * s);
        let back = D2D_RECT_F { left: edge, top: edge, right: edge + 36.0 * s, bottom: edge + 36.0 * s };
        let mut controls = vec![Control {
            kind: Kind::Back,
            command: Command::Back,
            rect: back,
            frame: back,
            caption: self.t(Text::FlyoutBack),
            detail: String::new(),
            tooltip: String::new(),
            icon: Some(ICON_BACK),
            on: false,
            status: String::new(),
        }];
        let mut y = back.bottom + 8.0 * s;
        for (i, name) in self.data.layouts.iter().enumerate() {
            let on = self.data.selected_layout == Some(i);
            let rect = D2D_RECT_F { left: edge, top: y, right: width - edge, bottom: y + 40.0 * s };
            controls.push(Control {
                kind: Kind::Item,
                command: Command::Action(FlyoutAction::Layout(i)),
                rect,
                frame: rect,
                caption: name.clone(),
                detail: String::new(),
                tooltip: String::new(),
                icon: Some(ICON_CHECK),
                on,
                status: if on { self.t(Text::FlyoutSelected) } else { String::new() },
            });
            y += 42.0 * s;
        }
        (controls, y - 2.0 * s + edge)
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
        let colors = palette(self.data.dark);
        let formats = self.formats.as_ref().expect("created above");
        let painter = Painter { rt: &target, d2d: &self.d2d, stroke: &self.stroke, formats, colors: &colors, s };
        let (pad, width) = (PADDING * s, WIDTH * s);

        // SAFETY: drawing between BeginDraw and EndDraw on a valid target
        let result = unsafe {
            target.BeginDraw();
            let acrylic = crate::theme::transparency_enabled();
            target.Clear(Some(&color(if acrylic { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } } else { colors.panel })));
            let rt: &ID2D1RenderTarget = &target;

            match self.page {
                Page::Main => {
                    // Footer band with a divider above it
                    let footer_top = self.height - FOOTER * s;
                    let band = D2D_RECT_F { left: 0.0, top: footer_top, right: width, bottom: self.height };
                    rt.FillRectangle(&band, &rt.CreateSolidColorBrush(&color(if acrylic { colors.footer_tint } else { colors.footer }), None)?);
                    let line = D2D_RECT_F { bottom: footer_top + 1.0, ..band };
                    rt.FillRectangle(&line, &rt.CreateSolidColorBrush(&color(colors.divider), None)?);
                    // Name and status line, centred on the switch
                    let right = self.controls.first().map_or(width - pad, |c| c.rect.left - 12.0 * s);
                    let top = (PADDING_TOP + 1.0) * s;
                    label(rt, &formats.title, "Keykind", D2D_RECT_F { left: pad, top, right, bottom: top + 20.0 * s }, colors.text)?;
                    let line = D2D_RECT_F { left: pad, top: top + 22.0 * s, right, bottom: top + 38.0 * s };
                    label(rt, &formats.small, &self.status_line(), line, colors.dim)?;
                }
                Page::Layouts => {
                    let title = D2D_RECT_F { left: 60.0 * s, top: 16.0 * s, right: width - pad, bottom: 52.0 * s };
                    label(rt, &formats.title, &self.t(Text::FlyoutLayout), title, colors.text)?;
                }
            }

            for (i, control) in self.controls.iter().enumerate() {
                painter.control(control, self.hover == Some(i))?;
                if self.focus == Some(i) {
                    let r = control.rect;
                    let ring = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: r.left - 2.0 * s, top: r.top - 2.0 * s, right: r.right + 2.0 * s, bottom: r.bottom + 2.0 * s },
                        radiusX: (RADIUS + 2.0) * s,
                        radiusY: (RADIUS + 2.0) * s,
                    };
                    rt.DrawRoundedRectangle(&ring, &rt.CreateSolidColorBrush(&color(colors.text), None)?, 2.0 * s, None);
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
        self.controls.iter().position(|c| x >= c.rect.left && x < c.rect.right && y >= c.rect.top && y < c.rect.bottom)
    }

    fn activate(&mut self, index: usize) {
        let Some(control) = self.controls.get(index).cloned() else { return };
        match control.command {
            Command::OpenLayouts => self.open_page(Page::Layouts),
            Command::Back => self.open_page(Page::Main),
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

    /// Switches the page. Keyboard focus moves to the chosen layout, or back to the arrow that opened the list.
    fn open_page(&mut self, page: Page) {
        let keyboard = self.focus.is_some();
        self.page = page;
        self.hover = None;
        self.place();
        self.focus = keyboard.then(|| match page {
            Page::Layouts => self.controls.iter().position(|c| c.kind == Kind::Item && c.on).unwrap_or(0),
            Page::Main => self.controls.iter().position(|c| c.kind == Kind::SplitArrow).unwrap_or(0),
        });
        self.redraw();
    }

    fn post(&self, action: FlyoutAction) {
        // SAFETY: plain FFI call to the tray window
        let _ = unsafe { PostMessageW(Some(self.owner), WM_FLYOUT_ACTION, WPARAM(action.code()), LPARAM(0)) };
    }

    fn move_focus(&mut self, forward: bool) {
        let count = self.controls.len();
        if count == 0 {
            return;
        }
        self.focus = Some(match (self.focus, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(i), true) => (i + 1) % count,
            (Some(i), false) => (i + count - 1) % count,
        });
        self.redraw();
    }

    /// Esc and Backspace go back from the layout list; Esc closes the main page
    fn escape(&mut self, close: bool) {
        match self.page {
            Page::Layouts => self.open_page(Page::Main),
            Page::Main if close => self.hide(),
            Page::Main => {}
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
                invokable: true,
            })
            .collect();
        let name = match self.page {
            Page::Main => "Keykind".to_string(),
            Page::Layouts => self.t(Text::FlyoutLayout),
        };
        AccessibleState { name, keys, invoke: Some(invoke_from_screen_reader) }
    }
}

fn invoke_from_screen_reader(index: usize) {
    with_flyout(|flyout| flyout.activate(index));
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
    stroke: &'a ID2D1StrokeStyle,
    formats: &'a Formats,
    colors: &'a Palette,
    s: f32,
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
    unsafe fn part_hover(&self, control: &Control) -> windows::core::Result<()> {
        // SAFETY: valid render target inside BeginDraw; the clip is popped again
        unsafe {
            self.rt.PushAxisAlignedClip(&control.rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let result = rounded(self.rt, control.frame, RADIUS * self.s, self.colors.hover, None);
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

    unsafe fn control(&self, control: &Control, hovered: bool) -> windows::core::Result<()> {
        let (r, s, colors, formats) = (control.rect, self.s, self.colors, self.formats);
        let icon = control.icon.unwrap_or(ICON_CHEVRON);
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
                        rounded(self.rt, track, 10.0 * s, if hovered { colors.accent.with_alpha(0.9) } else { colors.accent }, None)?;
                        track.right - 10.0 * s
                    } else {
                        rounded(self.rt, track, 10.0 * s, if hovered { colors.hover } else { Rgba { a: 0.0, ..colors.panel } }, Some(colors.dim))?;
                        track.left + 10.0 * s
                    };
                    let knob = D2D1_ELLIPSE { point: Vector2 { X: knob_x, Y: middle }, radiusX: 6.0 * s, radiusY: 6.0 * s };
                    self.rt.FillEllipse(&knob, &self.rt.CreateSolidColorBrush(&color(if control.on { colors.on_accent } else { colors.dim }), None)?);
                }
                Kind::Banner => {
                    // Calm accent tint: information, not a warning
                    rounded(self.rt, r, RADIUS * s, colors.accent.with_alpha(if hovered { 0.30 } else { 0.20 }), Some(colors.accent.with_alpha(0.5)))?;
                    let caption = D2D_RECT_F { left: r.left + 12.0 * s, right: r.right - 34.0 * s, ..r };
                    label(self.rt, &formats.small, &control.caption, caption, colors.text)?;
                    label(self.rt, &formats.body_right, &control.detail, caption, colors.text)?;
                    let chevron = D2D_RECT_F { left: r.right - 32.0 * s, right: r.right - 8.0 * s, ..r };
                    self.icon(icon, chevron, 14.0 * s, colors.text)?;
                }
                Kind::SplitMain => {
                    // The whole tile, then this part
                    rounded(self.rt, control.frame, RADIUS * s, colors.fill, Some(colors.fill_border))?;
                    if hovered {
                        self.part_hover(control)?;
                    }
                    self.icon(icon, r, 16.0 * s, colors.text)?;
                    self.tile_label(control)?;
                }
                Kind::SplitArrow => {
                    if hovered {
                        self.part_hover(control)?;
                    }
                    let line = D2D_RECT_F { left: r.left - 1.0 * s, top: r.top + 12.0 * s, right: r.left, bottom: r.bottom - 12.0 * s };
                    self.rt.FillRectangle(&line, &self.rt.CreateSolidColorBrush(&color(colors.divider), None)?);
                    self.icon(icon, r, 14.0 * s, colors.text)?;
                }
                Kind::Tile => {
                    let (fill, border, fg) = if control.on {
                        let fill = if hovered { colors.accent.with_alpha(0.9) } else { colors.accent };
                        (fill, fill, colors.on_accent)
                    } else {
                        (colors.fill, colors.fill_border, colors.text)
                    };
                    rounded(self.rt, r, RADIUS * s, fill, Some(border))?;
                    if hovered && !control.on {
                        rounded(self.rt, r, RADIUS * s, colors.hover, None)?;
                    }
                    self.icon(icon, r, 16.0 * s, fg)?;
                    self.tile_label(control)?;
                }
                Kind::Button => {
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, colors.hover, None)?;
                    }
                    let symbol = D2D_RECT_F { left: r.left + 8.0 * s, right: r.left + 24.0 * s, ..r };
                    self.icon(icon, symbol, 16.0 * s, colors.text)?;
                    let caption = D2D_RECT_F { left: r.left + 32.0 * s, right: r.right - 4.0 * s, ..r };
                    label(self.rt, &formats.small, &control.caption, caption, colors.text)?;
                }
                Kind::Back => {
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, colors.hover, None)?;
                    }
                    self.icon(icon, r, 16.0 * s, colors.text)?;
                }
                Kind::Item => {
                    if hovered {
                        rounded(self.rt, r, RADIUS * s, colors.hover, None)?;
                    } else if control.on {
                        rounded(self.rt, r, RADIUS * s, colors.fill, None)?;
                    }
                    if control.on {
                        let check = D2D_RECT_F { left: r.left + 8.0 * s, right: r.left + 32.0 * s, ..r };
                        self.icon(icon, check, 16.0 * s, colors.accent)?;
                    }
                    let caption = D2D_RECT_F { left: r.left + 40.0 * s, right: r.right - 8.0 * s, ..r };
                    label(self.rt, &formats.body, &control.caption, caption, colors.text)?;
                }
            }
        }
        Ok(())
    }
}

// ─── Window procedure ──────────────────────────────────────────────────────────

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
        // Closes when another window gets the focus, like Windows' own flyouts
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && !PINNED.with(|cell| cell.get()) => {
            with_flyout(Flyout::hide);
        }
        WM_MOUSEMOVE => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_flyout(|flyout| {
                if !flyout.tracking_mouse {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    // SAFETY: valid structure for our own window
                    flyout.tracking_mouse = unsafe { TrackMouseEvent(&mut track) }.is_ok();
                }
                let hover = flyout.hit(x, y);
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
        WM_LBUTTONUP => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_flyout(|flyout| {
                if let Some(index) = flyout.hit(x, y) {
                    flyout.focus = None;
                    flyout.activate(index);
                }
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            with_flyout(|flyout| match key {
                k if k == VK_TAB.0 => {
                    // SAFETY: plain FFI call
                    let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                    flyout.move_focus(!back);
                }
                k if k == VK_RIGHT.0 || k == VK_DOWN.0 => flyout.move_focus(true),
                k if k == VK_LEFT.0 || k == VK_UP.0 => flyout.move_focus(false),
                k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                    if let Some(index) = flyout.focus {
                        flyout.activate(index);
                    }
                }
                k if k == VK_ESCAPE.0 => flyout.escape(true),
                k if k == VK_BACK.0 => flyout.escape(false),
                _ => {}
            });
            return LRESULT(0);
        }
        WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
            let root = with_flyout(|flyout| flyout.uia_root.get_or_insert_with(|| uia::Root::create(hwnd, accessible_state)).clone());
            if let Some(root) = root {
                // SAFETY: answers WM_GETOBJECT with our provider
                return unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) };
            }
        }
        WM_SETTINGCHANGE => {
            // Transparency effects may have changed
            with_flyout(|flyout| flyout.redraw());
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
    fn icon_paths_parse_completely() {
        for icon in [ICON_LAYERS, ICON_CHEVRON, ICON_KEYBOARD, ICON_HAND, ICON_SETTINGS, ICON_QUIT, ICON_BACK, ICON_CHECK] {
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
}
