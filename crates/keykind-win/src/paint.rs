//! Direct2D drawing helpers shared by the on-screen keyboard and the tray flyout.

use keykind_core::config::Renderer;
use keykind_core::osk::Rgba;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED, DWRITE_MEASURING_MODE_NATURAL,
};
use windows_numerics::Vector2;

thread_local! {
    static RENDERER: std::cell::Cell<Renderer> = const { std::cell::Cell::new(Renderer::Software) };
}

/// Chooses who draws the windows of this thread from now on. Windows that have a render target make a new one on their
/// next paint (see [`renderer`]).
pub fn set_renderer(renderer: Renderer) {
    RENDERER.with(|cell| cell.set(renderer));
}

/// The configured renderer, unless development builds were started with another on the command line: `--renderer
/// hardware`, or `hardware`/`software` among a preview's options
pub fn use_configured_renderer(configured: Renderer) {
    #[cfg(debug_assertions)]
    let configured = std::env::args().skip(1).find_map(|arg| Renderer::parse(&arg)).unwrap_or(configured);
    set_renderer(configured);
}

pub fn renderer() -> Renderer {
    RENDERER.with(std::cell::Cell::get)
}

/// Properties for a window's render target: premultiplied alpha, so the backdrop shows where nothing is drawn, in
/// pixels, and drawn by the processor or the graphics card. Software targets present through GDI into the same DWM
/// window, so Acrylic, Mica and the rounded corners stay. Hardware targets fall back to software without a graphics
/// card.
pub fn target_properties() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        r#type: match renderer() {
            Renderer::Software => D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            Renderer::Hardware => D2D1_RENDER_TARGET_TYPE_DEFAULT,
        },
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    }
}

thread_local! {
    static FACTORIES: std::cell::RefCell<Option<(ID2D1Factory, IDWriteFactory)>> = const { std::cell::RefCell::new(None) };
}

/// The Direct2D and DirectWrite factories of this thread, created on first use. The flyout and the on-screen keyboard
/// share them, and with hardware rendering one Direct3D device: each Direct2D factory makes its own, and a second device
/// took about 19 MB more when the on-screen keyboard opened (`--memory-report osk hardware`).
pub fn factories() -> windows::core::Result<(ID2D1Factory, IDWriteFactory)> {
    FACTORIES.with(|cell| {
        if let Some(factories) = cell.borrow().as_ref() {
            return Ok(factories.clone());
        }
        // SAFETY: plain factory creation; a single-threaded factory, only used on this thread
        let factories = unsafe { (D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?) };
        *cell.borrow_mut() = Some(factories.clone());
        Ok(factories)
    })
}

/// For the memory report: forgets the factories, so they go once nothing else holds them
#[cfg(debug_assertions)]
pub fn debug_drop_factories() {
    FACTORIES.with(|cell| cell.borrow_mut().take());
}

pub fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Fills a rounded rectangle and optionally strokes its border
pub unsafe fn rounded(rt: &ID2D1RenderTarget, rect: D2D_RECT_F, radius: f32, fill: Rgba, border: Option<Rgba>) -> windows::core::Result<()> {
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

pub unsafe fn label(rt: &ID2D1RenderTarget, format: &IDWriteTextFormat, text: &str, rect: D2D_RECT_F, c: Rgba) -> windows::core::Result<()> {
    // SAFETY: valid render target inside BeginDraw
    unsafe {
        let brush = rt.CreateSolidColorBrush(&color(c), None)?;
        rt.DrawText(&wide(text), format, &rect, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
    }
    Ok(())
}

pub unsafe fn measure(dwrite: &IDWriteFactory, format: &IDWriteTextFormat, text: &str) -> windows::core::Result<f32> {
    // SAFETY: valid factory and format
    unsafe {
        let layout = dwrite.CreateTextLayout(&wide(text), format, 10_000.0, 10_000.0)?;
        let mut metrics = Default::default();
        layout.GetMetrics(&mut metrics)?;
        Ok(metrics.widthIncludingTrailingWhitespace)
    }
}

/// How far the ink of `text` sits below the middle of a box of `height` (negative: above), e.g. for "H" the middle of
/// the capitals, which is where text looks centred
pub unsafe fn ink_offset(dwrite: &IDWriteFactory, format: &IDWriteTextFormat, text: &str, height: f32) -> windows::core::Result<f32> {
    // SAFETY: valid factory and format
    unsafe {
        let layout = dwrite.CreateTextLayout(&wide(text), format, 10_000.0, height)?;
        // Overhangs are how far the ink reaches beyond the box at the top and bottom
        let overhang = layout.GetOverhangMetrics()?;
        Ok((overhang.bottom - overhang.top) / 2.0)
    }
}

/// Draws an icon glyph with its ink centred vertically in `rect`, moved by `offset` (see [`ink_offset`]). Icon fonts
/// don't sit in the middle of their line box, so centring the line (as `label` does) leaves them off next to text.
pub unsafe fn draw_icon(rt: &ID2D1RenderTarget, dwrite: &IDWriteFactory, format: &IDWriteTextFormat, glyph: &str, rect: D2D_RECT_F, offset: f32, c: Rgba) -> windows::core::Result<()> {
    // SAFETY: valid factory, format and render target inside BeginDraw
    unsafe {
        let height = rect.bottom - rect.top;
        let shift = offset - ink_offset(dwrite, format, glyph, height)?;
        let layout = dwrite.CreateTextLayout(&wide(glyph), format, rect.right - rect.left, height)?;
        let brush = rt.CreateSolidColorBrush(&color(c), None)?;
        rt.DrawTextLayout(Vector2 { X: rect.left, Y: rect.top + shift }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
    }
    Ok(())
}
