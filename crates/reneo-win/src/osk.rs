//! The on-screen keyboard window: Win32 + Direct2D, drawing what `reneo_core::osk` computes.
//!
//! A top-level window that never takes focus (so typing continues in the window the user is in), stays on top, has
//! Mica behind it and can be dragged and resized with a fixed aspect ratio. Windows draws Mica as a plain colour when
//! "Transparency effects" are off. Light or dark follows the Windows app setting unless configured. Replaces the D
//! version's Cairo OSK (source/osk.d). Lives on the UI thread.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reneo_core::config::AppearanceSetting;
use reneo_core::layout::Layout;
use reneo_core::localization::{text, Language, Text};
use reneo_core::keys::ModKind;
use reneo_core::osk::{self, Appearance, Finger, KeyView, Mark, OskOptions, Rgba, Scene, SceneInput, Shape};
use windows::Win32::UI::Accessibility::{IRawElementProviderSimple, UiaReturnRawElementProvider, UiaRootObjectId};

use crate::uia::{self, AccessibleKey, AccessibleState};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1Geometry, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_COMBINE_MODE_UNION,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowRect, KillTimer, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_TIMER,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    WMSZ_BOTTOM, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WM_CLOSE, WM_DPICHANGED,
    WM_GETOBJECT, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_SIZING,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
};

// ─── Interface ─────────────────────────────────────────────────────────────────

/// Settings that change only on reload
#[derive(Clone)]
pub struct OskSetup {
    pub layouts: Arc<Vec<Layout>>,
    pub options: OskOptions,
    pub appearance: AppearanceSetting,
    pub language: Language,
}

/// What the hook reports
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OskState {
    pub layout: Option<usize>,
    pub layer: usize,
    pub capslock: bool,
    pub mod4_lock: bool,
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
            osk.start_fade();
            osk.state = state;
            osk.redraw();
            if let (true, true, Some(root)) = (layer_changed, osk.visible, &osk.uia_root) {
                uia::announce(root, &text(osk.setup.language, Text::OskLayer, &[&state.layer.max(1)]));
            }
        }
    });
}

/// New layouts and settings after a reload
pub fn set_setup(setup: &OskSetup) {
    with_osk(|osk| {
        osk.setup = setup.clone();
        osk.apply_appearance();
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
    let width = if options.numpad { 20.0 } else { 15.0 };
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
fn system_is_light() -> bool {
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
    /// Text formats for the current unit size: labels, small labels, status bar and headers
    formats: Option<(f32, [IDWriteTextFormat; 4])>,
    /// Close button in client pixels, for hit testing
    close_button: D2D_RECT_F,
    /// Layer change in progress: the state faded from, and when the fade started
    fade: Option<(OskState, Instant)>,
    /// The keys of the last drawn frame, for screen readers
    accessible: Vec<AccessibleKey>,
    /// Created when a screen reader first asks
    uia_root: Option<IRawElementProviderSimple>,
}

/// The keyboard's state for screen readers
fn accessible_state() -> Option<AccessibleState> {
    with_osk(|osk| AccessibleState { name: window_title(osk.setup.language), keys: osk.accessible.clone() })
}

fn window_title(language: Language) -> String {
    // Without the access key marker and the hotkey column of the menu item
    text(language, Text::MenuOsk, &[&""]).replace(['&', '\t'], "").trim().to_string()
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

/// Is "Animation effects" on in Windows' accessibility settings?
fn animations_enabled() -> bool {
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
            let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("ReNeoOsk"), ..Default::default() };
            RegisterClassW(&class);
            let title = HSTRING::from(text(setup.language, Text::MenuOsk, &[&""]).replace(['&', '\t'], ""));
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("ReNeoOsk"),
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
        let (d2d, dwrite) = unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
            // The whole window is DWM frame, so the backdrop shows wherever nothing is drawn
            let margins = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let backdrop = DWMSBT_MAINWINDOW;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4);
            (D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?)
        };
        let mut osk = Osk {
            hwnd,
            setup,
            state,
            visible: false,
            dark: false,
            d2d,
            dwrite,
            target: None,
            formats: None,
            close_button: D2D_RECT_F::default(),
            fade: None,
            accessible: Vec::new(),
            uia_root: None,
        };
        osk.apply_appearance();
        osk.place_default();
        Ok(osk)
    }

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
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

    fn height_for_width(&self, width: i32) -> i32 {
        let (units_w, units_h) = content_units(&self.setup.options);
        (width as f32 * units_h / units_w).round() as i32
    }

    fn appearance(&self) -> Appearance {
        if self.dark { Appearance::Dark } else { Appearance::Light }
    }

    // ─── Drawing ───────────────────────────────────────────────────────────────

    fn paint(&mut self) -> windows::core::Result<()> {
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
                    // Draw in pixels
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

        let layouts = Arc::clone(&self.setup.layouts);
        let layout = self.state.layout.and_then(|i| layouts.get(i));
        let input = SceneInput {
            layout,
            layer: self.state.layer.max(1),
            capslock: self.state.capslock,
            appearance: self.appearance(),
            language: self.setup.language,
        };
        let scene = osk::scene(&input, &self.setup.options);
        // The scene faded from, and how far the fade is (0 to 1). Only when the keys are the same, so a layout change
        // doesn't blend unrelated keys.
        let fade = self.fade.and_then(|(from, start)| {
            let progress = start.elapsed().as_secs_f32() / FADE.as_secs_f32();
            let old_layout = from.layout.and_then(|i| layouts.get(i));
            let old_input = SceneInput { layout: old_layout, layer: from.layer.max(1), capslock: from.capslock, ..input };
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
                }
            })
            .collect();

        // SAFETY: drawing between BeginDraw and EndDraw on a valid target
        let result = unsafe {
            target.BeginDraw();
            target.Clear(Some(&color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })));
            let rt: &ID2D1RenderTarget = &target;
            self.close_button = draw_status(rt, &self.dwrite, &formats[2], &scene, status, layout_name.as_deref(), &self.state, self.setup.language, self.dark)?;
            for header in &scene.headers {
                draw_header(rt, &formats[3], &frame, header, self.setup.language)?;
            }
            for (i, key) in scene.keys.iter().enumerate() {
                let from = fade.as_ref().map(|(old, progress)| (&old.keys[i], *progress));
                draw_key(rt, &self.d2d, &formats, &frame, key, from)?;
            }
            target.EndDraw(None, None)
        };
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
            _ if contains(self.close_button, x as f32, y as f32) => HTCLIENT,
            // Everything else drags the window
            _ => HTCAPTION,
        };
        LRESULT(hit as isize)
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

// ─── Drawing helpers ───────────────────────────────────────────────────────────

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Fills a rounded rectangle and optionally strokes its border
unsafe fn rounded(rt: &ID2D1RenderTarget, rect: D2D_RECT_F, radius: f32, fill: Rgba, border: Option<Rgba>) -> windows::core::Result<()> {
    let shape = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        rt.FillRoundedRectangle(&shape, &rt.CreateSolidColorBrush(&color(fill), None)?);
        if let Some(border) = border {
            let inset = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: rect.left + 0.5, top: rect.top + 0.5, right: rect.right - 0.5, bottom: rect.bottom - 0.5 },
                radiusX: radius,
                radiusY: radius,
            };
            rt.DrawRoundedRectangle(&inset, &rt.CreateSolidColorBrush(&color(border), None)?, 1.0, None);
        }
    }
    Ok(())
}

unsafe fn label(rt: &ID2D1RenderTarget, format: &IDWriteTextFormat, text: &str, rect: D2D_RECT_F, c: Rgba) -> windows::core::Result<()> {
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        let brush = rt.CreateSolidColorBrush(&color(c), None)?;
        rt.DrawText(&wide(text), format, &rect, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
    }
    Ok(())
}

/// Linear blend of two colours, `t` from 0 (`a`) to 1 (`b`)
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: lerp(a.r, b.r), g: lerp(a.g, b.g), b: lerp(a.b, b.b), a: lerp(a.a, b.a) }
}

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
            blended = KeyView { fill: mix(old.fill, key.fill, t), border: mix(old.border, key.border, t), ..key.clone() };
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

/// Status bar: layout name, layer and Mod4 lock as chips, and a close button. Returns the close button's rectangle.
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
) -> windows::core::Result<D2D_RECT_F> {
    let height = rect.bottom - rect.top;
    let neutral = if dark { Rgba::rgb(0xff, 0xff, 0xff).with_alpha(0.10) } else { Rgba::rgb(0, 0, 0).with_alpha(0.06) };
    let mut chips: Vec<(String, Rgba, Rgba)> = Vec::new();
    if let Some(name) = layout_name {
        chips.push((name.to_string(), neutral, scene.text));
    }
    chips.push((text(language, Text::OskLayer, &[&state.layer.max(1)]), scene.accent, scene.accent_text));
    if state.mod4_lock {
        chips.push((text(language, Text::OskMod4Lock, &[]), Rgba::rgb(0x9a, 0x47, 0x08), Rgba::rgb(0xff, 0xff, 0xff)));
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
        let close = D2D_RECT_F { left: rect.right - height * 1.3, top: rect.top, right: rect.right, bottom: rect.bottom };
        label(rt, format, "✕", close, scene.text)?;
        Ok(close)
    }
}

unsafe fn measure(dwrite: &IDWriteFactory, format: &IDWriteTextFormat, text: &str) -> windows::core::Result<f32> {
    // SAFETY: valid factory and format
    unsafe {
        let layout = dwrite.CreateTextLayout(&wide(text), format, 10_000.0, 10_000.0)?;
        let mut metrics = Default::default();
        layout.GetMetrics(&mut metrics)?;
        Ok(metrics.widthIncludingTrailingWhitespace)
    }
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
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: standard paint cycle on our own window
            unsafe {
                BeginPaint(hwnd, &mut paint);
                with_osk(|osk| {
                    if let Err(e) = osk.paint() {
                        debug_log!("Could not draw the on-screen keyboard: {e}");
                    }
                });
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            with_osk(|osk| osk.redraw());
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            with_osk(|osk| {
                if contains(osk.close_button, x, y) {
                    osk.set_visible(false);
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
