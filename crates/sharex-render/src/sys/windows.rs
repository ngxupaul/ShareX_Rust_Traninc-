//! Emoji and editor captions drawn with Direct2D and DirectWrite. DirectWrite draws the
//! color layers Segoe UI Emoji has on Windows 11, the Fluent emoji; the cross-platform text engine only reads the
//! older flat layers of the same font.

use std::cell::OnceCell;
use tiny_skia::{Pixmap, PremultipliedColorU8};
use windows::core::{w, Result};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows_numerics::Vector2;

/// The largest side drawn, so a broken sequence that lays out very wide cannot allocate without bound.
const MAX_SIDE: f32 = 8192.0;

/// The factories, made once per thread: the Direct2D one is single-threaded and COM objects stay on their thread.
struct Factories {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
}

thread_local! {
    static FACTORIES: OnceCell<Option<Factories>> = const { OnceCell::new() };
}

fn factories() -> Result<Factories> {
    unsafe {
        // COM for WIC. A thread COM already runs on (the UI thread) keeps its own mode, which is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        Ok(Factories {
            d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
            dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
        })
    }
}

/// `glyph` drawn in Segoe UI Emoji at `font_size` with room around its line box, or `None` when Direct2D or
/// DirectWrite is not there.
pub(super) fn draw_emoji(glyph: &str, font_size: f32) -> Option<Pixmap> {
    FACTORIES.with(|cell| {
        let f = cell.get_or_init(|| factories().ok()).as_ref()?;
        draw(f, glyph, font_size, None).ok().flatten()
    })
}

pub(super) fn caption_mask(title: &str, size: f32, width: u32, height: u32) -> Option<Pixmap> {
    if width == 0 || height == 0 || width > MAX_SIDE as u32 || height > 256 || !size.is_finite() || size <= 0. {
        return None;
    }
    FACTORIES.with(|cell| {
        let f = cell.get_or_init(|| factories().ok()).as_ref()?;
        draw(f, title, size, Some((width, height))).ok().flatten()
    })
}

fn draw(f: &Factories, glyph: &str, font_size: f32, caption: Option<(u32, u32)>) -> Result<Option<Pixmap>> {
    use windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_BOLD;
    use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE;
    let text: Vec<u16> = glyph.encode_utf16().collect();
    unsafe {
        let format = f.dwrite.CreateTextFormat(
            if caption.is_some() { w!("Segoe UI") } else { w!("Segoe UI Emoji") },
            None,
            if caption.is_some() { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            font_size,
            w!(""),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let layout = f.dwrite.CreateTextLayout(&text, &format, MAX_SIDE, MAX_SIDE)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        if let Some((w, _)) = caption {
            let available = w.saturating_sub(8).max(1) as f32;
            if metrics.widthIncludingTrailingWhitespace > available && font_size > 8. {
                let size = (font_size * available / metrics.widthIncludingTrailingWhitespace).max(8.);
                let range = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: text.len() as u32,
                };
                layout.SetFontSize(size, range)?;
                layout.GetMetrics(&mut metrics)?;
            }
        }
        // Room for color layers that overhang the line box.
        let margin = (font_size * 0.25).ceil();
        let width = (metrics.widthIncludingTrailingWhitespace + margin * 2.0).ceil().clamp(1.0, MAX_SIDE) as u32;
        let height = (metrics.height + margin * 2.0).ceil().clamp(1.0, MAX_SIDE) as u32;

        let (width, height, origin) = if let Some((w, h)) = caption {
            let x = (w as f32 - metrics.widthIncludingTrailingWhitespace) * 0.5;
            let y = (h as f32 - metrics.height) * 0.5;
            (w, h, Vector2 { X: x, Y: y })
        } else {
            (width, height, Vector2 { X: margin, Y: margin })
        };

        let bitmap = f.wic.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            ..Default::default()
        };
        let target = f.d2d.CreateWicBitmapRenderTarget(&bitmap, &props)?;
        let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        target.BeginDraw();
        target.Clear(Some(&D2D1_COLOR_F::default()));
        let options = if caption.is_some() { D2D1_DRAW_TEXT_OPTIONS_NONE } else { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT };
        target.DrawTextLayout(origin, &layout, &brush, options);
        target.EndDraw(None, None)?;

        let stride = width * 4;
        let mut bgra = vec![0u8; (stride * height) as usize];
        bitmap.CopyPixels(std::ptr::null(), stride, &mut bgra)?;
        Ok(pixmap_from_pbgra(&bgra, width, height))
    }
}

/// Premultiplied BGRA pixels as a pixmap (premultiplied RGBA).
fn pixmap_from_pbgra(bgra: &[u8], width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    for (dst, src) in pixmap.pixels_mut().iter_mut().zip(bgra.as_chunks::<4>().0) {
        let a = src[3];
        // Clamped so rounding in the source can never break the premultiplied invariant.
        *dst = PremultipliedColorU8::from_rgba(src[2].min(a), src[1].min(a), src[0].min(a), a)?;
    }
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captions_fit_their_column() {
        let mask = caption_mask("Thiết kế thanh công cụ", 42., 210, 48).expect("caption");
        let mut ink = mask.pixels().iter().enumerate().filter(|(_, p)| p.alpha() != 0);
        assert!(ink.next().is_some());
        assert!(ink.all(|(i, _)| (1..209).contains(&(i % 210))));
        assert!(caption_mask("test", 16., 0, 20).is_none());
    }

    #[test]
    fn draws_a_color_emoji() {
        let p = draw_emoji("\u{1f600}", 96.0).expect("Direct2D emoji");
        // A color glyph, not a white silhouette: some visible pixel is clearly not gray.
        let colored = p.pixels().iter().any(|c| c.alpha() > 128 && (c.red() as i32 - c.blue() as i32).abs() > 64);
        assert!(colored);
    }

    #[test]
    fn a_wide_sequence_is_not_clipped() {
        let one = draw_emoji("\u{1f600}", 48.0).unwrap();
        let four = draw_emoji("\u{1f600}\u{1f600}\u{1f600}\u{1f600}", 48.0).unwrap();
        assert!(four.width() > one.width() * 3, "{} vs {}", four.width(), one.width());
        assert_eq!(four.height(), one.height());
    }

    #[test]
    fn converts_bgra_to_rgba() {
        let p = pixmap_from_pbgra(&[10, 20, 30, 40, 0, 0, 0, 0], 2, 1).unwrap();
        let c = p.pixels()[0];
        assert_eq!((c.red(), c.green(), c.blue(), c.alpha()), (30, 20, 10, 40));
        assert_eq!(p.pixels()[1].alpha(), 0);
    }
}
