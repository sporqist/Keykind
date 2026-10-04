//! Direct2D drawing helpers shared by the on-screen keyboard and the tray flyout.

use reneo_core::osk::Rgba;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT};
use windows::Win32::Graphics::DirectWrite::{IDWriteFactory, IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL};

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
