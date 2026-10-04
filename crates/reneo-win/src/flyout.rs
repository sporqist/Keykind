//! The tray flyout (approved design C), opened by a left click on the tray icon.
//!
//! A small Direct2D window with Acrylic behind it, like Windows' own flyouts: an on/off switch, the layout choice in
//! standalone mode, tiles for the on-screen keyboard, one-handed mode and pausing, the current layer, and buttons for
//! the settings and quitting. Unlike the OSK it takes the focus, so it works with the keyboard (Tab, arrows, Enter,
//! Space, Esc), and it closes when it loses the focus. Screen readers can read and press every control. Actions are
//! posted to the tray window, which handles them like its menu commands. Lives on the UI thread.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use reneo_core::localization::{text, Language, Text};
use reneo_core::osk::Rgba;
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U};
use windows_numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetClientRect, PostMessageW,
    RegisterClassW, SetForegroundWindow, SetWindowPos, ShowWindow, TrackPopupMenuEx, HWND_TOPMOST, MF_CHECKED, MF_STRING,
    SWP_SHOWWINDOW, SW_HIDE, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE,
    WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETTINGCHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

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
    /// Layout and mode, or why ReNeo is bypassed
    pub subtitle: String,
    /// Standalone layouts to choose from; empty when the layout is chosen in Windows
    pub layouts: Vec<String>,
    pub selected_layout: Option<usize>,
    pub osk_visible: bool,
    pub one_handed: bool,
    pub layer: usize,
    pub mod4_lock: bool,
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

/// New state while the flyout is open (e.g. after one of its actions)
pub fn update(data: FlyoutData) {
    with_flyout(|flyout| {
        if flyout.visible && flyout.data != data {
            flyout.data = data;
            flyout.apply_appearance();
            flyout.redraw();
        }
    });
}

// ─── Controls ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Switch,
    Dropdown,
    Tile,
    Button,
}

#[derive(Clone, Debug)]
struct Control {
    kind: Kind,
    action: Option<FlyoutAction>,
    /// Opens the layout menu instead of an action
    choose_layout: bool,
    rect: D2D_RECT_F,
    caption: String,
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

/// Segoe Fluent Icons / Segoe MDL2 Assets glyphs
const ICON_KEYBOARD: &str = "\u{E765}";
const ICON_HAND: &str = "\u{E7C9}";
const ICON_PAUSE: &str = "\u{E769}";
const ICON_CHEVRON: &str = "\u{E70D}";

struct Palette {
    text: Rgba,
    dim: Rgba,
    fill: Rgba,
    hover: Rgba,
    border: Rgba,
    accent: Rgba,
    accent_text: Rgba,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            text: Rgba::rgb(0xf5, 0xf5, 0xf5),
            dim: Rgba::rgb(0xc8, 0xc8, 0xc8),
            fill: Rgba::rgb(0xff, 0xff, 0xff).with_alpha(0.06),
            hover: Rgba::rgb(0xff, 0xff, 0xff).with_alpha(0.11),
            border: Rgba::rgb(0xff, 0xff, 0xff).with_alpha(0.14),
            accent: Rgba::rgb(0x3c, 0xc3, 0xd6),
            accent_text: Rgba::rgb(0x0b, 0x1f, 0x22),
        }
    } else {
        Palette {
            text: Rgba::rgb(0x1a, 0x1a, 0x1a),
            dim: Rgba::rgb(0x5c, 0x5c, 0x5c),
            fill: Rgba::rgb(0, 0, 0).with_alpha(0.04),
            hover: Rgba::rgb(0, 0, 0).with_alpha(0.08),
            border: Rgba::rgb(0, 0, 0).with_alpha(0.14),
            accent: Rgba::rgb(0x05, 0x7a, 0x8c),
            accent_text: Rgba::rgb(0xff, 0xff, 0xff),
        }
    }
}

// ─── Window ────────────────────────────────────────────────────────────────────

struct Formats {
    scale: f32,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    centered: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    chevron: IDWriteTextFormat,
}

struct Flyout {
    hwnd: HWND,
    owner: HWND,
    data: FlyoutData,
    visible: bool,
    hidden_at: Instant,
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
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("ReNeoFlyout"), ..Default::default() };
            RegisterClassW(&class);
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("ReNeoFlyout"), w!("ReNeo"), WS_POPUP, 0, 0, 10, 10, Some(owner), None, Some(instance.into()), None)?
        };
        // SAFETY: plain FFI calls with valid pointers
        let (d2d, dwrite) = unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
            let margins = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            // Acrylic, the material of Windows' own flyouts (a plain colour when transparency effects are off)
            let backdrop = DWMSBT_TRANSIENTWINDOW;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4);
            (D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?)
        };
        let flyout = Flyout {
            hwnd,
            owner,
            data,
            visible: false,
            hidden_at: Instant::now() - Duration::from_secs(1),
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
        crate::theme::apply_menu_theme(hwnd, flyout.data.dark);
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
        let scale = self.scale();
        self.layout_controls(scale);
        let height = self.content_height(scale);
        let (width, height) = ((WIDTH * scale) as i32, height as i32);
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
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.visible = true;
        self.redraw();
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

    /// Places every control; positions in client pixels
    fn layout_controls(&mut self, s: f32) {
        let (pad, gap, width) = (PADDING * s, GAP * s, WIDTH * s);
        let data = &self.data;
        let mut controls = Vec::new();

        // Header: on/off switch at the right of the title
        let switch_caption = self.t(Text::FlyoutActive);
        controls.push(Control {
            kind: Kind::Switch,
            action: Some(FlyoutAction::ToggleEnabled),
            choose_layout: false,
            rect: D2D_RECT_F { left: width - pad - 110.0 * s, top: pad, right: width - pad, bottom: pad + 40.0 * s },
            caption: switch_caption,
            icon: "",
            on: data.enabled,
            status: self.on_off(data.enabled),
        });
        let mut y = pad + 40.0 * s + gap;

        if !data.layouts.is_empty() {
            y += 20.0 * s;
            let caption = data.selected_layout.and_then(|i| data.layouts.get(i)).cloned().unwrap_or_default();
            controls.push(Control {
                kind: Kind::Dropdown,
                action: None,
                choose_layout: true,
                rect: D2D_RECT_F { left: pad, top: y, right: width - pad, bottom: y + 34.0 * s },
                status: caption.clone(),
                caption,
                icon: ICON_CHEVRON,
                on: false,
            });
            y += 34.0 * s + gap;
        }

        let tile_width = (width - 2.0 * pad - 2.0 * 8.0 * s) / 3.0;
        let tiles = [
            (FlyoutAction::ToggleOsk, Text::FlyoutOsk, ICON_KEYBOARD, data.osk_visible),
            (FlyoutAction::ToggleOneHanded, Text::FlyoutOneHanded, ICON_HAND, data.one_handed),
            (FlyoutAction::ToggleEnabled, Text::FlyoutPause, ICON_PAUSE, !data.enabled),
        ];
        for (i, (action, caption, icon, on)) in tiles.into_iter().enumerate() {
            let left = pad + i as f32 * (tile_width + 8.0 * s);
            controls.push(Control {
                kind: Kind::Tile,
                action: Some(action),
                choose_layout: false,
                rect: D2D_RECT_F { left, top: y, right: left + tile_width, bottom: y + 64.0 * s },
                caption: self.t(caption),
                icon,
                on,
                status: self.on_off(on),
            });
        }
        // Chips and separator below the tiles, then the footer buttons
        y += 64.0 * s + gap + 22.0 * s + gap + 12.0 * s;
        let footer = |caption: String, action, left: f32, right: f32| Control {
            kind: Kind::Button,
            action: Some(action),
            choose_layout: false,
            rect: D2D_RECT_F { left, top: y, right, bottom: y + 32.0 * s },
            caption,
            icon: "",
            on: false,
            status: String::new(),
        };
        let settings = self.t(Text::FlyoutSettings);
        let quit = self.t(Text::FlyoutQuit);
        let formats = self.formats.as_ref();
        let measured = |caption: &str| formats.and_then(|f| unsafe { measure(&self.dwrite, &f.body, caption) }.ok()).unwrap_or(100.0 * s);
        let settings_width = measured(&settings) + 24.0 * s;
        let quit_width = measured(&quit) + 24.0 * s;
        controls.push(footer(settings, FlyoutAction::OpenSettings, pad, pad + settings_width));
        controls.push(footer(quit, FlyoutAction::Quit, width - pad - quit_width, width - pad));
        self.controls = controls;
    }

    fn content_height(&self, s: f32) -> f32 {
        self.controls.last().map_or(200.0 * s, |control| control.rect.bottom + PADDING * s)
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
            small: make(text, 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            centered: make(text, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            icon: make(icons, 20.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            chevron: make(icons, 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?,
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
            target.Clear(Some(&color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })));
            let rt: &ID2D1RenderTarget = &target;

            label(rt, &formats.title, "ReNeo", D2D_RECT_F { left: pad, top: pad, right: width - pad, bottom: pad + 20.0 * s }, colors.text)?;
            label(rt, &formats.small, &self.data.subtitle, D2D_RECT_F { left: pad, top: pad + 20.0 * s, right: width - pad - 110.0 * s, bottom: pad + 38.0 * s }, colors.dim)?;
            if let Some(dropdown) = self.controls.iter().find(|c| c.kind == Kind::Dropdown) {
                let caption = self.t(Text::FlyoutLayout);
                let rect = D2D_RECT_F { left: pad, top: dropdown.rect.top - 20.0 * s, right: width - pad, bottom: dropdown.rect.top - 4.0 * s };
                label(rt, &formats.small, &caption, rect, colors.dim)?;
            }

            for (i, control) in self.controls.iter().enumerate() {
                let hovered = self.hover == Some(i);
                draw_control(rt, formats, &colors, control, hovered, s)?;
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
                        (self.t(Text::OskMod4Lock), Rgba::rgb(0x9a, 0x47, 0x08), Rgba::rgb(0xff, 0xff, 0xff))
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
        if control.choose_layout {
            self.choose_layout(&control);
            return;
        }
        let Some(action) = control.action else { return };
        self.post(action);
        if matches!(action, FlyoutAction::OpenSettings | FlyoutAction::Quit) {
            self.hide();
        }
    }

    fn post(&self, action: FlyoutAction) {
        // SAFETY: plain FFI call to the tray window
        let _ = unsafe { PostMessageW(Some(self.owner), WM_FLYOUT_ACTION, WPARAM(action.code()), LPARAM(0)) };
    }

    /// The layout list as a native menu below the dropdown
    fn choose_layout(&mut self, control: &Control) {
        let mut corner = POINT { x: control.rect.left as i32, y: control.rect.bottom as i32 };
        // SAFETY: a menu created and destroyed here, shown for our own window
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut corner);
            let Ok(menu) = CreatePopupMenu() else { return };
            for (i, name) in self.data.layouts.iter().enumerate() {
                let flags = if self.data.selected_layout == Some(i) { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, flags, i + 1, &HSTRING::from(name.as_str()));
            }
            let chosen = TrackPopupMenuEx(menu, (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD).0, corner.x, corner.y, self.hwnd, None).0;
            let _ = DestroyMenu(menu);
            if chosen > 0 {
                self.post(FlyoutAction::Layout(chosen as usize - 1));
            }
        }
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
            })
            .collect();
        AccessibleState { name: "ReNeo".to_string(), keys, invoke: Some(invoke_from_screen_reader) }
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

unsafe fn draw_control(rt: &ID2D1RenderTarget, formats: &Formats, colors: &Palette, control: &Control, hovered: bool, s: f32) -> windows::core::Result<()> {
    let r = control.rect;
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        match control.kind {
            Kind::Switch => {
                // "Active" and a toggle switch, right-aligned
                let track = D2D_RECT_F { left: r.right - 40.0 * s, top: r.top + 10.0 * s, right: r.right, bottom: r.top + 30.0 * s };
                let caption = D2D_RECT_F { left: r.left, top: r.top, right: track.left - 8.0 * s, bottom: r.bottom };
                let format = &formats.body;
                format.SetTextAlignment(windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_TRAILING)?;
                label(rt, format, &control.caption, caption, colors.text)?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
                let knob_x = if control.on { track.right - 10.0 * s } else { track.left + 10.0 * s };
                if control.on {
                    rounded(rt, track, 10.0 * s, if hovered { colors.accent.with_alpha(0.85) } else { colors.accent }, None)?;
                } else {
                    rounded(rt, track, 10.0 * s, if hovered { colors.hover } else { colors.fill }, Some(colors.dim))?;
                }
                let knob = D2D1_ELLIPSE { point: Vector2 { X: knob_x, Y: (track.top + track.bottom) / 2.0 }, radiusX: 6.0 * s, radiusY: 6.0 * s };
                let knob_color = if control.on { colors.accent_text } else { colors.dim };
                rt.FillEllipse(&knob, &rt.CreateSolidColorBrush(&color(knob_color), None)?);
            }
            Kind::Dropdown => {
                rounded(rt, r, 6.0 * s, if hovered { colors.hover } else { colors.fill }, Some(colors.border))?;
                let caption = D2D_RECT_F { left: r.left + 10.0 * s, right: r.right - 30.0 * s, ..r };
                label(rt, &formats.body, &control.caption, caption, colors.text)?;
                let chevron = D2D_RECT_F { left: r.right - 30.0 * s, ..r };
                label(rt, &formats.chevron, control.icon, chevron, colors.dim)?;
            }
            Kind::Tile => {
                let (fill, fg) = if control.on {
                    (if hovered { colors.accent.with_alpha(0.85) } else { colors.accent }, colors.accent_text)
                } else {
                    (if hovered { colors.hover } else { colors.fill }, colors.text)
                };
                rounded(rt, r, 8.0 * s, fill, None)?;
                let icon = D2D_RECT_F { top: r.top + 8.0 * s, bottom: r.top + 36.0 * s, ..r };
                label(rt, &formats.icon, control.icon, icon, fg)?;
                let caption = D2D_RECT_F { top: r.top + 36.0 * s, bottom: r.bottom - 6.0 * s, ..r };
                label(rt, &formats.centered, &control.caption, caption, fg)?;
            }
            Kind::Button => {
                if hovered || control.action == Some(FlyoutAction::OpenSettings) {
                    rounded(rt, r, 6.0 * s, if hovered { colors.hover } else { colors.fill }, None)?;
                }
                label(rt, &formats.centered, &control.caption, r, colors.text)?;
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
                k if k == VK_ESCAPE.0 => flyout.hide(),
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
            with_flyout(|flyout| crate::theme::apply_menu_theme(flyout.hwnd, flyout.data.dark));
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
