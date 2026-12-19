//! Minimal binding to the public SkiaSharp 3.119.4 native C API.
//! Only the Windows Combine decorations use it. See the versioned
//! binding/SkiaSharp/SkiaApi.generated.cs for its ABI.

use super::CombineDecoration;
use image::{Rgba, RgbaImage};
use std::{
    ffi::{CStr, c_void},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{NonNull, null_mut},
    sync::OnceLock,
};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
            LoadLibraryExW,
        },
    },
    core::{PCSTR, PCWSTR},
};

type Handle = *mut c_void;
type Delete = unsafe extern "C" fn(Handle);
const BGRA_8888: i32 = 6;
const PREMULTIPLIED: i32 = 2;
const UTF16: i32 = 1;
const BOLD: i32 = 700;
const NORMAL_WIDTH: i32 = 5;
const UPRIGHT: i32 = 0;
const STROKE: i32 = 1;
const WHITE: u32 = 0xffff_ffff;
const BADGE_RED: u32 = 0xffe5_3935;

struct Module(HMODULE);

// The loader reference keeps the code resident. The function table is
// immutable, and bitmap, canvas and font objects stay on the calling thread.
unsafe impl Send for Module {}
unsafe impl Sync for Module {}

impl Module {
    fn open(path: &Path) -> Option<Self> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            LoadLibraryExW(
                PCWSTR(path.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .ok()
            .map(Self)
        }
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

#[repr(C)]
struct ImageInfo {
    color_space: Handle,
    width: i32,
    height: i32,
    color_type: i32,
    alpha_type: i32,
}

#[repr(C)]
#[derive(Default)]
struct FontMetrics {
    flags: u32,
    top: f32,
    ascent: f32,
    descent: f32,
    bottom: f32,
    leading: f32,
    average_width: f32,
    max_width: f32,
    x_min: f32,
    x_max: f32,
    x_height: f32,
    cap_height: f32,
    underline_thickness: f32,
    underline_position: f32,
    strikeout_thickness: f32,
    strikeout_position: f32,
}

#[repr(C)]
#[derive(Default)]
struct Run {
    glyphs: *mut u16,
    positions: *mut Point,
    utf8: Handle,
    clusters: Handle,
}

#[repr(C)]
struct Point {
    x: f32,
    y: f32,
}

// All symbols are loaded together, so a missing export leaves the fallback
// renderer available. The signature of each export comes from the pinned ABI.
macro_rules! skia_api {
    ($($name:ident($($arg:ty),*) $(-> $result:ty)?;)+) => {
        struct Api {
            _module: Module,
            $($name: unsafe extern "C" fn($($arg),*) $(-> $result)?,)+
        }

        impl Api {
            fn open() -> Option<Self> {
                let exe = std::env::current_exe().ok()?;
                let module = Module::open(&exe.parent()?.join("libSkiaSharp.dll"))?;
                let get = |name: &CStr| unsafe {
                    GetProcAddress(module.0, PCSTR(name.as_ptr().cast()))
                };
                $(let $name = unsafe {
                    std::mem::transmute::<_, unsafe extern "C" fn($($arg),*) $(-> $result)?>(
                        get(CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).ok()?)?
                    )
                };)+
                let api = Self { _module: module, $($name,)+ };
                (unsafe { (api.sk_version_get_milestone)() } == 119
                    && unsafe { (api.sk_version_get_increment)() } == 0)
                    .then_some(api)
            }
        }
    }
}

skia_api! {
    sk_version_get_milestone() -> i32;
    sk_version_get_increment() -> i32;
    sk_bitmap_new() -> Handle;
    sk_bitmap_destructor(Handle);
    sk_bitmap_install_pixels(Handle, *const ImageInfo, *mut u32, usize, Handle, Handle) -> bool;
    sk_canvas_new_from_bitmap(Handle) -> Handle;
    sk_canvas_destroy(Handle);
    sk_canvas_translate(Handle, f32, f32);
    sk_canvas_draw_circle(Handle, f32, f32, f32, Handle);
    sk_canvas_draw_text_blob(Handle, Handle, f32, f32, Handle);
    sk_fontstyle_new(i32, i32, i32) -> Handle;
    sk_fontstyle_delete(Handle);
    sk_typeface_create_from_name(*const i8, Handle) -> Handle;
    sk_typeface_ref_default() -> Handle;
    sk_typeface_unref(Handle);
    sk_font_new_with_values(Handle, f32, f32, f32) -> Handle;
    sk_font_delete(Handle);
    sk_font_set_size(Handle, f32);
    sk_font_get_metrics(Handle, *mut FontMetrics) -> f32;
    sk_font_measure_text_no_return(Handle, *const u16, usize, i32, Handle, Handle, *mut f32);
    sk_font_text_to_glyphs(Handle, *const u16, usize, i32, *mut u16, i32) -> i32;
    sk_font_get_pos(Handle, *const u16, i32, *mut Point, *const Point);
    sk_textblob_builder_new() -> Handle;
    sk_textblob_builder_delete(Handle);
    sk_textblob_builder_make(Handle) -> Handle;
    sk_textblob_builder_alloc_run_pos(Handle, Handle, i32, Handle, *mut Run);
    sk_textblob_unref(Handle);
    sk_paint_new() -> Handle;
    sk_paint_delete(Handle);
    sk_paint_set_antialias(Handle, bool);
    sk_paint_set_color(Handle, u32);
    sk_paint_set_style(Handle, i32);
    sk_paint_set_stroke_width(Handle, f32);
    sk_color_premultiply(u32) -> u32;
    sk_color_unpremultiply(u32) -> u32;
}

static SKIA: OnceLock<Option<Api>> = OnceLock::new();

pub(super) fn available() -> bool {
    SKIA.get_or_init(Api::open).is_some()
}

struct Owned(NonNull<c_void>, Delete);

impl Owned {
    fn new(raw: Handle, delete: Delete) -> Option<Self> {
        Some(Self(NonNull::new(raw)?, delete))
    }

    fn raw(&self) -> Handle {
        self.0.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the pointer is owned by this guard and is freed exactly once.
        unsafe { (self.1)(self.raw()) };
    }
}

struct Area {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Area {
    fn clipped(image: &RgbaImage, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left: (left.floor() as u32).min(image.width()),
            top: (top.floor() as u32).min(image.height()),
            right: (right.ceil() as u32).min(image.width()),
            bottom: (bottom.ceil() as u32).min(image.height()),
        }
    }
}

pub(super) fn draw(image: &mut RgbaImage, decoration: CombineDecoration<'_>) -> Option<()> {
    let api = SKIA.get_or_init(Api::open).as_ref()?;
    let (text, size, color, center_x, center_y, max_width, badge) = match decoration {
        CombineDecoration::Caption {
            text,
            center_x,
            top,
            height,
            column_width,
            size,
            argb,
        } => {
            if text.trim().is_empty() {
                return Some(());
            }
            (
                text.encode_utf16().collect::<Vec<_>>(),
                size,
                argb,
                center_x as f32,
                top as f32 + height as f32 * 0.5,
                Some(column_width.saturating_sub(8).max(1) as f32),
                None,
            )
        }
        CombineDecoration::Number {
            number,
            image_x,
            image_y,
            title_size,
        } => {
            let radius = (title_size * 0.75).clamp(12., 40.);
            (
                number.to_string().encode_utf16().collect(),
                radius * 1.1,
                WHITE,
                image_x as f32 + radius * 1.4,
                image_y as f32 + radius * 1.4,
                None,
                Some(radius),
            )
        }
    };
    if !size.is_finite() || size <= 0. {
        return None;
    }

    // SAFETY: all native objects are local, checked for null and released by
    // their matching destructors. The pinned Skia functions borrow our text
    // and bitmap buffers only while those allocations are alive.
    unsafe {
        let style = Owned::new(
            (api.sk_fontstyle_new)(BOLD, NORMAL_WIDTH, UPRIGHT),
            api.sk_fontstyle_delete,
        )?;
        let face = (api.sk_typeface_create_from_name)(c"Segoe UI".as_ptr(), style.raw());
        let face = Owned::new(
            if face.is_null() {
                (api.sk_typeface_ref_default)()
            } else {
                face
            },
            api.sk_typeface_unref,
        )?;
        let font = Owned::new(
            (api.sk_font_new_with_values)(face.raw(), size, 1., 0.),
            api.sk_font_delete,
        )?;
        let measure = || {
            let mut width = 0.;
            (api.sk_font_measure_text_no_return)(
                font.raw(),
                text.as_ptr(),
                text.len() * 2,
                UTF16,
                null_mut(),
                null_mut(),
                &mut width,
            );
            width
        };
        let mut width = measure();
        if let Some(limit) = max_width
            && width > limit
        {
            (api.sk_font_set_size)(font.raw(), (size * limit / width).max(8.));
            width = measure();
        }
        let mut metrics = FontMetrics::default();
        (api.sk_font_get_metrics)(font.raw(), &mut metrics);
        let baseline = center_y - (metrics.ascent + metrics.descent) * 0.5;
        let x = center_x - width * 0.5;
        let extra = badge.map_or(size, |radius| radius + 4.);
        let area = Area::clipped(
            image,
            x - extra,
            (baseline + metrics.top).min(center_y - extra) - 2.,
            center_x + width * 0.5 + extra,
            (baseline + metrics.bottom).max(center_y + extra) + 2.,
        );
        let count = (api.sk_font_text_to_glyphs)(
            font.raw(),
            text.as_ptr(),
            text.len() * 2,
            UTF16,
            null_mut(),
            0,
        );
        if count <= 0 {
            return None;
        }
        let builder = Owned::new(
            (api.sk_textblob_builder_new)(),
            api.sk_textblob_builder_delete,
        )?;
        let mut run = Run::default();
        (api.sk_textblob_builder_alloc_run_pos)(
            builder.raw(),
            font.raw(),
            count,
            null_mut(),
            &mut run,
        );
        if run.glyphs.is_null() || run.positions.is_null() {
            return None;
        }
        if (api.sk_font_text_to_glyphs)(
            font.raw(),
            text.as_ptr(),
            text.len() * 2,
            UTF16,
            run.glyphs,
            count,
        ) != count
        {
            return None;
        }
        (api.sk_font_get_pos)(
            font.raw(),
            run.glyphs,
            count,
            run.positions,
            &Point { x: 0., y: 0. },
        );
        let blob = Owned::new(
            (api.sk_textblob_builder_make)(builder.raw()),
            api.sk_textblob_unref,
        )?;
        let paint = Owned::new((api.sk_paint_new)(), api.sk_paint_delete)?;
        (api.sk_paint_set_antialias)(paint.raw(), true);
        draw_on_crop(api, image, area, |canvas| {
            (api.sk_paint_set_color)(paint.raw(), color);
            if let Some(radius) = badge {
                (api.sk_paint_set_color)(paint.raw(), BADGE_RED);
                (api.sk_canvas_draw_circle)(canvas, center_x, center_y, radius, paint.raw());
                (api.sk_paint_set_color)(paint.raw(), WHITE);
                (api.sk_paint_set_style)(paint.raw(), STROKE);
                (api.sk_paint_set_stroke_width)(paint.raw(), (radius * 0.12).max(2.));
                (api.sk_canvas_draw_circle)(canvas, center_x, center_y, radius, paint.raw());
                (api.sk_paint_set_style)(paint.raw(), 0);
            }
            (api.sk_canvas_draw_text_blob)(canvas, blob.raw(), x, baseline, paint.raw());
        })
    }
}

// Rasterize onto a small crop of the real destination. Skia composites the
// decoration directly over the image, preserving its own coverage rounding.
fn draw_on_crop(
    api: &Api,
    image: &mut RgbaImage,
    area: Area,
    paint: impl FnOnce(Handle),
) -> Option<()> {
    let width = area.right.checked_sub(area.left)? as usize;
    let height = area.bottom.checked_sub(area.top)? as usize;
    if width == 0 || height == 0 {
        return Some(());
    }
    let mut pixels = Vec::with_capacity(width.checked_mul(height)?);
    let premultiply = |pixel: Rgba<u8>| {
        let [r, g, b, a] = pixel.0;
        let argb = u32::from_be_bytes([a, r, g, b]);
        if a == 255 {
            argb
        } else {
            unsafe { (api.sk_color_premultiply)(argb) }
        }
    };
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            pixels.push(premultiply(*image.get_pixel(x, y)));
        }
    }
    let info = ImageInfo {
        color_space: null_mut(),
        width: i32::try_from(width).ok()?,
        height: i32::try_from(height).ok()?,
        color_type: BGRA_8888,
        alpha_type: PREMULTIPLIED,
    };
    // SAFETY: the canvas and the bitmap borrow the buffer, which stays at a
    // fixed address until both handles have been dropped. No Rust references
    // into the buffer are used during drawing.
    unsafe {
        let bitmap = Owned::new((api.sk_bitmap_new)(), api.sk_bitmap_destructor)?;
        if !(api.sk_bitmap_install_pixels)(
            bitmap.raw(),
            &info,
            pixels.as_mut_ptr(),
            width * 4,
            null_mut(),
            null_mut(),
        ) {
            return None;
        }
        let canvas = Owned::new(
            (api.sk_canvas_new_from_bitmap)(bitmap.raw()),
            api.sk_canvas_destroy,
        )?;
        (api.sk_canvas_translate)(canvas.raw(), -(area.left as f32), -(area.top as f32));
        paint(canvas.raw());
    }
    for (i, value) in pixels.into_iter().enumerate() {
        let x = area.left + (i % width) as u32;
        let y = area.top + (i / width) as u32;
        let pixel = image.get_pixel_mut(x, y);
        if value != premultiply(*pixel) {
            let [a, r, g, b] = if value >> 24 == 255 {
                value
            } else {
                unsafe { (api.sk_color_unpremultiply)(value) }
            }
            .to_be_bytes();
            *pixel = Rgba([r, g, b, a]);
        }
    }
    Some(())
}
