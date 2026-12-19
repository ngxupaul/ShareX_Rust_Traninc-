//! TRANINC robust scrolling capture matching and stitching (`ScrollingCaptureStitcher.cs`).
//!
//! Handles sticky headers, floating chat/cookie buttons, fixed sidebars, independent-scrolling
//! side panels (e.g. PDF thumbnails), nested scrolling boxes inside full windows, animations /
//! blinking carets / clocks, blank PDF pages, late-reacting pages, scroll-method fallbacks, and
//! explicit early-stop reasons.

use crate::scrolling::{ScrollMethod, ScrollTarget, ScrollingOptions, ScrollingStatus};
use image::RgbaImage;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MAX_STRIPES: usize = 8;
const MAX_BLOCKS: usize = 6;

const SETTLE_INTERVAL_MS: u64 = 100;
const SETTLE_ATTEMPTS: usize = 10;
const RETRY_DELAY_MS: u64 = 500;
const NO_MOVEMENT_RETRY_DELAY_MS: u64 = 150;
const NO_MOVEMENT_LOOKS: usize = 4;
const MAX_BLANK_STRETCH: f64 = 3.5;
const MAX_RESULT_HEIGHT: usize = 65_000;
const MAX_RESULT_PIXELS: u64 = 100_000_000;

/// Result of comparing a new viewport frame against the previous one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollMatchKind {
    First,
    Moved,
    Guessed,
    NoMovement,
    Failed,
}

/// Why a scrolling capture loop ended (`ScrollingCaptureEndReason`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollingEndReason {
    #[default]
    EndOfPage,
    UserStopped,
    DidNotLineUp,
    HeightLimit,
    CaptureFailed,
}

impl ScrollingEndReason {
    /// Human-readable note when the capture ended early for a reason other than end-of-page or
    /// user stop (`ScrollingCaptureManager.EndNote`).
    pub fn note(self, vietnamese: bool) -> Option<&'static str> {
        match self {
            Self::DidNotLineUp => Some(if vietnamese {
                "Chụp cuộn dừng sớm: hai lần liên tiếp ảnh không khớp với phần đã chụp (nội dung trang thay đổi khi cuộn). Ảnh chỉ gồm phần đã ghép được."
            } else {
                "The scrolling capture stopped early: two looks in a row did not line up with what was captured (the page changed while scrolling). The picture holds what was stitched so far."
            }),
            Self::HeightLimit => Some(if vietnamese {
                "Chụp cuộn dừng vì ảnh đã đạt giới hạn kích thước. Ảnh chỉ gồm phần đã chụp, hãy chụp phần còn lại riêng."
            } else {
                "The scrolling capture stopped because the picture reached the size limit. It holds what was captured, capture the rest separately."
            }),
            Self::CaptureFailed => Some(if vietnamese {
                "Chụp cuộn dừng vì không chụp được màn hình. Ảnh chỉ gồm phần đã ghép được."
            } else {
                "The scrolling capture stopped because the screen could not be captured. The picture holds what was stitched so far."
            }),
            Self::EndOfPage | Self::UserStopped => None,
        }
    }
}

/// Outcome of a TRANINC scrolling capture run.
pub struct ScrollingOutcome {
    pub status: ScrollingStatus,
    pub end_reason: ScrollingEndReason,
    pub image: Option<RgbaImage>,
}

/// Match geometry between two consecutive frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScrollMatch {
    pub kind: ScrollMatchKind,
    pub offset: usize,
    pub header_rows: usize,
    pub bottom_rows: usize,
    pub floating_tops: Option<Vec<usize>>,
}

impl ScrollMatch {
    fn simple(kind: ScrollMatchKind) -> Self {
        Self {
            kind,
            offset: 0,
            header_rows: 0,
            bottom_rows: 0,
            floating_tops: None,
        }
    }
}

#[inline]
fn luma(px: &[u8]) -> i32 {
    (px[0] as i32 * 77 + px[1] as i32 * 150 + px[2] as i32 * 29) >> 8
}

#[inline]
fn near_pixel(a: &[u8], b: &[u8]) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= 6
        && (a[1] as i32 - b[1] as i32).abs() <= 6
        && (a[2] as i32 - b[2] as i32).abs() <= 6
}

/// One captured viewport split into vertical stripes and luma blocks so fixed sidebars,
/// floating buttons, and animations only affect the cells they cover.
pub struct ScrollingCaptureFrame {
    pub bitmap: RgbaImage,
    pub width: usize,
    pub height: usize,
    pub stripes: usize,
    blocks: usize,
    stripe_starts: Vec<usize>,
    tolerances: Vec<i32>,
    sums: Vec<i32>,
    textures: Vec<i32>,
    block_textures: Vec<i32>,
    block_detail: Vec<bool>,
    informative: Vec<bool>,
    unstable: Option<Vec<bool>>,
}

impl ScrollingCaptureFrame {
    pub fn new(bitmap: RgbaImage) -> Self {
        let width = bitmap.width() as usize;
        let height = bitmap.height() as usize;

        let left = 8.min(width / 16);
        let right = width.saturating_sub(24.max(width / 40).min(width / 8));
        let band_width = right.saturating_sub(left).max(1);
        let stripes = (band_width / 48).clamp(1, MAX_STRIPES);
        let blocks = (band_width / stripes / 8).clamp(1, MAX_BLOCKS);
        let block_count = stripes * blocks;

        let mut starts = vec![0usize; block_count + 1];
        for (i, slot) in starts.iter_mut().enumerate() {
            *slot = width.min(left + (band_width as u64 * i as u64 / block_count as u64) as usize);
        }

        let mut stripe_starts = vec![0usize; stripes + 1];
        for s in 0..=stripes {
            stripe_starts[s] = starts[s * blocks];
        }

        let mut tolerances = vec![0i32; block_count];
        for i in 0..block_count {
            tolerances[i] = (starts[i + 1].saturating_sub(starts[i]) as i32) * 2 + 24;
        }

        let mut sums = vec![0i32; height * block_count];
        let mut textures = vec![0i32; height * stripes];
        let mut block_textures = vec![0i32; height * block_count];
        let mut block_detail = vec![false; height * block_count];
        let mut informative = vec![false; height * stripes];

        let raw = bitmap.as_raw();
        let stride = width * 4;
        for y in 0..height {
            let row = &raw[y * stride..(y + 1) * stride];
            for s in 0..stripes {
                let cell = y * stripes + s;
                let mut texture = 0i32;
                let mut min_avg = i32::MAX;
                let mut max_avg = i32::MIN;
                let start_x = starts[s * blocks];
                let mut previous = if start_x < width {
                    luma(&row[start_x * 4..start_x * 4 + 4])
                } else {
                    0
                };
                for b in 0..blocks {
                    let block = s * blocks + b;
                    let mut sum = 0i32;
                    let mut block_texture = 0i32;
                    for x in starts[block]..starts[block + 1] {
                        let l = luma(&row[x * 4..x * 4 + 4]);
                        sum += l;
                        block_texture += (l - previous).abs();
                        previous = l;
                    }
                    texture += block_texture;
                    sums[cell * blocks + b] = sum;
                    block_textures[cell * blocks + b] = block_texture;
                    let avg = sum / starts[block + 1].saturating_sub(starts[block]).max(1) as i32;
                    min_avg = min_avg.min(avg);
                    max_avg = max_avg.max(avg);
                }
                textures[cell] = texture;
                informative[cell] = texture >= 48 || max_avg - min_avg >= 6;
            }
        }

        let mut frame = Self {
            bitmap,
            width,
            height,
            stripes,
            blocks,
            stripe_starts,
            tolerances,
            sums,
            textures,
            block_textures,
            block_detail: Vec::new(),
            informative,
            unstable: None,
        };

        // Filter out purely vertical detail (sidebar borders, column dividers).
        let mut varies = vec![false; height * stripes];
        for y in 0..height {
            for s in 0..stripes {
                let cell = y * stripes + s;
                varies[cell] = frame.informative[cell]
                    && ((y > 0 && !frame.cell_equals(cell, &frame, cell - stripes, s))
                        || (y + 1 < height && !frame.cell_equals(cell, &frame, cell + stripes, s)));
            }
            for block in (y * block_count)..((y + 1) * block_count) {
                block_detail[block] = frame.block_textures[block] >= 16
                    && ((y > 0 && !frame.block_equals(block, &frame, block - block_count))
                        || (y + 1 < height
                            && !frame.block_equals(block, &frame, block + block_count)));
            }
        }
        frame.informative = varies;
        frame.block_detail = block_detail;
        frame
    }

    #[inline]
    pub fn stripe_start(&self, stripe: usize) -> usize {
        self.stripe_starts[stripe]
    }

    #[inline]
    pub fn is_informative(&self, cell: usize) -> bool {
        self.informative[cell]
    }

    #[inline]
    pub fn is_unstable(&self, cell: usize) -> bool {
        self.unstable.as_ref().is_some_and(|u| u[cell])
    }

    /// Marks cells that changed while the view stood still (animations, clocks, blinking carets).
    pub fn mark_unstable(&mut self, earlier: &ScrollingCaptureFrame) {
        if earlier.width != self.width || earlier.height != self.height {
            return;
        }
        let mut unstable = vec![false; self.informative.len()];
        for (cell, slot) in unstable.iter_mut().enumerate() {
            *slot = !self.cell_equals(cell, earlier, cell, cell % self.stripes);
        }
        self.unstable = Some(unstable);
    }

    #[inline]
    pub fn cell_equals(
        &self,
        cell: usize,
        other: &ScrollingCaptureFrame,
        other_cell: usize,
        stripe: usize,
    ) -> bool {
        let texture = self.textures[cell];
        let other_texture = other.textures[other_cell];
        if (texture - other_texture).abs() > 32 + (texture.max(other_texture) >> 3) {
            return false;
        }
        let offset = cell * self.blocks;
        let other_offset = other_cell * self.blocks;
        let tol_offset = stripe * self.blocks;
        for b in 0..self.blocks {
            if (self.sums[offset + b] - other.sums[other_offset + b]).abs()
                > self.tolerances[tol_offset + b]
            {
                return false;
            }
        }
        true
    }

    #[inline]
    pub fn block_equals(
        &self,
        block: usize,
        other: &ScrollingCaptureFrame,
        other_block: usize,
    ) -> bool {
        let texture = self.block_textures[block];
        let other_texture = other.block_textures[other_block];
        (self.sums[block] - other.sums[other_block]).abs()
            <= self.tolerances[block % self.tolerances.len()]
            && (texture - other_texture).abs() <= 8 + (texture.max(other_texture) >> 3)
    }

    #[inline]
    pub fn has_detail(&self, block: usize) -> bool {
        self.block_detail[block]
    }
}

struct Strip {
    rows: Vec<u8>,
    height: usize,
}

/// Stitches scrolled viewports incrementally as row strips and composes the final image once.
pub struct TranincStitcher {
    detect_bottom_edge: bool,
    strips: Vec<Strip>,
    previous: Option<ScrollingCaptureFrame>,
    previous_end: usize,
    committed_height: usize,
    last_offset: usize,
    last_floating_tops: Option<Vec<usize>>,
    width: usize,
    changed_columns: Option<Vec<bool>>,
    row_changes: Option<Vec<usize>>,
    first_header_rows: Option<usize>,
    first_end: Option<usize>,
    independent_rows: Option<Vec<usize>>,
    following_rows: Option<Vec<usize>>,
    first_view: Option<RgbaImage>,
    last_bottom: usize,
    assumed_rows: usize,
}

impl TranincStitcher {
    pub fn new(detect_bottom_edge: bool) -> Self {
        Self {
            detect_bottom_edge,
            strips: Vec::new(),
            previous: None,
            previous_end: 0,
            committed_height: 0,
            last_offset: 0,
            last_floating_tops: None,
            width: 0,
            changed_columns: None,
            row_changes: None,
            first_header_rows: None,
            first_end: None,
            independent_rows: None,
            following_rows: None,
            first_view: None,
            last_bottom: 0,
            assumed_rows: 0,
        }
    }

    pub fn height(&self) -> usize {
        self.committed_height
            + self
                .previous
                .as_ref()
                .map_or(0, |p| p.height.saturating_sub(self.previous_end))
    }

    pub fn last_offset(&self) -> usize {
        self.last_offset
    }

    /// Attempts to match and stitch `frame`. Returns `(match_result, rejected_frame)` where
    /// `rejected_frame` is `Some(frame)` if the frame did not stitch (so the caller can pass it to
    /// [`Self::add_assumed`] during a blank PDF stretch).
    pub fn add_frame(
        &mut self,
        frame: ScrollingCaptureFrame,
    ) -> (ScrollMatch, Option<ScrollingCaptureFrame>) {
        if self.previous.is_none() {
            self.width = frame.width;
            self.previous_end = 0;
            self.first_view = Some(frame.bitmap.clone());
            self.previous = Some(frame);
            return (ScrollMatch::simple(ScrollMatchKind::First), None);
        }

        let ignored_stripes = self.panel_stripes(&frame);
        let prev_ref = self.previous.as_ref().unwrap();
        let m = Self::compare(
            prev_ref,
            &frame,
            self.last_offset,
            self.last_floating_tops.as_deref(),
            false,
            ignored_stripes.as_deref(),
        );

        if m.kind != ScrollMatchKind::Moved && m.kind != ScrollMatchKind::Guessed {
            return (m, Some(frame));
        }

        let height = frame.height;
        let mut bottom = 50.max(height / 10).min(height / 3);
        if self.detect_bottom_edge {
            let floating_limit = (height / 3).max(240.min(height / 2 + height / 50));
            bottom = bottom.max(m.bottom_rows.min(floating_limit));
        }

        let header_edge = if m.header_rows > 0 { m.header_rows + 8 } else { 0 };
        let max_bottom = height.saturating_sub(header_edge).saturating_sub(m.offset);
        bottom = bottom.min(max_bottom);
        let end = height - bottom;

        let previous = self.previous.take().unwrap();
        if end >= self.previous_end {
            self.commit(&previous, self.previous_end, end - self.previous_end);
        } else {
            self.trim(self.previous_end - end);
        }

        self.mark_changed_columns(&previous, &frame);
        if m.kind == ScrollMatchKind::Moved {
            self.mark_independent_columns(&previous, &frame, m.offset, m.header_rows, bottom);
        }

        if self.first_end.is_none() {
            self.first_header_rows = Some(m.header_rows);
            self.first_end = Some(end);
        }

        self.previous = Some(frame);
        self.previous_end = end.saturating_sub(m.offset);
        self.last_offset = m.offset;
        self.last_bottom = bottom;
        self.last_floating_tops = m.floating_tops.clone();
        (m, None)
    }

    pub fn is_blank_where_it_scrolls(&self, frame: &ScrollingCaptureFrame) -> bool {
        let Some(following) = &self.following_rows else {
            return false;
        };
        if frame.width != self.width || frame.stripes == 0 {
            return false;
        }
        let stripes = frame.stripes;
        let mut average = vec![0.0f64; stripes];
        let mut best = 0.0f64;
        for s in 0..stripes {
            let first = frame.stripe_start(s);
            let end = frame.stripe_start(s + 1);
            let sum: usize = following[first..end].iter().sum();
            average[s] = sum as f64 / end.saturating_sub(first).max(1) as f64;
            best = best.max(average[s]);
        }
        if best <= 0.0 {
            return false;
        }
        let mut scrolling = 0usize;
        let mut informative = 0usize;
        for s in 0..stripes {
            if average[s] * 4.0 < best {
                continue;
            }
            scrolling += 1;
            for y in 0..frame.height {
                if frame.is_informative(y * stripes + s) {
                    informative += 1;
                }
            }
        }
        scrolling > 0 && informative * 64 <= scrolling * frame.height
    }

    pub fn add_assumed(&mut self, frame: ScrollingCaptureFrame) {
        let Some(prev) = self.previous.take() else {
            return;
        };
        if self.last_offset == 0 || frame.width != self.width || frame.height != prev.height {
            self.previous = Some(prev);
            return;
        }
        let end = frame.height.saturating_sub(self.last_bottom);
        if end > self.previous_end {
            let added = end - self.previous_end;
            self.commit(&prev, self.previous_end, added);
            self.assumed_rows += added;
        }
        self.previous = Some(frame);
        self.previous_end = end.saturating_sub(self.last_offset);
    }

    pub fn keep_assumed(&mut self) {
        self.assumed_rows = 0;
    }

    pub fn rollback_assumed(&mut self) {
        if self.assumed_rows > 0 {
            let rows = self.assumed_rows;
            self.trim(rows);
            self.assumed_rows = 0;
        }
    }

    pub fn is_same_view(first: &ScrollingCaptureFrame, second: &ScrollingCaptureFrame) -> bool {
        Self::compare(first, second, 0, None, true, None).kind == ScrollMatchKind::NoMovement
    }

    pub fn finish(&mut self) -> Option<RgbaImage> {
        let last_frame = self.previous.take();
        if let Some(ref prev) = last_frame {
            let remaining = prev.height.saturating_sub(self.previous_end);
            self.commit(prev, self.previous_end, remaining);
        }
        if self.committed_height == 0 || self.width == 0 {
            self.first_view = None;
            return None;
        }
        let stride = self.width * 4;
        let mut data = vec![0u8; self.committed_height * stride];
        let mut y = 0usize;
        for strip in self.strips.drain(..) {
            let bytes = strip.height * stride;
            data[y * stride..y * stride + bytes].copy_from_slice(&strip.rows[..bytes]);
            y += strip.height;
        }
        let total_height = self.committed_height;
        self.committed_height = 0;
        let mut result = RgbaImage::from_raw(self.width as u32, total_height as u32, data)?;
        if let Some(template) = last_frame {
            self.show_panels_once(&mut result);
            self.extend_static_columns(&mut result, &template);
        }
        self.first_view = None;
        Some(result)
    }

    fn mark_independent_columns(
        &mut self,
        prev: &ScrollingCaptureFrame,
        curr: &ScrollingCaptureFrame,
        offset: usize,
        header_rows: usize,
        bottom_rows: usize,
    ) {
        let frame_height = curr.height;
        let skip = bottom_rows.max(24.max(frame_height / 32).min(frame_height / 8));
        let first_row = header_rows;
        let end_row = frame_height.saturating_sub(skip).saturating_sub(offset);
        if offset == 0 || end_row.saturating_sub(first_row) < 64 {
            return;
        }
        let ind = self
            .independent_rows
            .get_or_insert_with(|| vec![0usize; self.width]);
        let fol = self
            .following_rows
            .get_or_insert_with(|| vec![0usize; self.width]);
        let stride = self.width * 4;
        let prev_raw = prev.bitmap.as_raw();
        let curr_raw = curr.bitmap.as_raw();

        for y in first_row..end_row {
            let prev_row = &prev_raw[y * stride..(y + 1) * stride];
            let moved_row = &prev_raw[(y + offset) * stride..(y + offset + 1) * stride];
            let curr_row = &curr_raw[y * stride..(y + 1) * stride];
            for x in 0..self.width {
                let i = x * 4;
                if near_pixel(&prev_row[i..i + 4], &curr_row[i..i + 4]) {
                    continue;
                }
                if near_pixel(&moved_row[i..i + 4], &curr_row[i..i + 4]) {
                    fol[x] += 1;
                } else {
                    ind[x] += 1;
                }
            }
        }
    }

    fn find_panels(&self) -> Vec<(usize, usize)> {
        let (Some(ind), Some(fol)) = (&self.independent_rows, &self.following_rows) else {
            return Vec::new();
        };
        const MIN_ROWS: usize = 40;
        const MIN_WIDTH: usize = 48;
        const MAX_GAP: usize = 24;
        const MARGIN: usize = 12;

        let mut runs = Vec::new();
        let mut run_start: Option<usize> = None;
        let mut last_col = 0usize;
        for x in 0..self.width {
            let is_panel = ind[x] >= MIN_ROWS && ind[x] * 4 >= ind[x] + fol[x];
            if is_panel {
                match run_start {
                    None => run_start = Some(x),
                    Some(start) if x - last_col > MAX_GAP => {
                        runs.push((start, last_col));
                        run_start = Some(x);
                    }
                    _ => {}
                }
                last_col = x;
            }
        }
        if let Some(start) = run_start {
            runs.push((start, last_col));
        }

        let edge_reach = 120.max(self.width / 8);
        runs.retain(|&(start, end)| {
            end - start + 1 >= MIN_WIDTH
                && !(start > edge_reach && end + 1 + edge_reach < self.width)
        });

        let mut panel_columns = 0usize;
        for run in &mut runs {
            let (orig_start, orig_end) = *run;
            let mut start = orig_start;
            let mut end = orig_end;
            while start > 0 && orig_start - start < MARGIN && ind[start - 1] > 0 {
                start -= 1;
            }
            while end + 1 < self.width && end - orig_end < MARGIN && ind[end + 1] > 0 {
                end += 1;
            }
            *run = (start, end);
            panel_columns += end - start + 1;
        }
        if panel_columns > self.width * 2 / 5 {
            runs.clear();
        }
        runs
    }

    fn panel_stripes(&self, frame: &ScrollingCaptureFrame) -> Option<Vec<bool>> {
        let panels = self.find_panels();
        if panels.is_empty() || frame.width != self.width {
            return None;
        }
        let mut ignored = vec![false; frame.stripes];
        let mut any = false;
        for (s, slot) in ignored.iter_mut().enumerate() {
            let first = frame.stripe_start(s);
            let end = frame.stripe_start(s + 1);
            let mut covered = 0usize;
            for &(start, last) in &panels {
                covered += end.min(last + 1).saturating_sub(first.max(start));
            }
            *slot = covered * 10 >= end.saturating_sub(first);
            any |= *slot;
        }
        any.then_some(ignored)
    }

    fn show_panels_once(&self, result: &mut RgbaImage) {
        let (Some(first_view), Some(first_end)) = (&self.first_view, self.first_end) else {
            return;
        };
        if first_end == 0
            || result.width() != first_view.width()
            || result.height() as usize <= first_end
        {
            return;
        }
        let runs = self.find_panels();
        if runs.is_empty() {
            return;
        }
        let view_height = first_view.height() as usize;
        let stride = self.width * 4;
        let view_raw = first_view.as_raw();
        let result_height = result.height() as usize;
        let result_raw = result.as_mut();

        for (start, end) in runs {
            let mut counts: HashMap<[u8; 4], usize> = HashMap::new();
            let mut background = [0u8; 4];
            let mut best = 0usize;
            let x_min = start.saturating_sub(8);
            let x_max = self.width.min(end + 9);
            for y in 0..view_height {
                let row = &view_raw[y * stride..(y + 1) * stride];
                for x in x_min..x_max {
                    if x >= start && x <= end {
                        continue;
                    }
                    let px: [u8; 4] = row[x * 4..x * 4 + 4].try_into().unwrap();
                    let c = counts.entry(px).and_modify(|n| *n += 1).or_insert(1);
                    if *c > best {
                        best = *c;
                        background = px;
                    }
                }
            }
            for y in first_end..result_height {
                let dst = &mut result_raw[y * stride..(y + 1) * stride];
                if y < view_height {
                    let src = &view_raw[y * stride..(y + 1) * stride];
                    dst[start * 4..(end + 1) * 4].copy_from_slice(&src[start * 4..(end + 1) * 4]);
                } else {
                    for x in start..=end {
                        dst[x * 4..x * 4 + 4].copy_from_slice(&background);
                    }
                }
            }
        }
    }

    fn mark_changed_columns(
        &mut self,
        prev: &ScrollingCaptureFrame,
        curr: &ScrollingCaptureFrame,
    ) {
        let skip = 24.max(curr.height / 32).min(curr.height / 8);
        let height = curr.height.saturating_sub(skip);
        let changed_cols = self
            .changed_columns
            .get_or_insert_with(|| vec![false; self.width]);
        let row_changes = self
            .row_changes
            .get_or_insert_with(|| vec![0usize; curr.height]);
        let stride = self.width * 4;
        let prev_raw = prev.bitmap.as_raw();
        let curr_raw = curr.bitmap.as_raw();
        for y in 0..height {
            let pr = &prev_raw[y * stride..(y + 1) * stride];
            let cr = &curr_raw[y * stride..(y + 1) * stride];
            let mut changed = 0usize;
            for x in 0..self.width {
                let i = x * 4;
                if !near_pixel(&pr[i..i + 4], &cr[i..i + 4]) {
                    changed += 1;
                    changed_cols[x] = true;
                }
            }
            if y < row_changes.len() {
                row_changes[y] = row_changes[y].max(changed);
            }
        }
    }

    fn extend_static_columns(&self, result: &mut RgbaImage, template: &ScrollingCaptureFrame) {
        let (Some(changed_cols), Some(row_changes), Some(first_end)) =
            (&self.changed_columns, &self.row_changes, self.first_end)
        else {
            return;
        };
        let height = template.height;
        let result_height = result.height() as usize;
        if first_end == 0 || result_height <= height || result.width() as usize != template.width {
            return;
        }
        let added = result_height - height;
        let mut side = vec![false; self.width];
        let mut content_columns = 0usize;
        for x in 0..self.width {
            side[x] = !changed_cols[x];
            if !side[x] {
                content_columns += 1;
            }
        }
        let Some(scroll_top) = row_changes.iter().position(|&c| c * 10 >= content_columns) else {
            return;
        };
        if content_columns == 0 || content_columns == self.width {
            return;
        }

        let top = self
            .first_header_rows
            .unwrap_or(0)
            .max(scroll_top)
            .min(height - 1);
        let bottom = first_end.clamp(top, height - 1);
        let mut split = bottom;
        let mut best_run = 0usize;
        let mut run = 0usize;
        let stride = self.width * 4;
        let tpl_raw = template.bitmap.as_raw();

        for y in (top + 1)..=bottom {
            let row = &tpl_raw[y * stride..(y + 1) * stride];
            let above = &tpl_raw[(y - 1) * stride..y * stride];
            let mut quiet = true;
            for x in 0..self.width {
                if side[x] && !near_pixel(&row[x * 4..x * 4 + 4], &above[x * 4..x * 4 + 4]) {
                    quiet = false;
                    break;
                }
            }
            run = if quiet { run + 1 } else { 0 };
            if run > best_run {
                best_run = run;
                split = y - run / 2;
            }
        }

        let split_row = &tpl_raw[split * stride..(split + 1) * stride];
        let res_raw = result.as_mut();
        for y in split..result_height {
            let src = if y < split + added {
                split_row
            } else {
                let sy = y - added;
                &tpl_raw[sy * stride..(sy + 1) * stride]
            };
            let dst = &mut res_raw[y * stride..(y + 1) * stride];
            for x in 0..self.width {
                if side[x] {
                    dst[x * 4..x * 4 + 4].copy_from_slice(&src[x * 4..x * 4 + 4]);
                }
            }
        }
    }

    pub fn compare(
        previous: &ScrollingCaptureFrame,
        current: &ScrollingCaptureFrame,
        expected_offset: usize,
        floating_tops: Option<&[usize]>,
        same_view_only: bool,
        ignored_stripes: Option<&[bool]>,
    ) -> ScrollMatch {
        if previous.width != current.width || previous.height != current.height {
            return ScrollMatch::simple(ScrollMatchKind::Failed);
        }
        let height = current.height;
        let stripes = current.stripes;
        let total_cells = height * stripes;
        let ignored = ignored_stripes.filter(|s| s.len() == stripes);
        let floating = floating_tops.filter(|f| f.len() == stripes);

        let mut fixed_cells = vec![false; total_cells];
        let mut usable_current = vec![false; total_cells];
        let mut usable_previous = vec![false; total_cells];
        let mut informative = 0usize;
        let mut changed = 0usize;
        let mut changed_in_place = 0usize;
        let mut usable_current_count = 0usize;
        let mut usable_previous_count = 0usize;

        for cell in 0..total_cells {
            let s = cell % stripes;
            let is_ignored = ignored.is_some_and(|ig| ig[s]);
            let fixed = is_ignored || previous.cell_equals(cell, current, cell, s);
            fixed_cells[cell] = fixed;
            let prev_unstable = previous.is_unstable(cell);
            let curr_unstable = current.is_unstable(cell);
            usable_current[cell] = !fixed && !curr_unstable;
            usable_previous[cell] = !fixed && !prev_unstable;
            usable_current_count += usize::from(usable_current[cell]);
            usable_previous_count += usize::from(usable_previous[cell]);

            if is_ignored || prev_unstable || curr_unstable {
                continue;
            }
            if previous.is_informative(cell) || current.is_informative(cell) {
                informative += 1;
                if !fixed {
                    changed += 1;
                    if previous.is_informative(cell) && current.is_informative(cell) {
                        changed_in_place += 1;
                    }
                }
            }
        }

        let mut header_rows = 0usize;
        let mut header_detail_rows = 0usize;
        while header_rows < height && is_fixed_row(&fixed_cells, header_rows, stripes) {
            let base = header_rows * stripes;
            header_rows += 1;
            for s in 0..stripes {
                if previous.is_informative(base + s) || current.is_informative(base + s) {
                    header_detail_rows = header_rows;
                    break;
                }
            }
        }
        header_rows = header_rows.min(header_detail_rows + 24);

        if changed <= 4.max(informative / 64) {
            return ScrollMatch {
                kind: ScrollMatchKind::NoMovement,
                header_rows,
                ..ScrollMatch::simple(ScrollMatchKind::NoMovement)
            };
        }

        if same_view_only && (informative.saturating_sub(changed)) * 10 < informative * 7 {
            return ScrollMatch::simple(ScrollMatchKind::Failed);
        }

        let mut footer_rows = 0usize;
        while footer_rows < height - header_rows
            && is_fixed_row(&fixed_cells, height - 1 - footer_rows, stripes)
        {
            footer_rows += 1;
        }

        let min_overlap = 16.max(height / 16);
        let Some(max_offset) = height.checked_sub(min_overlap).filter(|&m| m >= 1) else {
            return ScrollMatch::simple(ScrollMatchKind::Failed);
        };
        let status_rows = 24.max(height / 32).min(height / 8);
        const MIN_MATCHES: usize = 10;

        let static_blocks: Vec<bool> = (0..total_cells * current.blocks)
            .map(|b| previous.block_equals(b, current, b))
            .collect();

        let evaluate_offset = |offset: usize| -> (usize, usize) {
            let mut strong_count = 0usize;
            let mut mismatch_count = 0usize;
            let rows = height
                .saturating_sub(offset)
                .saturating_sub(status_rows)
                .max(min_overlap.min(height - offset));
            let blocks = current.blocks;

            for y in 0..rows {
                let current_row = y * stripes;
                let previous_row = (y + offset) * stripes;
                for s in 0..stripes {
                    let current_cell = current_row + s;
                    let previous_cell = previous_row + s;
                    if !usable_current[current_cell]
                        || !usable_previous[previous_cell]
                        || floating.is_some_and(|f| y + offset >= f[s])
                    {
                        continue;
                    }
                    if previous.cell_equals(previous_cell, current, current_cell, s) {
                        if previous.is_informative(previous_cell)
                            || current.is_informative(current_cell)
                        {
                            strong_count += 1;
                        }
                        continue;
                    }
                    let mut compared = 0usize;
                    let mut detail = false;
                    let mut differs = false;
                    let prev_base = previous_cell * blocks;
                    let curr_base = current_cell * blocks;
                    for b in 0..blocks {
                        let pb = prev_base + b;
                        let cb = curr_base + b;
                        if static_blocks[pb] || static_blocks[cb] {
                            continue;
                        }
                        if !previous.block_equals(pb, current, cb) {
                            differs = true;
                            break;
                        }
                        compared += 1;
                        detail |= previous.has_detail(pb) || current.has_detail(cb);
                    }
                    if differs {
                        mismatch_count += 1;
                    } else if compared > 0 && detail {
                        strong_count += 1;
                    }
                }
            }
            (strong_count, mismatch_count)
        };

        let moved_by = |kind: ScrollMatchKind, offset: usize| -> ScrollMatch {
            let mut rows = 0usize;
            let mut detail = 0usize;
            while rows < height - offset {
                let mut informative_row = false;
                let mut matched_moving = false;
                let base = rows * stripes;
                for s in 0..stripes {
                    let cell = base + s;
                    if !fixed_cells[cell]
                        && previous.cell_equals(cell + offset * stripes, current, cell, s)
                    {
                        matched_moving = true;
                        break;
                    }
                    informative_row |= previous.is_informative(cell) || current.is_informative(cell);
                }
                if matched_moving {
                    break;
                }
                rows += 1;
                if informative_row {
                    detail = rows;
                }
            }
            let header = header_rows.max(rows.min(detail + 24));
            let (floating_rows, tops) = find_floating_rows(previous, current, offset, header);
            ScrollMatch {
                kind,
                offset,
                header_rows: header,
                bottom_rows: footer_rows.max(floating_rows),
                floating_tops: Some(tops),
            }
        };

        // Fast path: check expected_offset first.
        if expected_offset > 0 && expected_offset <= max_offset {
            let (exp_strong, exp_mis) = evaluate_offset(expected_offset);
            if exp_strong >= MIN_MATCHES
                && exp_strong * 8 >= usable_current_count.min(usable_previous_count)
                && exp_mis * 10 <= exp_strong
            {
                return moved_by(ScrollMatchKind::Moved, expected_offset);
            }
        }

        let mut strong = vec![0usize; max_offset + 1];
        let mut mismatches = vec![0usize; max_offset + 1];
        let mut best_offset = 1usize;
        let mut best_score = i64::MIN;
        let mut most_matches = 0usize;

        for offset in 1..=max_offset {
            let (s, m) = evaluate_offset(offset);
            strong[offset] = s;
            mismatches[offset] = m;
            most_matches = most_matches.max(s);
            let score = s as i64 - m as i64;
            if score > best_score {
                best_score = score;
                best_offset = offset;
            }
        }

        let plausible = |offset: usize| strong[offset] >= MIN_MATCHES && strong[offset] * 8 >= strong[best_offset];

        let mut chosen = 0usize;
        if expected_offset > 0
            && expected_offset <= max_offset
            && plausible(expected_offset)
            && mismatches[expected_offset] * 10 <= strong[expected_offset]
        {
            chosen = expected_offset;
        } else {
            for offset in 1..=max_offset {
                if !plausible(offset) || mismatches[offset] > 2.max(strong[offset] / 50) {
                    continue;
                }
                let better = if chosen == 0 {
                    true
                } else if expected_offset > 0 {
                    offset.abs_diff(expected_offset) < chosen.abs_diff(expected_offset)
                } else {
                    (strong[offset] as i64 - mismatches[offset] as i64)
                        > (strong[chosen] as i64 - mismatches[chosen] as i64)
                };
                if better {
                    chosen = offset;
                }
            }
        }

        if chosen == 0
            && strong[best_offset] >= MIN_MATCHES
            && mismatches[best_offset] * 5 <= strong[best_offset] * 3
        {
            chosen = best_offset;
        }

        if chosen > 0 {
            return moved_by(ScrollMatchKind::Moved, chosen);
        }

        // Blank overlap guess.
        let moved_away = changed.saturating_sub(changed_in_place);
        if expected_offset > 0
            && most_matches < MIN_MATCHES
            && changed * 5 >= informative * 2
            && moved_away >= changed_in_place * 3
            && moved_away >= 64.max(total_cells / 50)
        {
            let mut guess = 0usize;
            for offset in 1..=max_offset {
                if mismatches[offset] <= 2
                    && (guess == 0
                        || offset.abs_diff(expected_offset) < guess.abs_diff(expected_offset))
                {
                    guess = offset;
                }
            }
            if guess > 0 {
                return moved_by(ScrollMatchKind::Guessed, guess);
            }
        }

        // Middle unchanged check (end of page with animation/caret/status bubble).
        let middle_top = if header_rows < height / 2 { header_rows } else { 0 };
        let middle_bottom = if footer_rows < height / 2 {
            height - footer_rows
        } else {
            height
        };
        let mut middle_informative = 0usize;
        let mut middle_changed = 0usize;
        for cell in (middle_top * stripes)..(middle_bottom * stripes) {
            if !previous.is_unstable(cell)
                && !current.is_unstable(cell)
                && (previous.is_informative(cell) || current.is_informative(cell))
            {
                middle_informative += 1;
                if !fixed_cells[cell] {
                    middle_changed += 1;
                }
            }
        }
        if middle_informative.saturating_sub(middle_changed) * 10 >= middle_informative * 7 {
            return ScrollMatch {
                kind: ScrollMatchKind::NoMovement,
                header_rows,
                ..ScrollMatch::simple(ScrollMatchKind::NoMovement)
            };
        }

        ScrollMatch::simple(ScrollMatchKind::Failed)
    }

    fn commit(&mut self, frame: &ScrollingCaptureFrame, y: usize, count: usize) {
        if count == 0 {
            return;
        }
        let stride = self.width * 4;
        let start = y * stride;
        let end = (y + count) * stride;
        self.strips.push(Strip {
            rows: frame.bitmap.as_raw()[start..end].to_vec(),
            height: count,
        });
        self.committed_height += count;
    }

    fn trim(&mut self, mut rows: usize) {
        while rows > 0 && !self.strips.is_empty() {
            let last = self.strips.last_mut().unwrap();
            let removed = rows.min(last.height);
            last.height -= removed;
            self.committed_height -= removed;
            rows -= removed;
            if last.height == 0 {
                self.strips.pop();
            }
        }
    }
}

fn is_fixed_row(fixed_cells: &[bool], y: usize, stripes: usize) -> bool {
    let base = y * stripes;
    fixed_cells[base..base + stripes].iter().all(|&f| f)
}

fn find_floating_rows(
    previous: &ScrollingCaptureFrame,
    current: &ScrollingCaptureFrame,
    offset: usize,
    header_rows: usize,
) -> (usize, Vec<usize>) {
    let width = current.width;
    let height = current.height;
    let stripes = current.stripes;
    let mut stripe_tops = vec![height; stripes];
    let right = width.saturating_sub(24.max(width / 40).min(width / 8));
    let zone_top = height / 2;
    let middle_top = height * 3 / 10;
    let first_row = middle_top.max(offset + header_rows + 8);
    if first_row >= height || right == 0 {
        return (0, stripe_tops);
    }

    let stride = width * 4;
    let prev_raw = previous.bitmap.as_raw();
    let curr_raw = current.bitmap.as_raw();

    const BIN_WIDTH: usize = 16;
    let bins = right.div_ceil(BIN_WIDTH);
    let mut middle_rows = vec![0usize; bins];
    let mut sidebar = vec![false; bins];
    let mut hits = vec![0usize; height];
    let mut stripe_hits = vec![0usize; height * stripes];
    let mut stripe_of_col = vec![None; right];
    let mut stripe_idx = 0usize;
    let first_stripe_start = current.stripe_start(0);
    for (x, slot) in stripe_of_col.iter_mut().enumerate() {
        while stripe_idx < stripes && x >= current.stripe_start(stripe_idx + 1) {
            stripe_idx += 1;
        }
        *slot = (x >= first_stripe_start && stripe_idx < stripes).then_some(stripe_idx);
    }

    let sidebar_rows = 4.max(zone_top.saturating_sub(first_row) / 10);
    let middle_end = first_row.max(zone_top);

    let change_rows = height.saturating_sub(24.max(height / 32).min(height / 8));
    let panel_top = 1.max(header_rows + 8);
    let mut side_panel = vec![false; right];
    for x in 0..right {
        let mut same = true;
        let mut detail = false;
        let ix = x * 4;
        for y in 0..change_rows {
            let before = &prev_raw[y * stride + ix..y * stride + ix + 4];
            let after = &curr_raw[y * stride + ix..y * stride + ix + 4];
            if !near_pixel(before, after) {
                same = false;
                break;
            }
            if y >= panel_top && y < zone_top {
                let above = &prev_raw[(y - 1) * stride + ix..(y - 1) * stride + ix + 4];
                if !near_pixel(before, above) {
                    detail = true;
                }
            }
        }
        side_panel[x] = same && detail;
    }

    let mut floating_buf = vec![false; right];
    for y in first_row..middle_end {
        fill_floating_pixels(
            y,
            offset,
            right,
            stride,
            prev_raw,
            curr_raw,
            &side_panel,
            &mut floating_buf,
        );
        let mut counted_bin: Option<usize> = None;
        for (x, &fl) in floating_buf.iter().enumerate() {
            if fl {
                let b = x / BIN_WIDTH;
                if counted_bin != Some(b) {
                    counted_bin = Some(b);
                    middle_rows[b] += 1;
                }
            }
        }
    }
    for b in 0..bins {
        sidebar[b] = middle_rows[b] >= sidebar_rows;
    }

    for y in middle_end..height {
        fill_floating_pixels(
            y,
            offset,
            right,
            stride,
            prev_raw,
            curr_raw,
            &side_panel,
            &mut floating_buf,
        );
        for (x, &fl) in floating_buf.iter().enumerate() {
            if !fl {
                continue;
            }
            if !sidebar[x / BIN_WIDTH] {
                hits[y] += 1;
            }
            if let Some(s) = stripe_of_col[x] {
                stripe_hits[y * stripes + s] += 1;
            }
        }
    }

    let shadow_rows = 6.max(height / 100);
    let min_y = zone_top.max(first_row);
    let top = find_floating_top(&hits, 0, 1, height, min_y);
    for (s, slot) in stripe_tops.iter_mut().enumerate() {
        let st = find_floating_top(&stripe_hits, s, stripes, height, min_y);
        if st < height {
            *slot = st.saturating_sub(shadow_rows);
        }
    }
    let bottom_rows = if top < height {
        height - top + shadow_rows
    } else {
        0
    };
    (bottom_rows, stripe_tops)
}

#[allow(clippy::too_many_arguments)]
fn fill_floating_pixels(
    y: usize,
    offset: usize,
    right: usize,
    stride: usize,
    prev_raw: &[u8],
    curr_raw: &[u8],
    side_panel: &[bool],
    out: &mut [bool],
) {
    let prev_row = &prev_raw[y * stride..(y + 1) * stride];
    let curr_row = &curr_raw[y * stride..(y + 1) * stride];
    let moved_row = &curr_raw[(y - offset) * stride..(y - offset + 1) * stride];
    for x in 0..right {
        let i = x * 4;
        out[x] = !side_panel[x]
            && near_pixel(&prev_row[i..i + 4], &curr_row[i..i + 4])
            && !near_pixel(&prev_row[i..i + 4], &moved_row[i..i + 4]);
    }
}

fn find_floating_top(
    counts: &[usize],
    first: usize,
    step: usize,
    height: usize,
    min_y: usize,
) -> usize {
    let anchor = height.saturating_sub(80.max(height / 6));
    let max_gap = 24.max(height / 40);
    let mut top = height;
    let mut gap = 0usize;
    let is_floating = |y: usize| -> bool {
        if counts[y * step + first] < 2 {
            return false;
        }
        let mut supported = 0usize;
        for k in y..height.min(y + 6) {
            if counts[k * step + first] >= 2 {
                supported += 1;
            }
        }
        supported >= 3
    };
    for y in (min_y..height).rev() {
        if is_floating(y) {
            top = y;
            gap = 0;
        } else if top == height {
            if y < anchor {
                break;
            }
        } else {
            gap += 1;
            if gap > max_gap {
                break;
            }
        }
    }
    top
}

fn sleep_unless_stopped(duration: Duration, stop: &AtomicBool) {
    if duration.is_zero() {
        return;
    }
    let end = std::time::Instant::now() + duration;
    while !stop.load(Ordering::Relaxed) {
        let now = std::time::Instant::now();
        if now >= end {
            break;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(20)));
    }
}

fn capture_settled_frame(
    target: &mut dyn ScrollTarget,
    settle_interval: Duration,
    stop: &AtomicBool,
) -> Option<ScrollingCaptureFrame> {
    let mut frame = ScrollingCaptureFrame::new(target.capture()?);
    for _ in 0..SETTLE_ATTEMPTS {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        sleep_unless_stopped(settle_interval, stop);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Some(next_bmp) = target.capture() else {
            break;
        };
        let mut next = ScrollingCaptureFrame::new(next_bmp);
        let same = TranincStitcher::is_same_view(&frame, &next);
        if same {
            next.mark_unstable(&frame);
        }
        frame = next;
        if same {
            break;
        }
    }
    Some(frame)
}

/// Runs TRANINC's robust scrolling capture loop (`ScrollingCaptureLoop.RunAsync`):
/// - Waits for frames to settle and marks unstable (animated/blinking) cells.
/// - Retries late-reacting pages before declaring end-of-page or failure.
/// - Automatically falls back `MouseWheel → ScrollMessage → DownArrow` when nothing moves yet.
/// - Scrolls across blank PDF pages (rolling back if nothing follows).
/// - Reports explicit [`ScrollingEndReason`] on early stop.
pub fn run_traninc(
    target: &mut dyn ScrollTarget,
    options: &ScrollingOptions,
    stop: &AtomicBool,
    mut on_progress: impl FnMut(usize),
) -> ScrollingOutcome {
    target.activate();
    sleep_unless_stopped(options.start_delay, stop);
    if options.auto_scroll_top && !stop.load(Ordering::Relaxed) {
        target.scroll_to_top();
        sleep_unless_stopped(options.scroll_delay, stop);
    }
    if stop.load(Ordering::Relaxed) {
        return ScrollingOutcome {
            status: ScrollingStatus::Failed,
            end_reason: ScrollingEndReason::UserStopped,
            image: None,
        };
    }

    // In tests with `scroll_delay == 0`, skip real-time wall waits while still running settle checks.
    let instant = options.scroll_delay.is_zero();
    let settle_interval = if instant {
        Duration::ZERO
    } else {
        Duration::from_millis(SETTLE_INTERVAL_MS)
    };
    let no_movement_delay = if instant {
        Duration::ZERO
    } else {
        Duration::from_millis(NO_MOVEMENT_RETRY_DELAY_MS)
    };
    let failure_delay = if instant {
        Duration::ZERO
    } else {
        Duration::from_millis(RETRY_DELAY_MS)
    };

    let mut stitcher = TranincStitcher::new(options.auto_ignore_bottom_edge);
    let mut end_reason = ScrollingEndReason::EndOfPage;
    let mut blank_stretch = false;
    let mut assumed_left = 0usize;
    let mut status_at_end = ScrollingStatus::Successful;

    let Some(first) = capture_settled_frame(target, settle_interval, stop) else {
        return ScrollingOutcome {
            status: ScrollingStatus::Failed,
            end_reason: ScrollingEndReason::CaptureFailed,
            image: None,
        };
    };

    let frame_height = first.height as u32;
    let max_height = MAX_RESULT_HEIGHT.min((MAX_RESULT_PIXELS / first.width.max(1) as u64) as usize);
    stitcher.add_frame(first);
    let mut status = ScrollingStatus::Successful;
    on_progress(stitcher.height());

    // Fallback scroll methods when MouseWheel moves nothing yet (`GetFallbackScrolls`).
    let fallbacks: Vec<(ScrollMethod, u32)> = if options.scroll_method == ScrollMethod::MouseWheel {
        let lines = options.scroll_amount.max(frame_height / 60);
        let presses = options.scroll_amount.max(frame_height / 120);
        vec![
            (ScrollMethod::ScrollMessage, lines),
            (ScrollMethod::DownArrow, presses),
        ]
    } else {
        Vec::new()
    };

    let mut scroll_next = true;
    let mut moved = false;
    let mut no_movement_count = 0usize;
    let mut failure_count = 0usize;
    let mut scroll_method_idx = 0usize;
    let mut retry_delay = failure_delay;

    while !stop.load(Ordering::Relaxed) {
        if scroll_next {
            let (method, amount) = if scroll_method_idx == 0 {
                (options.scroll_method, options.scroll_amount)
            } else {
                fallbacks[scroll_method_idx - 1]
            };
            target.scroll(method, amount);
            sleep_unless_stopped(options.scroll_delay, stop);
        } else {
            sleep_unless_stopped(retry_delay, stop);
        }

        if stop.load(Ordering::Relaxed) {
            break;
        }

        let Some(frame) = capture_settled_frame(target, settle_interval, stop) else {
            status = ScrollingStatus::PartiallySuccessful;
            end_reason = ScrollingEndReason::CaptureFailed;
            break;
        };

        if stop.load(Ordering::Relaxed) {
            break;
        }

        let blank = moved && stitcher.is_blank_where_it_scrolls(&frame);
        let fh = frame.height;
        let (m, rejected) = stitcher.add_frame(frame);
        let frame_taken = matches!(m.kind, ScrollMatchKind::Moved | ScrollMatchKind::Guessed);
        let mut end_loop = false;

        let start_blank_stretch = |blank: bool,
                                   stitcher: &TranincStitcher,
                                   blank_stretch: &mut bool,
                                   assumed_left: &mut usize,
                                   status_at_end: &mut ScrollingStatus,
                                   if_nothing_follows: ScrollingStatus|
         -> bool {
            if !blank || stitcher.last_offset() == 0 {
                return false;
            }
            *blank_stretch = true;
            *assumed_left = ((MAX_BLANK_STRETCH * fh as f64 / stitcher.last_offset() as f64).ceil()
                as usize)
                .clamp(4, 40);
            *status_at_end = if_nothing_follows;
            true
        };

        if frame_taken {
            no_movement_count = 0;
            failure_count = 0;
            scroll_next = true;
            moved = true;
            if blank_stretch {
                blank_stretch = false;
                stitcher.keep_assumed();
            }
            on_progress(stitcher.height());
        } else if blank_stretch {
            if assumed_left > 0 {
                assumed_left -= 1;
                if let Some(frame) = rejected {
                    stitcher.add_assumed(frame);
                }
                scroll_next = true;
                if !blank {
                    blank_stretch = false;
                    stitcher.keep_assumed();
                }
                on_progress(stitcher.height());
            } else {
                stitcher.rollback_assumed();
                blank_stretch = false;
                status = status_at_end;
                end_reason = if status == ScrollingStatus::Successful {
                    ScrollingEndReason::EndOfPage
                } else {
                    ScrollingEndReason::DidNotLineUp
                };
                end_loop = true;
            }
        } else if m.kind == ScrollMatchKind::NoMovement {
            failure_count = 0;
            no_movement_count += 1;
            if no_movement_count < NO_MOVEMENT_LOOKS {
                scroll_next = false;
                retry_delay = no_movement_delay;
            } else if !moved && scroll_method_idx < fallbacks.len() {
                scroll_method_idx += 1;
                no_movement_count = 0;
                scroll_next = true;
            } else if start_blank_stretch(
                blank,
                &stitcher,
                &mut blank_stretch,
                &mut assumed_left,
                &mut status_at_end,
                ScrollingStatus::Successful,
            ) {
                no_movement_count = 0;
                assumed_left -= 1;
                if let Some(frame) = rejected {
                    stitcher.add_assumed(frame);
                }
                scroll_next = true;
            } else {
                end_loop = true;
            }
        } else {
            no_movement_count = 0;
            failure_count += 1;
            if failure_count >= 2 {
                if start_blank_stretch(
                    blank,
                    &stitcher,
                    &mut blank_stretch,
                    &mut assumed_left,
                    &mut status_at_end,
                    ScrollingStatus::PartiallySuccessful,
                ) {
                    failure_count = 0;
                    assumed_left -= 1;
                    if let Some(frame) = rejected {
                        stitcher.add_assumed(frame);
                    }
                    scroll_next = true;
                } else {
                    status = ScrollingStatus::PartiallySuccessful;
                    end_reason = ScrollingEndReason::DidNotLineUp;
                    end_loop = true;
                }
            } else {
                scroll_next = false;
                retry_delay = failure_delay;
            }
        }

        if end_loop {
            break;
        }
        if stitcher.height() >= max_height {
            status = ScrollingStatus::PartiallySuccessful;
            end_reason = ScrollingEndReason::HeightLimit;
            break;
        }
    }

    if end_reason == ScrollingEndReason::EndOfPage && stop.load(Ordering::Relaxed) {
        end_reason = ScrollingEndReason::UserStopped;
    }
    if blank_stretch {
        stitcher.rollback_assumed();
    }

    ScrollingOutcome {
        status,
        end_reason,
        image: stitcher.finish(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// Synthetic textured page where every row has rich, unique horizontal & vertical detail
    /// (mimicking lines of text/UI whose strokes vary per scanline rather than repeating identically).
    fn textured_page(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            let line = y / 14;
            let dy = y % 14;
            let word = x / 11;
            let seed = line
                .wrapping_mul(2654435761)
                ^ word.wrapping_mul(2246822519)
                ^ dy.wrapping_mul(3266489917);
            let ink = (dy < 9 && ((seed >> ((x + dy * 5) % 16)) & 1) == 1) as u8;
            if ink == 1 {
                let r = ((seed & 0x7F) as u8).wrapping_add(30);
                let g = (((seed >> 8) & 0x7F) as u8).wrapping_add(40);
                let b = (((seed >> 16) & 0x7F) as u8).wrapping_add(50);
                Rgba([r, g, b, 255])
            } else {
                Rgba([245, 245, 248, 255])
            }
        })
    }

    fn overlay_rect(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, color: Rgba<u8>) {
        let x1 = (x0 + w).min(img.width());
        let y1 = (y0 + h).min(img.height());
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, color);
            }
        }
    }

    struct MockTarget {
        frames: Vec<RgbaImage>,
        top: usize,
        view_h: u32,
        step: usize,
        page: Option<RgbaImage>,
        header_h: u32,
        floating_btn: Option<(u32, u32, u32, u32)>,
        accept_method: Option<ScrollMethod>,
        animate_clock: bool,
        tick: u32,
        scroll_log: Vec<(ScrollMethod, u32)>,
    }

    impl MockTarget {
        fn from_page(page: RgbaImage, view_h: u32, step: usize) -> Self {
            Self {
                frames: Vec::new(),
                top: 0,
                view_h,
                step,
                page: Some(page),
                header_h: 0,
                floating_btn: None,
                accept_method: None,
                animate_clock: false,
                tick: 0,
                scroll_log: Vec::new(),
            }
        }
    }

    impl ScrollTarget for MockTarget {
        fn activate(&mut self) {}
        fn scroll_to_top(&mut self) {
            self.top = 0;
        }
        fn scroll(&mut self, method: ScrollMethod, amount: u32) {
            self.scroll_log.push((method, amount));
            if self.accept_method.is_some_and(|m| m != method) {
                return;
            }
            if let Some(page) = &self.page {
                let max_top = (page.height() as usize).saturating_sub(self.view_h as usize);
                self.top = (self.top + self.step).min(max_top);
            } else if !self.frames.is_empty() {
                self.top = (self.top + 1).min(self.frames.len() - 1);
            }
        }
        fn capture(&mut self) -> Option<RgbaImage> {
            self.tick += 1;
            let mut img = if let Some(page) = &self.page {
                image::imageops::crop_imm(page, 0, self.top as u32, page.width(), self.view_h)
                    .to_image()
            } else {
                self.frames.get(self.top)?.clone()
            };
            if self.header_h > 0 {
                // Draw a textured sticky header.
                for y in 0..self.header_h {
                    for x in 0..img.width() {
                        let c = if (x / 20 + y / 6) % 2 == 0 {
                            Rgba([30, 50, 80, 255])
                        } else {
                            Rgba([50, 85, 130, 255])
                        };
                        img.put_pixel(x, y, c);
                    }
                }
            }
            if let Some((bx, by, bw, bh)) = self.floating_btn {
                overlay_rect(&mut img, bx, by, bw, bh, Rgba([220, 40, 80, 255]));
            }
            if self.animate_clock {
                // Blinking 40x20 badge near top-right.
                let c = if self.tick % 2 == 0 {
                    Rgba([255, 200, 0, 255])
                } else {
                    Rgba([40, 20, 120, 255])
                };
                let w = img.width();
                overlay_rect(&mut img, w - 90, 10, 40, 20, c);
            }
            Some(img)
        }
    }

    fn instant_options() -> ScrollingOptions {
        ScrollingOptions {
            start_delay: Duration::ZERO,
            scroll_delay: Duration::ZERO,
            auto_ignore_bottom_edge: true,
            ..Default::default()
        }
    }

    #[test]
    fn stitches_sticky_header_and_floating_button_once() {
        let page = textured_page(600, 1400);
        let mut target = MockTarget::from_page(page.clone(), 500, 180);
        target.header_h = 48;
        target.floating_btn = Some((500, 430, 48, 48));

        let stop = AtomicBool::new(false);
        let out = run_traninc(&mut target, &instant_options(), &stop, |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
        let img = out.image.expect("stitched result");
        assert_eq!(img.width(), 600);
        assert_eq!(img.height(), 1400);

        // Header appears at y=2..48, NOT duplicated in the middle of the stitched result.
        assert_eq!(*img.get_pixel(10, 2), Rgba([30, 50, 80, 255]));
        assert_eq!(*img.get_pixel(10, 10), Rgba([50, 85, 130, 255]));
        // Middle body matches original page pixels (no floating red button stamped in the middle!).
        let mid_y = 650;
        assert_eq!(*img.get_pixel(520, mid_y), *page.get_pixel(520, mid_y));
        // Floating button appears once at the bottom.
        assert_eq!(*img.get_pixel(520, 1350), Rgba([220, 40, 80, 255]));
    }

    #[test]
    fn ignores_blinking_animation_during_scroll_and_at_end() {
        let page = textured_page(600, 1100);
        let mut target = MockTarget::from_page(page, 500, 180);
        target.animate_clock = true;

        let stop = AtomicBool::new(false);
        let out = run_traninc(&mut target, &instant_options(), &stop, |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
        let img = out.image.expect("stitched result");
        assert_eq!(img.height(), 1100);
    }

    #[test]
    fn falls_back_from_wheel_to_scroll_message_and_down_arrow() {
        let page = textured_page(500, 1000);
        for method in [ScrollMethod::ScrollMessage, ScrollMethod::DownArrow] {
            let mut target = MockTarget::from_page(page.clone(), 420, 150);
            target.accept_method = Some(method);
            let stop = AtomicBool::new(false);
            let out = run_traninc(&mut target, &instant_options(), &stop, |_| {});
            assert_eq!(out.status, ScrollingStatus::Successful);
            assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
            assert_eq!(out.image.unwrap().height(), 1000);
            assert!(
                target.scroll_log.iter().any(|(m, _)| *m == method),
                "expected fallback to {method:?}"
            );
        }
    }

    #[test]
    fn bridges_blank_pdf_page_and_rolls_back_trailing_blank_stretch() {
        // Page 1 (0..650), blank page (650..1250), Page 2 (1250..1850).
        let mut page = textured_page(600, 1850);
        overlay_rect(&mut page, 0, 650, 600, 600, Rgba([255, 255, 255, 255]));
        let mut target = MockTarget::from_page(page, 450, 160);
        let stop = AtomicBool::new(false);
        let out = run_traninc(&mut target, &instant_options(), &stop, |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
        let img = out.image.expect("stitched across blank PDF page");
        assert!(
            img.height() >= 1700,
            "expected capture to continue past blank PDF page, got height {}",
            img.height()
        );
    }

    #[test]
    fn static_sidebar_is_extended_without_repeating_menu_items() {
        // Left 160 px: static sidebar with a menu block at top (y=40..120) and quiet background below.
        // Right 440 px: scrolling content (height 1100).
        let content = textured_page(600, 1100);
        let mut page = content.clone();
        overlay_rect(&mut page, 0, 0, 160, 1100, Rgba([240, 240, 240, 255]));

        struct SidebarTarget {
            page: RgbaImage,
            top: u32,
            view_h: u32,
            step: u32,
        }
        impl ScrollTarget for SidebarTarget {
            fn activate(&mut self) {}
            fn scroll_to_top(&mut self) {
                self.top = 0;
            }
            fn scroll(&mut self, _: ScrollMethod, _: u32) {
                let max = self.page.height() - self.view_h;
                self.top = (self.top + self.step).min(max);
            }
            fn capture(&mut self) -> Option<RgbaImage> {
                let mut f =
                    image::imageops::crop_imm(&self.page, 0, self.top, self.page.width(), self.view_h)
                        .to_image();
                // Draw static menu item in sidebar at y=40..100.
                overlay_rect(&mut f, 20, 40, 120, 60, Rgba([40, 90, 160, 255]));
                Some(f)
            }
        }

        let mut target = SidebarTarget {
            page,
            top: 0,
            view_h: 460,
            step: 160,
        };
        let out = run_traninc(&mut target, &instant_options(), &AtomicBool::new(false), |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        let img = out.image.expect("stitched with sidebar");
        assert_eq!(img.height(), 1100);
        // Menu appears once at the top (y=60), and sidebar is clean quiet grey at y=500 (not repeated!).
        assert_eq!(*img.get_pixel(60, 60), Rgba([40, 90, 160, 255]));
        assert_eq!(*img.get_pixel(60, 500), Rgba([240, 240, 240, 255]));
    }

    #[test]
    fn reports_did_not_line_up_and_user_stop_and_notes() {
        // Two completely unrelated pages in a row -> DidNotLineUp.
        let frame_a = textured_page(500, 400);
        let frame_b = RgbaImage::from_fn(500, 400, |x, y| {
            let v = ((x * 13 + y * 29) % 251) as u8;
            Rgba([v, 255 - v, (v / 2) + 30, 255])
        });
        let mut target = MockTarget {
            frames: vec![frame_a, frame_b],
            top: 0,
            view_h: 400,
            step: 1,
            page: None,
            header_h: 0,
            floating_btn: None,
            accept_method: None,
            animate_clock: false,
            tick: 0,
            scroll_log: Vec::new(),
        };
        let out = run_traninc(&mut target, &instant_options(), &AtomicBool::new(false), |_| {});
        assert_eq!(out.status, ScrollingStatus::PartiallySuccessful);
        assert_eq!(out.end_reason, ScrollingEndReason::DidNotLineUp);
        assert!(ScrollingEndReason::DidNotLineUp.note(false).is_some());
        assert!(ScrollingEndReason::DidNotLineUp.note(true).is_some());
        assert!(ScrollingEndReason::HeightLimit.note(true).is_some());
        assert!(ScrollingEndReason::CaptureFailed.note(false).is_some());
        assert!(ScrollingEndReason::EndOfPage.note(false).is_none());
        assert!(ScrollingEndReason::UserStopped.note(true).is_none());

        // User stop mid-capture.
        let page = textured_page(500, 1400);
        let mut target = MockTarget::from_page(page, 400, 150);
        let stop = AtomicBool::new(false);
        let mut steps = 0;
        let out = run_traninc(&mut target, &instant_options(), &stop, |_| {
            steps += 1;
            if steps >= 2 {
                stop.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(out.end_reason, ScrollingEndReason::UserStopped);
        assert!(out.image.unwrap().height() > 400);
    }

    #[test]
    fn independent_scrolling_side_panel_is_shown_once_without_stuttering() {
        // Left 130 px: independent thumbnail panel moving at 40 px/step (different speed than main content).
        // Right 570 px: main document (height 1400) moving at 160 px/step.
        let main_page = textured_page(700, 1400);
        let panel_page = textured_page(130, 1000);

        struct PanelTarget {
            main_page: RgbaImage,
            panel_page: RgbaImage,
            main_top: u32,
            panel_top: u32,
            view_h: u32,
        }
        impl ScrollTarget for PanelTarget {
            fn activate(&mut self) {}
            fn scroll_to_top(&mut self) {
                self.main_top = 0;
                self.panel_top = 0;
            }
            fn scroll(&mut self, _: ScrollMethod, _: u32) {
                let max_main = self.main_page.height() - self.view_h;
                let max_panel = self.panel_page.height() - self.view_h;
                self.main_top = (self.main_top + 160).min(max_main);
                self.panel_top = (self.panel_top + 45).min(max_panel);
            }
            fn capture(&mut self) -> Option<RgbaImage> {
                let mut f = image::imageops::crop_imm(
                    &self.main_page,
                    0,
                    self.main_top,
                    self.main_page.width(),
                    self.view_h,
                )
                .to_image();
                for y in 0..self.view_h {
                    for x in 0..130 {
                        f.put_pixel(x, y, *self.panel_page.get_pixel(x, self.panel_top + y));
                    }
                    // Panel divider + quiet margin around x=130..140
                    for x in 130..142 {
                        f.put_pixel(x, y, Rgba([235, 235, 238, 255]));
                    }
                }
                Some(f)
            }
        }

        let mut target = PanelTarget {
            main_page: main_page.clone(),
            panel_page: panel_page.clone(),
            main_top: 0,
            panel_top: 0,
            view_h: 480,
        };
        let out = run_traninc(&mut target, &instant_options(), &AtomicBool::new(false), |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
        let img = out.image.expect("stitched with independent panel");
        assert_eq!(img.height(), 1400);
        // Main content at y=700 matches original page.
        assert_eq!(*img.get_pixel(400, 700), *main_page.get_pixel(400, 700));
        // Panel area at top (y=100) shows first view of panel; below first view (y=800) it is filled with
        // plain background (not repeated stuttering thumbnails!).
        assert_eq!(*img.get_pixel(50, 100), *panel_page.get_pixel(50, 100));
        assert_eq!(*img.get_pixel(50, 800), *img.get_pixel(50, 820));
    }

    #[test]
    fn trailing_blank_stretch_is_rolled_back_when_nothing_follows() {
        // Content at 0..600, followed by a blank white area 600..1100 and then end of page.
        let mut page = textured_page(600, 1100);
        overlay_rect(&mut page, 0, 600, 600, 500, Rgba([255, 255, 255, 255]));
        let mut target = MockTarget::from_page(page, 450, 150);
        let out = run_traninc(&mut target, &instant_options(), &AtomicBool::new(false), |_| {});
        assert_eq!(out.status, ScrollingStatus::Successful);
        assert_eq!(out.end_reason, ScrollingEndReason::EndOfPage);
        let img = out.image.expect("rolled back trailing blank stretch");
        // Should NOT bloat to 1100 + 40 assumed steps (6000+ px); rollback keeps it bounded!
        assert!(
            img.height() <= 1600,
            "trailing blank stretch should have been rolled back, got height {}",
            img.height()
        );
    }
}
