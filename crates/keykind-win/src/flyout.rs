//! The tray flyout (approved design C), opened by a left click on the tray icon.
//!
//! A small Direct2D window with Acrylic behind it, like Windows' own flyouts: an on/off switch with its hotkey (the
//! header turns yellow while paused), the layout choice in standalone mode as a row that opens a list page, tiles for
//! the on-screen keyboard and one-handed mode, the current layer, and buttons for the settings and quitting. Unlike the OSK it takes the focus, so it works with the keyboard (Tab, arrows, Enter,
//! Space, Esc), and it closes when it loses the focus. Screen readers can read and press every control. Actions are
//! posted to the tray window, which handles them like its menu commands. Lives on the UI thread.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use keykind_core::localization::{text, Language, Text};
use keykind_core::osk::Rgba;
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U};
use windows_numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_ELLIPSE, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    LoadCursorW, IDC_ARROW,
    CreateWindowExW, DefWindowProcW, GetClientRect, PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowPos,
    ShowWindow, HWND_TOPMOST, SWP_SHOWWINDOW, SW_HIDE, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE,
    WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETTINGCHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::paint::{color, draw_icon, ink_offset, label, measure, rounded};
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
    /// Shortcuts shown on the tiles, e.g. "M3+F1"
    pub osk_hotkey: String,
    pub one_handed_hotkey: String,
    /// Layout and mode, or why Keykind is bypassed
    pub subtitle: String,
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
    Switch,
    /// Quick settings style row that opens a page, e.g. "Keyboard layout · Neo ›"
    Row,
    Tile,
    Button,
    Back,
    /// Entry of a list page, checked when it's the current choice
    Item,
    /// Informative line across the top, e.g. a waiting update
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
    rect: D2D_RECT_F,
    caption: String,
    /// Secondary text: the hotkey below the switch, the chosen layout in a row
    detail: String,
    icon: &'static str,
    on: bool,
    /// Spoken by screen readers
    status: String,
}

/// Not exported by the windows crate
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Width and spacing in pixels at 96 DPI
const WIDTH: f32 = 340.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 14.0;
/// Icon, caption and shortcut
const TILE_HEIGHT: f32 = 74.0;
/// Height of the header (title, subtitle, switch), coloured while paused
const HEADER: f32 = PADDING + 40.0 + 12.0;

/// Segoe Fluent Icons / Segoe MDL2 Assets glyphs
const ICON_KEYBOARD: &str = "\u{E765}";
const ICON_HAND: &str = "\u{E7C9}";
const ICON_CHEVRON_RIGHT: &str = "\u{E76C}";
const ICON_BACK: &str = "\u{E72B}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_CLOSE: &str = "\u{E711}";
const ICON_CHECK: &str = "\u{E73E}";

struct Palette {
    /// Painted when transparency effects are off; the opaque taskbar colour
    background: Rgba,
    text: Rgba,
    dim: Rgba,
    fill: Rgba,
    hover: Rgba,
    border: Rgba,
    accent: Rgba,
    accent_text: Rgba,
    /// Header background while paused
    caution: Rgba,
    /// Quitting
    critical: Rgba,
}

/// All text colours reach 4.5:1 on the background, the paused header and the fills
fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: Rgba::oklch(0.2264, 0.0, 0.0),
            text: Rgba::oklch(0.9702, 0.0, 0.0),
            dim: Rgba::oklch(0.8328, 0.0, 0.0),
            fill: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.06),
            hover: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.11),
            border: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.14),
            accent: Rgba::oklch(0.754, 0.1152, 208.77),
            accent_text: Rgba::oklch(0.2241, 0.0265, 208.21),
            caution: Rgba::oklch(0.4157, 0.0851, 92.83),
            critical: Rgba::oklch(0.7911, 0.1225, 13.3),
        }
    } else {
        Palette {
            background: Rgba::oklch(0.9491, 0.0, 0.0),
            text: Rgba::oklch(0.2178, 0.0, 0.0),
            dim: Rgba::oklch(0.4748, 0.0, 0.0),
            fill: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.04),
            hover: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.08),
            border: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.14),
            accent: Rgba::oklch(0.5326, 0.0921, 212.73),
            accent_text: Rgba::oklch(1.0, 0.0, 0.0),
            caution: Rgba::oklch(0.924, 0.1147, 93.95),
            critical: Rgba::oklch(0.5361, 0.1912, 30.07),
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
    small_right: IDWriteTextFormat,
    centered: IDWriteTextFormat,
    small_centered: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    glyph: IDWriteTextFormat,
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
    target: Option<ID2D1HwndRenderTarget>,
    formats: Option<Formats>,
    controls: Vec<Control>,
    focus: Option<usize>,
    hover: Option<usize>,
    tracking_mouse: bool,
    uia_root: Option<IRawElementProviderSimple>,
}

impl Flyout {
    fn create(owner: HWND, data: FlyoutData) -> windows::core::Result<Flyout> {
        // SAFETY: the class is registered with a valid window procedure before the window is created
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("KeykindFlyout"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&class);
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("KeykindFlyout"), w!("Keykind"), WS_POPUP, 0, 0, 10, 10, Some(owner), None, Some(instance.into()), None)?
        };
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
            let margins = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            // Acrylic, the material of Windows' own flyouts. Without transparency effects it's a plain grey, which
            // `paint` covers with the taskbar's colour.
            let backdrop = DWMSBT_TRANSIENTWINDOW;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4);
        };
        let (d2d, dwrite) = crate::paint::factories()?;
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
            target: None,
            formats: None,
            controls: Vec::new(),
            focus: None,
            hover: None,
            tracking_mouse: false,
            uia_root: None,
        };
        flyout.apply_appearance();
        Ok(flyout)
    }

    fn scale(&self) -> f32 {
        // SAFETY: plain FFI call
        (unsafe { GetDpiForWindow(self.hwnd) }).max(96) as f32 / 96.0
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

    /// Sizes the window to the page and puts it next to the tray icon
    fn place(&mut self) {
        let scale = self.scale();
        self.layout_controls(scale);
        let (width, height) = ((WIDTH * scale) as i32, self.content_height(scale) as i32);
        let anchor = self.anchor;
        // SAFETY: plain FFI calls with valid pointers
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST), &mut info);
            let work = info.rcWork;
            let gap = (12.0 * scale) as i32;
            let x = (anchor.x - width / 2).clamp(work.left + gap, work.right - width - gap);
            // Above the anchor if the taskbar is at the bottom, below it if it's at the top
            let y = if anchor.y > (work.top + work.bottom) / 2 { work.bottom - height - gap } else { work.top + gap };
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_SHOWWINDOW);
        }
    }

    fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.hidden_at = Instant::now();
            // SAFETY: our own window
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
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

    /// Places every control of the current page; positions in client pixels
    fn layout_controls(&mut self, s: f32) {
        if self.data.layouts.is_empty() {
            self.page = Page::Main;
        }
        self.controls = match self.page {
            Page::Main => self.main_controls(s),
            Page::Layouts => self.layout_list_controls(s),
        };
    }

    fn main_controls(&self, s: f32) -> Vec<Control> {
        let (pad, gap, width) = (PADDING * s, GAP * s, WIDTH * s);
        let data = &self.data;
        let mut controls = Vec::new();

        // Header: on/off switch at the right of the title, its hotkey below
        controls.push(Control {
            kind: Kind::Switch,
            command: Command::Action(FlyoutAction::ToggleEnabled),
            rect: D2D_RECT_F { left: width - pad - 120.0 * s, top: pad, right: width - pad, bottom: pad + 40.0 * s },
            caption: self.t(Text::FlyoutActive),
            detail: data.activation_hotkey.clone(),
            icon: "",
            on: data.enabled,
            status: self.on_off(data.enabled),
        });
        let mut y = HEADER * s + gap;

        if let Some(version) = &data.update {
            let caption = text(data.language, Text::FlyoutUpdate, &[version]);
            controls.push(Control {
                kind: Kind::Banner,
                command: Command::Action(FlyoutAction::InstallUpdate),
                rect: D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 40.0 * s },
                status: caption.clone(),
                caption,
                detail: self.t(Text::UpdateInstallNow),
                icon: ICON_CHEVRON_RIGHT,
                on: false,
            });
            y += 40.0 * s + 8.0 * s;
        }

        if !data.layouts.is_empty() {
            let chosen = data.selected_layout.and_then(|i| data.layouts.get(i)).cloned().unwrap_or_default();
            controls.push(Control {
                kind: Kind::Row,
                command: Command::OpenLayouts,
                rect: D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 40.0 * s },
                caption: self.t(Text::FlyoutLayout),
                status: chosen.clone(),
                detail: chosen,
                icon: ICON_CHEVRON_RIGHT,
                on: false,
            });
            y += 40.0 * s + 8.0 * s;
        }

        let tile_width = (width - 2.0 * pad - 8.0 * s) / 2.0;
        let tiles = [
            (FlyoutAction::ToggleOsk, Text::FlyoutOsk, ICON_KEYBOARD, data.osk_visible, &data.osk_hotkey),
            (FlyoutAction::ToggleOneHanded, Text::FlyoutOneHanded, ICON_HAND, data.one_handed, &data.one_handed_hotkey),
        ];
        for (i, (action, caption, icon, on, hotkey)) in tiles.into_iter().enumerate() {
            let left = pad + i as f32 * (tile_width + 8.0 * s);
            controls.push(Control {
                kind: Kind::Tile,
                command: Command::Action(action),
                rect: D2D_RECT_F { left, top: y, right: left + tile_width, bottom: y + TILE_HEIGHT * s },
                caption: self.t(caption),
                detail: hotkey.clone(),
                icon,
                on,
                status: self.on_off(on),
            });
        }
        // Chips and separator below the tiles, then the footer buttons with their icons
        y += TILE_HEIGHT * s + gap + 22.0 * s + gap + 12.0 * s;
        let formats = self.formats.as_ref();
        // SAFETY: valid factory and format
        let measured = |caption: &str| formats.and_then(|f| unsafe { measure(&self.dwrite, &f.body, caption) }.ok()).unwrap_or(100.0 * s);
        let footer = |action, caption: String, icon, right_aligned: bool| {
            let button_width = measured(&caption) + 48.0 * s;
            let (left, right) = if right_aligned { (width - pad - button_width, width - pad) } else { (pad, pad + button_width) };
            Control {
                kind: Kind::Button,
                command: Command::Action(action),
                rect: D2D_RECT_F { left, top: y, right, bottom: y + 32.0 * s },
                caption,
                detail: String::new(),
                icon,
                on: false,
                status: String::new(),
            }
        };
        controls.push(footer(FlyoutAction::OpenSettings, self.t(Text::FlyoutSettings), ICON_SETTINGS, false));
        controls.push(footer(FlyoutAction::Quit, self.t(Text::FlyoutQuit), ICON_CLOSE, true));
        controls
    }

    /// Back button, then one entry per layout
    fn layout_list_controls(&self, s: f32) -> Vec<Control> {
        let (pad, width) = (PADDING * s, WIDTH * s);
        let mut controls = vec![Control {
            kind: Kind::Back,
            command: Command::Back,
            rect: D2D_RECT_F { left: pad, top: pad, right: pad + 36.0 * s, bottom: pad + 36.0 * s },
            caption: self.t(Text::FlyoutBack),
            detail: String::new(),
            icon: ICON_BACK,
            on: false,
            status: String::new(),
        }];
        let mut y = pad + 36.0 * s + 10.0 * s;
        for (i, name) in self.data.layouts.iter().enumerate() {
            let on = self.data.selected_layout == Some(i);
            controls.push(Control {
                kind: Kind::Item,
                command: Command::Action(FlyoutAction::Layout(i)),
                rect: D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 36.0 * s },
                caption: name.clone(),
                detail: String::new(),
                icon: ICON_CHECK,
                on,
                status: if on { self.t(Text::FlyoutSelected) } else { String::new() },
            });
            y += 36.0 * s + 2.0 * s;
        }
        controls
    }

    fn content_height(&self, s: f32) -> f32 {
        let bottom = self.controls.iter().map(|control| control.rect.bottom).fold(0.0, f32::max);
        if bottom > 0.0 { bottom + PADDING * s } else { 200.0 * s }
    }

    fn formats(&mut self, s: f32) -> windows::core::Result<()> {
        if self.formats.as_ref().is_some_and(|f| (f.scale - s).abs() < 0.01) {
            return Ok(());
        }
        let make = |family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT| -> windows::core::Result<IDWriteTextFormat> {
            // SAFETY: valid factory and strings
            unsafe {
                let format = self.dwrite.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, w!(""))?;
                format.SetTextAlignment(align)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(format)
            }
        };
        let text = w!("Segoe UI Variable Text");
        let icons = if font_installed(&self.dwrite, "Segoe Fluent Icons") { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") };
        self.formats = Some(Formats {
            scale: s,
            title: make(text, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            body: make(text, 13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            body_right: make(text, 13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            small: make(text, 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            small_right: make(text, 11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            centered: make(text, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            small_centered: make(text, 11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            icon: make(icons, 20.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            glyph: make(icons, 14.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        });
        Ok(())
    }

    // ─── Drawing ───────────────────────────────────────────────────────────────

    fn paint(&mut self) -> windows::core::Result<()> {
        let s = self.scale();
        self.formats(s)?;
        // Footer widths depend on the text formats, so place the controls again now that they exist
        self.layout_controls(s);
        let mut client = RECT::default();
        // SAFETY: our own window
        unsafe { GetClientRect(self.hwnd, &mut client)? };
        let size = D2D_SIZE_U { width: (client.right - client.left).max(1) as u32, height: (client.bottom - client.top).max(1) as u32 };
        let target = match &self.target {
            Some(target) => {
                // SAFETY: valid render target
                unsafe { target.Resize(&size)? };
                target.clone()
            }
            None => {
                let properties = D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: size, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
                // SAFETY: valid factory and properties
                let target = unsafe { self.d2d.CreateHwndRenderTarget(&properties, &hwnd_properties)? };
                self.target = Some(target.clone());
                target
            }
        };
        let colors = palette(self.data.dark);
        let formats = self.formats.as_ref().expect("created above");
        let (pad, width) = (PADDING * s, WIDTH * s);

        // SAFETY: drawing between BeginDraw and EndDraw on a valid target
        let result = unsafe {
            target.BeginDraw();
            let background = if crate::theme::transparency_enabled() { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } } else { colors.background };
            target.Clear(Some(&color(background)));
            let rt: &ID2D1RenderTarget = &target;

            match self.page {
                Page::Main => {
                    if !self.data.enabled {
                        let header = D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: HEADER * s };
                        rt.FillRectangle(&header, &rt.CreateSolidColorBrush(&color(colors.caution), None)?);
                    }
                    label(rt, &formats.title, "Keykind", D2D_RECT_F { left: pad, top: pad, right: width - pad, bottom: pad + 20.0 * s }, colors.text)?;
                    let subtitle = D2D_RECT_F { left: pad, top: pad + 20.0 * s, right: width - pad - 120.0 * s, bottom: pad + 38.0 * s };
                    label(rt, &formats.small, &self.data.subtitle, subtitle, colors.dim)?;
                }
                Page::Layouts => {
                    let title = D2D_RECT_F { left: pad + 46.0 * s, top: pad, right: width - pad, bottom: pad + 36.0 * s };
                    label(rt, &formats.title, &self.t(Text::FlyoutLayout), title, colors.text)?;
                }
            }

            for (i, control) in self.controls.iter().enumerate() {
                let hovered = self.hover == Some(i);
                draw_control(rt, &self.dwrite, formats, &colors, control, hovered, s)?;
                if self.focus == Some(i) {
                    let r = control.rect;
                    let ring = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: r.left - 2.0 * s, top: r.top - 2.0 * s, right: r.right + 2.0 * s, bottom: r.bottom + 2.0 * s },
                        radiusX: 8.0 * s,
                        radiusY: 8.0 * s,
                    };
                    rt.DrawRoundedRectangle(&ring, &rt.CreateSolidColorBrush(&color(colors.text), None)?, 2.0 * s, None);
                }
            }

            // Layer and Mod4 lock as chips, below the tiles
            if let Some(tile) = self.controls.iter().find(|c| c.kind == Kind::Tile) {
                let top = tile.rect.bottom + GAP * s;
                let mut x = pad;
                let chips = [
                    (text(self.data.language, Text::OskLayer, &[&self.data.layer.max(1)]), colors.accent, colors.accent_text),
                    if self.data.mod4_lock {
                        (self.t(Text::OskMod4Lock), Rgba::oklch(0.4966, 0.1286, 49.39), Rgba::oklch(1.0, 0.0, 0.0))
                    } else {
                        (self.t(Text::FlyoutMod4LockOff), colors.fill, colors.dim)
                    },
                ];
                for (caption, fill, fg) in chips {
                    let chip_width = measure(&self.dwrite, &formats.centered, &caption)? + 18.0 * s;
                    let chip = D2D_RECT_F { left: x, top, right: x + chip_width, bottom: top + 22.0 * s };
                    rounded(rt, chip, 11.0 * s, fill, None)?;
                    label(rt, &formats.centered, &caption, chip, fg)?;
                    x += chip_width + 8.0 * s;
                }
                let line_y = top + 22.0 * s + GAP * s;
                rt.DrawLine(
                    Vector2 { X: pad, Y: line_y },
                    Vector2 { X: width - pad, Y: line_y },
                    &rt.CreateSolidColorBrush(&color(colors.border), None)?,
                    1.0,
                    None,
                );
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
                    FlyoutAction::Layout(_) => self.open_page(Page::Main),
                    _ => {}
                }
            }
        }
    }

    /// Switches the page. Keyboard focus moves to the chosen layout, or back to the row that opened the list.
    fn open_page(&mut self, page: Page) {
        let keyboard = self.focus.is_some();
        self.page = page;
        self.hover = None;
        self.place();
        self.focus = keyboard.then(|| match page {
            Page::Layouts => self.controls.iter().position(|c| c.kind == Kind::Item && c.on).unwrap_or(0),
            Page::Main => self.controls.iter().position(|c| c.kind == Kind::Row).unwrap_or(0),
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
                description: String::new(),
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

fn font_installed(dwrite: &IDWriteFactory, family: &str) -> bool {
    let mut collection = None;
    // SAFETY: valid factory; out pointers are valid
    unsafe {
        if dwrite.GetSystemFontCollection(&mut collection, false).is_err() {
            return false;
        }
        let Some(collection) = collection else { return false };
        let (mut index, mut exists) = (0u32, BOOL(0));
        collection.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists).is_ok() && exists.as_bool()
    }
}

unsafe fn draw_control(rt: &ID2D1RenderTarget, dwrite: &IDWriteFactory, formats: &Formats, colors: &Palette, control: &Control, hovered: bool, s: f32) -> windows::core::Result<()> {
    let r = control.rect;
    let plain = |hovered: bool| if hovered { colors.hover } else { colors.fill };
    // Icons next to text line up with the middle of its capitals
    // SAFETY: valid factory and format
    let caps = unsafe { ink_offset(dwrite, &formats.body, "H", r.bottom - r.top)? };
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        match control.kind {
            Kind::Switch => {
                // "Active" and a toggle switch, right-aligned; the hotkey below in small text
                let track = D2D_RECT_F { left: r.right - 40.0 * s, top: r.top + 2.0 * s, right: r.right, bottom: r.top + 22.0 * s };
                let caption = D2D_RECT_F { left: r.left, top: track.top - 4.0 * s, right: track.left - 8.0 * s, bottom: track.bottom + 4.0 * s };
                label(rt, &formats.body_right, &control.caption, caption, colors.text)?;
                if !control.detail.is_empty() {
                    let detail = D2D_RECT_F { left: r.left, top: r.top + 24.0 * s, right: r.right, bottom: r.bottom };
                    label(rt, &formats.small_right, &control.detail, detail, colors.dim)?;
                }
                let knob_x = if control.on { track.right - 10.0 * s } else { track.left + 10.0 * s };
                if control.on {
                    rounded(rt, track, 10.0 * s, if hovered { colors.accent.with_alpha(0.85) } else { colors.accent }, None)?;
                } else {
                    rounded(rt, track, 10.0 * s, plain(hovered), Some(colors.dim))?;
                }
                let knob = D2D1_ELLIPSE { point: Vector2 { X: knob_x, Y: (track.top + track.bottom) / 2.0 }, radiusX: 6.0 * s, radiusY: 6.0 * s };
                let knob_color = if control.on { colors.accent_text } else { colors.dim };
                rt.FillEllipse(&knob, &rt.CreateSolidColorBrush(&color(knob_color), None)?);
            }
            Kind::Banner => {
                // Calm accent tint: information, not a warning
                rounded(rt, r, 6.0 * s, colors.accent.with_alpha(if hovered { 0.30 } else { 0.20 }), Some(colors.accent.with_alpha(0.5)))?;
                let caption = D2D_RECT_F { left: r.left + 12.0 * s, right: r.right - 34.0 * s, ..r };
                label(rt, &formats.body, &control.caption, caption, colors.text)?;
                label(rt, &formats.body_right, &control.detail, caption, colors.text)?;
                let chevron = D2D_RECT_F { left: r.right - 32.0 * s, right: r.right - 6.0 * s, ..r };
                draw_icon(rt, dwrite, &formats.glyph, control.icon, chevron, caps, colors.text)?;
            }
            Kind::Row => {
                rounded(rt, r, 6.0 * s, plain(hovered), Some(colors.border))?;
                let caption = D2D_RECT_F { left: r.left + 12.0 * s, right: r.right - 34.0 * s, ..r };
                label(rt, &formats.body, &control.caption, caption, colors.text)?;
                label(rt, &formats.body_right, &control.detail, caption, colors.dim)?;
                let chevron = D2D_RECT_F { left: r.right - 32.0 * s, right: r.right - 6.0 * s, ..r };
                draw_icon(rt, dwrite, &formats.glyph, control.icon, chevron, caps, colors.dim)?;
            }
            Kind::Tile => {
                let (fill, fg) = if control.on {
                    (if hovered { colors.accent.with_alpha(0.85) } else { colors.accent }, colors.accent_text)
                } else {
                    (plain(hovered), colors.text)
                };
                rounded(rt, r, 8.0 * s, fill, None)?;
                let icon = D2D_RECT_F { top: r.top + 8.0 * s, bottom: r.top + 34.0 * s, ..r };
                draw_icon(rt, dwrite, &formats.icon, control.icon, icon, 0.0, fg)?;
                let caption = D2D_RECT_F { top: r.top + 34.0 * s, bottom: r.top + 52.0 * s, ..r };
                label(rt, &formats.centered, &control.caption, caption, fg)?;
                // The shortcut, a little quieter
                let shortcut = D2D_RECT_F { top: r.top + 52.0 * s, bottom: r.bottom - 6.0 * s, ..r };
                label(rt, &formats.small_centered, &control.detail, shortcut, fg.with_alpha(0.78))?;
            }
            Kind::Button => {
                // Settings is filled; quitting is red like Windows' destructive actions
                let critical = control.command == Command::Action(FlyoutAction::Quit);
                let fg = if critical { colors.critical } else { colors.text };
                if critical && hovered {
                    rounded(rt, r, 6.0 * s, colors.critical.with_alpha(0.12), None)?;
                } else if hovered || !critical {
                    rounded(rt, r, 6.0 * s, plain(hovered), None)?;
                }
                // The gear leads, the × trails
                let (icon, caption) = if critical {
                    (D2D_RECT_F { left: r.right - 30.0 * s, right: r.right - 10.0 * s, ..r }, D2D_RECT_F { left: r.left + 12.0 * s, right: r.right - 34.0 * s, ..r })
                } else {
                    (D2D_RECT_F { left: r.left + 10.0 * s, right: r.left + 30.0 * s, ..r }, D2D_RECT_F { left: r.left + 36.0 * s, right: r.right - 6.0 * s, ..r })
                };
                draw_icon(rt, dwrite, &formats.glyph, control.icon, icon, caps, fg)?;
                label(rt, &formats.body, &control.caption, caption, fg)?;
            }
            Kind::Back => {
                if hovered {
                    rounded(rt, r, 6.0 * s, colors.hover, None)?;
                }
                draw_icon(rt, dwrite, &formats.glyph, control.icon, r, caps, colors.text)?;
            }
            Kind::Item => {
                if hovered {
                    rounded(rt, r, 6.0 * s, colors.hover, None)?;
                } else if control.on {
                    rounded(rt, r, 6.0 * s, colors.fill, None)?;
                }
                if control.on {
                    let check = D2D_RECT_F { left: r.left + 6.0 * s, right: r.left + 30.0 * s, ..r };
                    draw_icon(rt, dwrite, &formats.glyph, control.icon, check, caps, colors.accent)?;
                }
                let caption = D2D_RECT_F { left: r.left + 36.0 * s, right: r.right - 8.0 * s, ..r };
                label(rt, &formats.body, &control.caption, caption, colors.text)?;
            }
        }
    }
    Ok(())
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
