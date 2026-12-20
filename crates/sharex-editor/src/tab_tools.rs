//! Pixel operations for the TRANINC editor, independent of GPUI.
use image::Pixel;
use image::{Rgba, RgbaImage, imageops};
use sharex_render::{
    CombineDecoration, draw_combine_decoration,
    text::{TextSpec, engine},
};
use sharex_theme::Rgba8;
use std::borrow::Cow;
pub const LIMIT: u64 = 120_000_000;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Paper {
    #[default]
    White,
    Gray,
    Dark,
    Transparent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Combine,
    Highlight,
    Overlay,
    Difference,
    Pair,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub mode: Mode,
    pub resize: bool,
    pub shadow: bool,
    pub spacing: u32,
    pub padding: u32,
    pub numbers: bool,
    pub captions: bool,
    pub vertical: bool,
    pub paper: Paper,
    pub offset: (i64, i64),
    pub min_area: u32,
    pub antialias: bool,
    pub fade: bool,
    pub align: bool,
    pub boxes: bool,
    pub tolerance: u8,
    pub opacity: u8,
    pub pair_titles: [&'static str; 2],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Combine,
            resize: false,
            shadow: false,
            spacing: 20,
            padding: 20,
            numbers: false,
            captions: false,
            vertical: false,
            paper: Paper::White,
            offset: (0, 0),
            min_area: 4,
            antialias: false,
            fade: true,
            align: false,
            boxes: true,
            tolerance: 10,
            opacity: 50,
            pair_titles: ["Expected", "Actual"],
        }
    }
}

fn checked(w: u64, h: u64) -> Result<(u32, u32), &'static str> {
    if w == 0 || h == 0 || w.saturating_mul(h) > LIMIT {
        Err("Output exceeds the 120 megapixel limit.")
    } else {
        Ok((w as u32, h as u32))
    }
}
#[cfg(test)]
pub fn render(
    images: &[impl std::borrow::Borrow<RgbaImage>],
    o: Options,
    titles: &[String],
) -> Result<(RgbaImage, String), &'static str> {
    render_with_regions(images, o, titles, &mut Comparison::default())
}

#[derive(Default)]
pub struct Comparison {
    pub centers: Vec<(u32, u32)>,
    pub regions: usize,
    pub changed: u64,
    pub compared: u64,
    pub offset: (i64, i64),
    pub sizes: [(u32, u32); 2],
    pub scaled: bool,
}

pub fn render_with_regions(
    images: &[impl std::borrow::Borrow<RgbaImage>],
    o: Options,
    titles: &[String],
    stats: &mut Comparison,
) -> Result<(RgbaImage, String), &'static str> {
    *stats = Comparison::default();
    let images: Vec<&RgbaImage> = images.iter().map(std::borrow::Borrow::borrow).collect();
    let min_images = if o.mode == Mode::Combine { 1 } else { 2 };
    if images.len() < min_images || images.iter().any(|im| im.width() == 0 || im.height() == 0) {
        return Err(if o.mode == Mode::Combine {
            "Add at least one image."
        } else {
            "Select at least two valid images."
        });
    }
    let match_width = o.vertical || o.mode != Mode::Combine;
    let cross = |im: &RgbaImage| if match_width { im.width() } else { im.height() };
    let size = images.iter().copied().map(cross).min().unwrap();
    let mut frames: Vec<Cow<'_, RgbaImage>> = images
        .iter()
        .map(|&im| {
            if !o.resize || cross(im) == size {
                return Cow::Borrowed(im);
            }
            let scale = size as f64 / cross(im) as f64;
            let scaled = |n: u32| ((n as f64 * scale).round_ties_even() as u32).max(1);
            let (width, height) = (scaled(im.width()), scaled(im.height()));
            Cow::Owned(if o.mode != Mode::Combine {
                compare_resize(im, width, height)
            } else if im.width() % width == 0
                && im.height() % height == 0
                && (im.width() / width).is_power_of_two()
                && im.width() / width == im.height() / height
                && im.pixels().all(|p| p[3] == 255)
            {
                // An exact mip level averages each source block without any
                // contribution from the pixels on the other side of an edge.
                imageops::thumbnail(im, width, height)
            } else {
                imageops::resize(im, width, height, imageops::FilterType::Triangle)
            })
        })
        .collect();
    if o.mode == Mode::Combine {
        return combine(&frames, o, titles);
    }
    if frames.len() != 2 {
        return Err("Select exactly two images.");
    }
    for frame in &mut frames {
        if frame.pixels().any(|p| p[3] != 255) {
            for pixel in frame.to_mut().pixels_mut() {
                let mut white = Rgba([255; 4]);
                white.blend(pixel);
                *pixel = white;
            }
        }
    }
    stats.scaled = o.resize && images[0].width() != images[1].width();
    compare(&frames[0], &frames[1], o, stats)
}

// ImageDiff.ScaleToWidth uses Mitchell-Netravali (B=C=1/3) at pixel centers.
// Its four samples per axis are independent of the downscale ratio.
fn compare_resize(im: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    fn taps(i: u32, src: u32, dst: u32) -> [(u32, f32); 4] {
        let pos = (i as f64 + 0.5) * src as f64 / dst as f64 - 0.5;
        let base = pos.floor() as i64;
        std::array::from_fn(|k| {
            let at = base + k as i64 - 1;
            let d = (pos - at as f64).abs();
            let weight = if d < 1. {
                (16. + d * d * (21. * d - 36.)) / 18.
            } else {
                (32. + d * (-60. + d * (36. - 7. * d))) / 18.
            };
            (at.clamp(0, src as i64 - 1) as u32, weight as f32)
        })
    }
    let columns: Vec<_> = (0..width.min(65536))
        .map(|x| taps(x, im.width(), width))
        .collect();
    let mut out = RgbaImage::new(width, height);
    for (y, row) in out.rows_mut().enumerate() {
        let ys = taps(y as u32, im.height(), height);
        for (x, dst) in row.enumerate() {
            let xs = columns
                .get(x)
                .copied()
                .unwrap_or_else(|| taps(x as u32, im.width(), width));
            let mut rgb = [0f32; 3];
            for (j, wy) in ys {
                for (i, wx) in xs {
                    let src = im.get_pixel(i, j);
                    for k in 0..3 {
                        let value = if src[3] == 255 {
                            src[k]
                        } else {
                            255 - (((255 - src[k]) as u16 * src[3] as u16 + 127) / 255) as u8
                        };
                        rgb[k] += value as f32 * (wx * wy);
                    }
                }
            }
            *dst = Rgba([
                rgb[0].round() as u8,
                rgb[1].round() as u8,
                rgb[2].round() as u8,
                255,
            ]);
        }
    }
    out
}

fn combine(
    frames: &[Cow<'_, RgbaImage>],
    o: Options,
    titles: &[String],
) -> Result<(RgbaImage, String), &'static str> {
    let margin = o.padding.min(500) + if o.shadow { 20 } else { 0 };
    let gap = o.spacing.min(500);
    let mut width = 0u64;
    let mut height = 0u64;
    let largest = frames
        .iter()
        .map(|im| im.width().max(im.height()))
        .max()
        .unwrap();
    let font = (largest as f32 * 0.022).clamp(16., 56.);
    let heading = if o.captions {
        (font * 1.8).ceil() as u32
    } else {
        0
    };
    for im in frames {
        let (w, h) = (im.width() as u64, im.height() as u64 + heading as u64);
        if o.vertical {
            width = width.max(w);
            height += h
        } else {
            width += w;
            height = height.max(h)
        }
    }
    let gaps = gap as u64 * (frames.len() - 1) as u64;
    if o.vertical {
        height += gaps
    } else {
        width += gaps
    }
    let (w, h) = checked(width + 2 * margin as u64, height + 2 * margin as u64)?;
    let bg = match o.paper {
        Paper::White => [255; 4],
        Paper::Gray => [243, 243, 243, 255],
        Paper::Dark => [30, 30, 30, 255],
        Paper::Transparent => [0; 4],
    };
    let mut out = RgbaImage::from_pixel(w, h, Rgba(bg));
    let mut cursor = margin;
    for (i, im) in frames.iter().enumerate() {
        let (x, y) = if o.vertical {
            ((w - im.width()) / 2, cursor + heading)
        } else {
            (cursor, margin + heading)
        };
        cursor += gap
            + if o.vertical {
                im.height() + heading
            } else {
                im.width()
            };
        if heading > 0
            && let Some(title) = titles.get(i)
        {
            let ink = if o.paper == Paper::Dark {
                0xf0f0f0
            } else {
                0x202020
            };
            let center_x = if o.vertical {
                w / 2
            } else {
                x + im.width() / 2
            };
            if !draw_combine_decoration(
                &mut out,
                CombineDecoration::Caption {
                    text: title,
                    center_x,
                    top: y - heading,
                    height: heading,
                    column_width: im.width(),
                    size: font,
                    argb: 0xff00_0000 | ink,
                },
            ) {
                caption(
                    &mut out,
                    title,
                    (center_x - im.width() / 2, y - heading, im.width(), heading),
                    font,
                    Rgba8::rgb(ink),
                );
            }
        }
        if o.shadow {
            shadow(&mut out, x, y, im.width(), im.height());
        }
        imageops::overlay(&mut out, &**im, x.into(), y.into());
        if o.numbers
            && !draw_combine_decoration(
                &mut out,
                CombineDecoration::Number {
                    number: i + 1,
                    image_x: x,
                    image_y: y,
                    title_size: font,
                },
            )
        {
            let r = (font * 0.75).clamp(12., 40.);
            let (cx, cy) = (x as f32 + r * 1.4, y as f32 + r * 1.4);
            let line = (r * 0.12).max(2.);
            let side = (r * 2.).ceil() as u32;
            let left = (cx - r).round() as u32;
            let top = (cy - r).round() as u32;
            for j in top.saturating_sub(4)..(top + side + 4).min(h) {
                for k in left.saturating_sub(4)..(left + side + 4).min(w) {
                    let d = (k as f32 + 0.5 - cx).hypot(j as f32 + 0.5 - cy) - r;
                    let p = out.get_pixel_mut(k, j);
                    let alpha = |a: f32| (255. * a.clamp(0., 1.)) as u8;
                    p.blend(&Rgba([229, 57, 53, alpha(0.5 - d)]));
                    p.blend(&Rgba([255, 255, 255, alpha(line / 2. + 0.5 - d.abs())]));
                }
            }
            caption(
                &mut out,
                &(i + 1).to_string(),
                (left, top, side, side),
                r * 1.1,
                Rgba8::WHITE,
            );
        }
    }
    Ok((out, format!("Combined · {}", frames.len())))
}

// Rasterize just the caption, keeping the full-size document in straight RGBA.
fn caption(
    out: &mut RgbaImage,
    title: &str,
    (x, y, w, h): (u32, u32, u32, u32),
    size: f32,
    color: Rgba8,
) {
    if title.trim().is_empty() {
        return;
    }
    let Some(pix) = sharex_render::caption_mask(title, size, w, h)
        .or_else(|| portable_caption(title, w, h, size, color))
    else {
        return;
    };
    let span = pix.width();
    let start = x + (w - span) / 2;
    for (i, p) in pix.pixels().iter().enumerate() {
        if p.alpha() > 0
            && let Some(dst) =
                out.get_pixel_mut_checked(start + i as u32 % span, y + i as u32 / span)
        {
            dst.blend(&Rgba([color.r, color.g, color.b, p.alpha()]));
        }
    }
}

fn portable_caption(
    title: &str,
    w: u32,
    h: u32,
    size: f32,
    color: Rgba8,
) -> Option<tiny_skia::Pixmap> {
    let mut spec = TextSpec {
        text: title,
        family: "Segoe UI",
        size,
        bold: true,
        italic: false,
    };
    let mut text = engine().lock().unwrap_or_else(|e| e.into_inner());
    let width = text.measure(&spec).0;
    let available = w.saturating_sub(8).max(1) as f32;
    if width > available {
        spec.size = (size * available / width).max(8.);
    }
    let (tw, th) = text.measure(&spec);
    let span = w.min(tw.ceil() as u32 + 6);
    let mut pix = tiny_skia::Pixmap::new(span, h)?;
    text.draw(
        &mut pix,
        &spec,
        color,
        (span as f32 - tw) / 2.,
        // The text engine truncates its line baseline. Compensate so the
        // ink aligns with the vertically centered TRANINC title and badge.
        (h as f32 - th) / 2. + 1.,
        1.,
    );
    Some(pix)
}

// Skia's blurred rectangle profile for sigma 5 is the integral of three
// 10 px box filters. Quantize the two axes before applying paint opacity.
fn shadow(out: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
    let cdf: [u32; 30] = std::array::from_fn(|i| {
        let d = (i as f64 + 0.5) / 10.;
        let f = d.powi(3) - 3. * (d - 1.).max(0.).powi(3) + 3. * (d - 2.).max(0.).powi(3);
        (255. * f / 6.).ceil() as u32
    });
    let coverage = |i: i64, len: u32| {
        let edge = i.min(len as i64 - 1 - i);
        let near = cdf[(edge + 15).clamp(0, 29) as usize];
        if edge + 15 < len as i64 {
            near
        } else {
            near.saturating_sub(cdf[(edge + 15 - len as i64) as usize])
        }
    };
    for j in y - 11..y + h + 19 {
        let weight = coverage(j as i64 - y as i64 - 4, h);
        for i in x - 11..x + w + 19 {
            let mask = (weight * coverage(i as i64 - x as i64 - 4, w) + 127) / 255;
            let alpha = ((mask + 1) * 110 >> 8) as u8;
            if alpha == 0 {
                continue;
            }
            let pixel = out.get_pixel_mut(i, j);
            if pixel[3] == 255 {
                for channel in &mut pixel.0[..3] {
                    *channel = ((*channel as u16 * (256 - alpha as u16)) >> 8) as u8;
                }
            } else {
                pixel.blend(&Rgba([0, 0, 0, alpha]));
            }
        }
    }
}

fn luma(p: &Rgba<u8>) -> u32 {
    (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8
}
fn near(a: &Rgba<u8>, b: &Rgba<u8>, t: u8) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= t)
}
fn neighbor(im: &RgbaImage, x: u32, y: u32, p: &Rgba<u8>, t: u8) -> bool {
    (y.saturating_sub(1)..=(y + 1).min(im.height() - 1)).any(|j| {
        (x.saturating_sub(1)..=(x + 1).min(im.width() - 1)).any(|i| near(im.get_pixel(i, j), p, t))
    })
}

fn compare(
    a: &RgbaImage,
    b: &RgbaImage,
    o: Options,
    stats: &mut Comparison,
) -> Result<(RgbaImage, String), &'static str> {
    let (dx, dy) = if o.align { align(a, b) } else { o.offset };
    stats.sizes = [a.dimensions(), b.dimensions()];
    stats.offset = (dx, dy);
    if dx >= a.width() as i64
        || dy >= a.height() as i64
        || dx <= -(b.width() as i64)
        || dy <= -(b.height() as i64)
    {
        return Err("No overlap. Reset or auto align.");
    }
    let left = dx.min(0);
    let top = dy.min(0);
    let (w, h) = checked(
        (i64::from(a.width()).max(i64::from(b.width()) + dx) - left) as u64,
        (i64::from(a.height()).max(i64::from(b.height()) + dy) - top) as u64,
    )?;
    let mut changed = 0u64;
    let mut compared = 0u64;
    let cols = w.div_ceil(8);
    let mut cells = vec![Cell::default(); (cols * h.div_ceil(8)) as usize];
    let mut render_pixel = |i: u32, j: u32| {
        let x = i as i64 + left;
        let y = j as i64 + top;
        let first = a.get_pixel_checked(x as u32, y as u32);
        let second = b.get_pixel_checked((x - dx) as u32, (y - dy) as u32);
        let mut differs = false;
        if let (Some(p), Some(q)) = (first, second) {
            compared += 1;
            differs = !(near(p, q, o.tolerance)
                || (o.antialias
                    && neighbor(a, x as u32, y as u32, q, o.tolerance)
                    && neighbor(b, (x - dx) as u32, (y - dy) as u32, p, o.tolerance)));
            if differs {
                changed += 1;
                if let Some(cell) = cells.get_mut(((j / 8) * cols + i / 8) as usize) {
                    cell.add(i, j);
                }
            }
        }
        if o.mode == Mode::Pair {
            return Rgba([0; 4]);
        }
        let blank = if o.mode == Mode::Difference {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([255; 4])
        };
        let p = first.unwrap_or(&blank);
        let q = second.unwrap_or(p);
        let rgb = |f: &dyn Fn(usize) -> u8| Rgba([f(0), f(1), f(2), 255]);
        match o.mode {
            Mode::Overlay => rgb(&|k| {
                ((p[k] as u16 * (100 - o.opacity as u16) + q[k] as u16 * o.opacity as u16) / 100)
                    as u8
            }),
            Mode::Difference => rgb(&|k| p[k].abs_diff(second.unwrap_or(&blank)[k])),
            _ if differs => {
                let l = luma(q);
                let g = (l * 170 / 255) as u8;
                Rgba([(150 + l * 105 / 255) as u8, g, g, 255])
            }
            _ if o.fade => rgb(&|k| 255 - ((255 - q[k]) as u16 * 30 / 100) as u8),
            _ => *q,
        }
    };
    if o.mode == Mode::Pair {
        // Regions are measured in the union of both images. Translate each one
        // separately before drawing the two original-size images side by side.
        for y in 0..h {
            for x in 0..w {
                render_pixel(x, y);
            }
        }
        let mut expected = a.clone();
        let mut actual = b.clone();
        regions(&mut cells, cols as usize, o.min_area, |bounds| {
            stats.regions += 1;
            draw_box(&mut expected, bounds, (-left, -top));
            draw_box(&mut actual, bounds, (dx - left, dy - top));
        });
        stats.changed = changed;
        stats.compared = compared;
        let titles = o.pair_titles.map(str::to_owned);
        let (image, _) = combine(
            &[Cow::Owned(expected), Cow::Owned(actual)],
            Options {
                captions: true,
                ..Default::default()
            },
            &titles,
        )?;
        return Ok((
            image,
            format!("Pair · {changed} / {compared} px · ({dx}, {dy})"),
        ));
    }
    let mut result = RgbaImage::from_fn(w, h, render_pixel);
    stats.changed = changed;
    stats.compared = compared;
    regions(
        &mut cells,
        cols as usize,
        o.min_area,
        |bounds @ (l, t, r, b)| {
            stats.regions += 1;
            stats.centers.push(((l + r) / 2, (t + b) / 2));
            if o.boxes {
                draw_box(&mut result, bounds, (0, 0));
            }
        },
    );
    Ok((
        result,
        format!("{:?} · {changed} / {compared} px · ({dx}, {dy})", o.mode),
    ))
}

// Each occupied 8x8 cell keeps tight pixel bounds, so grouping needs no full-size mask.
#[derive(Copy, Clone, Default)]
struct Cell {
    count: u8,
    left: u8,
    right: u8,
    top: u8,
    bottom: u8,
}
impl Cell {
    fn add(&mut self, x: u32, y: u32) {
        let (x, y) = ((x % 8) as u8, (y % 8) as u8);
        if self.count == 0 {
            self.left = x;
            self.top = y;
        }
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
        self.count += 1;
    }
}
fn regions(
    cells: &mut [Cell],
    cols: usize,
    min_area: u32,
    mut visit: impl FnMut((u32, u32, u32, u32)),
) {
    let rows = cells.len() / cols;
    let mut stack = vec![];
    for start in 0..cells.len() {
        if cells[start].count == 0 {
            continue;
        }
        let (mut l, mut t, mut r, mut b) = (u32::MAX, u32::MAX, 0, 0);
        let mut count = 0;
        stack.push((start, std::mem::take(&mut cells[start])));
        while let Some((i, c)) = stack.pop() {
            let (x, y) = (i % cols, i / cols);
            count += c.count as u32;
            l = l.min(x as u32 * 8 + c.left as u32);
            r = r.max(x as u32 * 8 + c.right as u32);
            t = t.min(y as u32 * 8 + c.top as u32);
            b = b.max(y as u32 * 8 + c.bottom as u32);
            for j in y.saturating_sub(2)..=(y + 2).min(rows - 1) {
                for k in x.saturating_sub(2)..=(x + 2).min(cols - 1) {
                    let id = j * cols + k;
                    if cells[id].count != 0 {
                        stack.push((id, std::mem::take(&mut cells[id])));
                    }
                }
            }
        }
        if count < min_area {
            continue;
        }
        visit((l, t, r, b));
    }
}
fn draw_box(image: &mut RgbaImage, (l, t, r, b): (u32, u32, u32, u32), origin: (i64, i64)) {
    let thickness = (image.width().min(image.height()) as f32 / 400.).max(2.);
    let outer = (thickness * 2.5).round() as i64;
    let line = thickness.round() as i64;
    let (x0, y0, x1, y1) = (
        l as i64 - outer - origin.0,
        t as i64 - outer - origin.1,
        r as i64 + outer + 1 - origin.0,
        b as i64 + outer + 1 - origin.1,
    );
    let red = Rgba([255, 30, 30, 255]);
    for y in y0.max(0)..y1.min(image.height() as i64) {
        let mut draw = |start: i64, end: i64| {
            for x in start.max(0)..end.min(image.width() as i64) {
                image.put_pixel(x as u32, y as u32, red);
            }
        };
        if y < y0 + line || y >= y1 - line {
            draw(x0, x1)
        } else {
            draw(x0, x0 + line);
            draw(x1 - line, x1);
        }
    }
}

fn grayscale(im: &RgbaImage, factor: i64) -> (i64, i64, Vec<u8>) {
    let (w, h) = (im.width() as i64 / factor, im.height() as i64 / factor);
    let mut gray = Vec::with_capacity((w * h) as usize);
    for j in 0..h {
        for i in 0..w {
            let mut sum = 0;
            for y in j * factor..(j + 1) * factor {
                for x in i * factor..(i + 1) * factor {
                    sum += luma(&im[(x as u32, y as u32)]);
                }
            }
            gray.push((sum / (factor * factor) as u32) as u8);
        }
    }
    (w, h, gray)
}
fn align(a: &RgbaImage, b: &RgbaImage) -> (i64, i64) {
    let smallest = a.width().min(a.height()).min(b.width()).min(b.height()) as i64;
    let shift = (smallest / 6).clamp(16, 200);
    let mut factor = 1;
    while factor < 16 && shift / factor > 12 && smallest / (factor * 2) >= 40 {
        factor *= 2;
    }
    let mut range = (shift + factor - 1) / factor;
    let mut best = (0i64, 0i64);
    while factor > 0 {
        let (w, h, p) = grayscale(a, factor);
        let (bw, bh, q) = grayscale(b, factor);
        let step = (((w * h) as f64 / 200_000.).sqrt() as usize).max(1);
        let (cx, cy) = (best.0 / factor, best.1 / factor);
        let mut score = (f64::INFINITY, i64::MAX);
        for dy in cy - range..=cy + range {
            for dx in cx - range..=cx + range {
                let (l, t, r, b) = (dx.max(0), dy.max(0), w.min(dx + bw), h.min(dy + bh));
                if l >= r || t >= b || (r - l) * (b - t) * 3 < (w * h).min(bw * bh) {
                    continue;
                }
                let (mut sum, mut n) = (0u64, 0u64);
                for y in (t..b).step_by(step) {
                    for x in (l..r).step_by(step) {
                        sum += p[(y * w + x) as usize]
                            .abs_diff(q[((y - dy) * bw + x - dx) as usize])
                            as u64;
                        n += 1;
                    }
                }
                let candidate = (sum as f64 / n as f64, dx.abs() + dy.abs());
                if candidate < score {
                    score = candidate;
                    best = (dx * factor, dy * factor);
                }
            }
        }
        range = 2;
        factor /= 2;
    }
    best
}

#[cfg(test)]
mod reference;

#[cfg(test)]
mod tests {
    fn render(images: &[RgbaImage], o: Options) -> Result<(RgbaImage, String), &'static str> {
        super::render(images, o, &[])
    }
    use super::*;
    fn solid(w: u32, h: u32, v: u8) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([v, v, v, 255]))
    }
    #[test]
    fn ordering_and_equal_size() {
        let images = [solid(6, 4, 10), solid(3, 2, 80)];
        let mut o = Options {
            spacing: 0,
            padding: 0,
            resize: true,
            ..Default::default()
        };
        let (out, _) = render(&images, o).unwrap();
        assert_eq!(out.dimensions(), (6, 2));
        assert_eq!(out[(0, 0)][0], 10);
        assert_eq!(out[(3, 0)][0], 80);
        o.vertical = true;
        let (out, _) = render(&images, o).unwrap();
        assert_eq!(out.dimensions(), (3, 4));
        o.shadow = true;
        assert_eq!(render(&images, o).unwrap().0.dimensions(), (43, 44));
    }
    #[test]
    fn diff_overlay_and_tolerance() {
        let images = [solid(5, 5, 30), solid(4, 5, 54)];
        let mut o = Options {
            mode: Mode::Highlight,
            fade: false,
            tolerance: 24,
            ..Default::default()
        };
        let (out, _) = render(&images, o).unwrap();
        assert_eq!(out[(0, 0)][0], 54);
        assert_eq!(out[(4, 0)][0], 30);
        o.mode = Mode::Overlay;
        assert_eq!(render(&images, o).unwrap().0[(0, 0)][0], 42);
        o.mode = Mode::Difference;
        assert_eq!(render(&images, o).unwrap().0[(0, 0)][0], 24);
        assert!(checked(u64::MAX, 2).is_err());
    }
    #[test]
    fn highlight_boxes_group_changes_without_boxing_isolated_noise() {
        let mut actual = solid(72, 48, 0);
        imageops::replace(&mut actual, &solid(5, 5, 100), 16, 16);
        actual.put_pixel(56, 16, Rgba([100, 100, 100, 255]));
        let (out, _) = render(
            &[solid(72, 48, 0), actual],
            Options {
                mode: Mode::Highlight,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out[(12, 12)], Rgba([255, 30, 30, 255]));
        assert_eq!(out[(53, 13)][0], 179);
    }
    #[test]
    fn aligns_translated_content() {
        let mut a = solid(54, 48, 255);
        imageops::replace(&mut a, &solid(20, 18, 30), 15, 10);
        let mut b = solid(54, 48, 255);
        imageops::replace(&mut b, &a, 5, 3);
        assert_eq!(align(&a, &b), (-5, -3));
        assert_eq!(align(&a, &a), (0, 0));
    }

    #[test]
    fn navigation_follows_filtered_regions_without_visible_boxes() {
        let a = solid(800, 400, 255);
        let mut b = a.clone();
        imageops::replace(&mut b, &solid(11, 9, 0), 500, 40);
        imageops::replace(&mut b, &solid(9, 7, 0), 10, 310);
        b.put_pixel(370, 90, Rgba([0, 0, 0, 255]));
        let mut stats = Comparison::default();
        super::render_with_regions(
            &[a, b],
            Options {
                mode: Mode::Difference,
                boxes: false,
                ..Default::default()
            },
            &[],
            &mut stats,
        )
        .unwrap();
        assert_eq!(stats.centers, [(505, 44), (14, 313)]);
        assert_eq!(
            (stats.changed, stats.compared, stats.regions),
            (163, 320000, 2)
        );
    }

    #[test]
    fn boxed_pair_offsets_each_original_before_composing() {
        let a = solid(70, 60, 200);
        let mut b = solid(70, 60, 200);
        imageops::replace(&mut b, &solid(8, 8, 0), 15, 20);
        let o = Options {
            mode: Mode::Pair,
            offset: (5, -3),
            boxes: false,
            ..Default::default()
        };
        let (result, label) = render(&[a, b], o).unwrap();
        assert!(label.contains("64 /"));
        assert_eq!(result.dimensions(), (200, 129));
        let red = Rgba([255, 30, 30, 255]);
        assert_eq!(result[(20 + 20 - 5, 49 + 17 - 5)], red);
        assert_eq!(result[(110 + 15 - 5, 49 + 20 - 5)], red);
    }
    #[test]
    fn captions_shadow_badges_and_transparency() {
        let imgs = [solid(200, 80, 255), solid(140, 60, 245)];
        let mut o = Options {
            captions: true,
            numbers: true,
            paper: Paper::Transparent,
            shadow: true,
            ..Default::default()
        };
        let (im, _) = super::render(&imgs, o, &["Expected".into(), "Actual".into()]).unwrap();
        assert_eq!(im.dimensions(), (440, 189));
        assert_eq!(im[(0, 0)][3], 0);
        assert!((40..69).any(|y| (40..240).any(|x| im[(x, y)][3] > 200)));
        assert_eq!(im[(49, 86)], Rgba([229, 57, 53, 255]));
        assert!(im[(110, 152)][3] > 0);
        o.vertical = true;
        assert_eq!(render(&imgs, o).unwrap().0.dimensions(), (280, 298));
    }
    #[test]
    fn alpha_and_nonoverlap_are_not_differences() {
        let imgs = [solid(30, 30, 255), RgbaImage::new(10, 10)];
        let opts = Options {
            offset: (-4, 5),
            mode: Mode::Highlight,
            ..Default::default()
        };
        let (out, label) = render(&imgs, opts).unwrap();
        assert_eq!(out.dimensions(), (34, 30));
        assert!(label.contains("0 / 60 px"));
        assert_eq!(
            render(
                &imgs,
                Options {
                    offset: (-10, 0),
                    ..opts
                }
            )
            .unwrap_err(),
            "No overlap. Reset or auto align."
        );
        assert!(out.pixels().all(|p| *p == Rgba([255; 4])));
    }
    #[test]
    fn ignore_one_pixel_shifts_only_when_both_have_a_match() {
        let mut a = solid(40, 40, 255);
        let mut b = a.clone();
        imageops::replace(&mut a, &solid(6, 6, 0), 10, 10);
        imageops::replace(&mut b, &solid(6, 6, 0), 11, 10);
        b.put_pixel(37, 37, Rgba([0, 0, 0, 255]));
        let o = Options {
            mode: Mode::Highlight,
            antialias: true,
            ..Default::default()
        };
        assert!(render(&[a, b], o).unwrap().1.contains("· 1 / 1600 px"));
    }
}
