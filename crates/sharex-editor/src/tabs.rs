//! One editor window for every capture and file. Each tab owns its task continuation.
use crate::tab_tools::Paper;
use crate::{
    EditorConfig, EditorView, editor_window_options, surface,
    tab_tools::{self, Mode, Options},
    view::TaskCallback,
};
use gpui::component::input::{Input, InputState};
use gpui::{prelude::FluentBuilder, *};
use image::RgbaImage;
use sharex_annotate::EditorOptions;
use sharex_ui::{Theme, hsla, window_place::TargetScreen};
use std::{path::PathBuf, sync::Arc};

pub const HEIGHT: f32 = 46.;
/// Keep action identifiers and user-entered captions independent of the UI language.
pub(crate) fn trx(en: &str) -> &str {
    if !sharex_l10n::language().starts_with("vi") {
        return en;
    }
    match en {
        "Capture" => "Ảnh chụp",
        "Image" => "Ảnh",
        "Expected | Actual" => "Mong đợi | Thực tế",
        "Before | After" => "Trước | Sau",
        "Design | Actual" => "Thiết kế | Thực tế",
        "Actual | Expected" => "Thực tế | Mong đợi",
        "Tab names" => "Tên thẻ",
        "Custom" => "Tùy chỉnh",
        "Options" => "Tùy chọn",
        "Layout" => "Bố cục",
        "Side by side (horizontal)" => "Đặt cạnh nhau (ngang)",
        "Stacked (vertical)" => "Xếp chồng (dọc)",
        "Spacing" => "Khoảng cách",
        "Spacing (px)" => "Khoảng cách (px)",
        "Margin" => "Lề",
        "Margin (px)" => "Lề (px)",
        "Titles" => "Tiêu đề",
        "Title" => "Tiêu đề",
        "Combine" => "Ghép ảnh",
        "Add..." => "Thêm...",
        "Add at least one image." => "Thêm ít nhất một ảnh.",
        "image" => "ảnh",
        "images" => "ảnh",
        "Drag to arrange the order. Ctrl/Shift+click selects several; right-click for more." => {
            "Kéo để sắp xếp thứ tự. Ctrl/Shift+nhấp để chọn nhiều; nhấp phải để xem thêm."
        }
        "Remove Unselected Images" => "Bỏ các ảnh không chọn",
        "Number images (1, 2, 3...)" => "Đánh số ảnh (1, 2, 3...)",
        "Soft drop shadow behind every image" => "Đổ bóng mềm phía sau mỗi ảnh",
        "Scale the larger images down to the smallest one so they line up (never scales up)" => {
            "Thu nhỏ ảnh lớn hơn về kích thước ảnh nhỏ nhất để thẳng hàng (không phóng to)"
        }
        "Click preview to zoom" => "Nhấp vào bản xem trước để phóng to",
        "Processing..." => "Đang xử lý...",
        "Tolerance %" => "Dung sai %",
        "Min. area" => "Diện tích tối thiểu",
        "Move X" => "Dịch X",
        "Opacity %" => "Độ mờ %",
        "Spacing and margin must be 0–500 px." => "Khoảng cách và lề phải từ 0 đến 500 px.",
        "Use tolerance 0–50, area 1–10000, offsets ±5000 and opacity 0–100." => {
            "Dung sai 0–50, diện tích 1–10000, độ dịch ±5000 và độ mờ 0–100."
        }
        "Selected images exceed 120 megapixels" => "Tổng ảnh đã chọn vượt quá 120 triệu điểm ảnh.",
        "Could not open the selected image." => "Không mở được ảnh đã chọn.",
        "Cancel" => "Hủy",
        "Save images before closing the editor?" => "Lưu ảnh trước khi đóng trình chỉnh sửa?",
        "Save all" => "Lưu tất cả",
        "Saving" => "Đang lưu",
        "Saving stopped. All tabs are still open." => "Đã dừng lưu. Tất cả thẻ vẫn đang mở.",
        "Discard all" => "Bỏ tất cả",
        "Preparing images…" => "Đang xử lý ảnh…",
        "Back to options" => "Quay lại tùy chọn",
        "Open result in new tab" => "Mở kết quả trong thẻ mới",
        "Combine images" => "Ghép ảnh",
        "Ctrl/Shift+click to select, drag to reorder, right-click for more" => {
            "Ctrl/Shift+bấm để chọn nhiều, kéo để xếp, bấm phải để xem thêm"
        }
        "Remove" => "Bỏ ảnh",
        "Remove unselected" => "Bỏ ảnh không chọn",
        "Select all" => "Chọn tất cả",
        "Rename title" => "Đổi tiêu đề",
        "Restore images" => "Khôi phục ảnh",
        "Compare images · 1 Expected    2 Actual" => "So sánh ảnh · 1 Mong đợi    2 Thực tế",
        "Compare images · 1 Before    2 After" => "So sánh ảnh · 1 Trước    2 Sau",
        "Compare images · 1 Design    2 Actual" => "So sánh ảnh · 1 Thiết kế    2 Thực tế",
        "Horizontal" => "Ngang",
        "Vertical" => "Dọc",
        "Resize to match" => "Cùng kích thước",
        "Same height" => "Cùng chiều cao",
        "Same width" => "Cùng chiều rộng",
        "Shadow" => "Đổ bóng",
        "Show titles" => "Hiện tiêu đề",
        "Number images" => "Đánh số",
        "Highlight" => "Tô sáng",
        "Overlay" => "Chồng ảnh",
        "Difference" => "Sai khác",
        "Ignore 1 px shifts" => "Bỏ qua lệch 1 px",
        "Fade unchanged" => "Làm mờ phần giống nhau",
        "Boxes" => "Khoanh vùng",
        "Side by side" => "Đặt cạnh nhau",
        "Pair" => "Ảnh đối chiếu",
        "⇅ Swap" => "⇅ Đảo ảnh",
        "Reset" => "Đặt lại",
        "Fit width" => "Vừa chiều rộng",
        "Fit window" => "Vừa cửa sổ",
        "Next difference ▶" => "Khác biệt tiếp ▶",
        "Next difference (F3 or N)" => "Khác biệt tiếp (F3 hoặc N)",
        "Previous difference (Shift+F3)" => "Khác biệt trước (Shift+F3)",
        "Open boxed pair" => "Mở cặp ảnh khoanh vùng",
        "After scaling" => "Sau khi đổi kích thước",
        "Different sizes · Only the overlap is compared" => {
            "Khác kích thước · Chỉ so sánh phần giao nhau"
        }
        "Close tab (Ctrl+W)" => "Đóng thẻ (Ctrl+W)",
        "Wheel to pan · Shift for horizontal" => "Cuộn để di chuyển · Giữ Shift để cuộn ngang",
        "No overlap. Reset or auto align." => "Ảnh không giao nhau. Hãy đặt lại hoặc tự căn chỉnh.",
        "Auto align" => "Tự căn chỉnh",
        "Aligning…" => "Đang căn chỉnh…",
        "✓ No differences" => "✓ Không có khác biệt",
        "area differs" => "vùng khác biệt",
        "areas differ" => "vùng khác biệt",
        "Check alignment, widths or tolerance." => "Kiểm tra căn chỉnh, chiều rộng hoặc dung sai.",
        "Match widths" => "Cùng chiều rộng",
        "Background" => "Nền",
        "White" => "Trắng",
        "Light gray" => "Xám nhạt",
        "Dark" => "Tối",
        "Transparent" => "Trong suốt",
        "Select at least two images." => "Chọn ít nhất hai ảnh.",
        "Select two images." => "Chọn hai ảnh.",
        "Add files…" => "Thêm tệp…",
        "Preview" => "Xem trước",
        "≠  Compare…" => "≠  So sánh…",
        "⧉  Combine…" => "⧉  Ghép ảnh…",
        "Copy" => "Sao chép",
        "Canvas is too large" => "Khung ảnh quá lớn",
        "Combined" => "Ảnh ghép",
        "Output exceeds the 120 megapixel limit." => "Ảnh kết quả vượt quá 120 triệu điểm ảnh.",
        "Select at least two valid images." => "Chọn ít nhất hai ảnh hợp lệ.",
        "Select exactly two images." => "Chỉ chọn hai ảnh.",
        "Left" => "Trái",
        "Expand the canvas to the left" => "Mở rộng vùng vẽ sang trái",
        _ => en,
    }
}
#[derive(Default)]
struct Shared(Option<WindowHandle<Tabs>>);
impl Global for Shared {}

/// The capture app owns the commands and menus. The editor only hosts their view.
#[derive(Default)]
struct Header {
    draw: Option<fn(&mut Window, &mut App) -> AnyElement>,
    changed: Option<fn(&mut App)>,
}
impl Global for Header {}
pub fn editor_handle(cx: &mut App) -> Option<AnyWindowHandle> {
    cx.default_global::<Shared>().0.map(Into::into)
}
pub fn set_editor_header(
    draw: Option<fn(&mut Window, &mut App) -> AnyElement>,
    changed: Option<fn(&mut App)>,
    cx: &mut App,
) {
    *cx.default_global::<Header>() = Header { draw, changed };
    if let Some(h) = cx.default_global::<Shared>().0 {
        let _ = h.update(cx, |_, _, cx| cx.notify());
    }
}
fn window_changed(cx: &mut App) {
    if let Some(changed) = cx.default_global::<Header>().changed {
        cx.defer(changed);
    }
}
struct Request {
    image: RgbaImage,
    path: Option<PathBuf>,
    options: EditorOptions,
    config: EditorConfig,
    done: Option<TaskCallback>,
    label: Option<String>,
}
struct Tab {
    view: Entity<EditorView>,
    thumb: Arc<RenderImage>,
    label: String,
    image: sharex_render::ImageKey,
}
struct SaveBatch {
    ticket: u64,
    ids: Vec<EntityId>,
    next: usize,
}

struct Tabs {
    generation: u64,
    rendering: bool,
    debounce: Option<Task<()>>,
    preview_delay: std::time::Duration,
    tabs: Vec<Tab>,
    active: usize,
    serial: usize,
    scroll: ScrollHandle,
    reveal: bool,
    strip_layout: Option<(Pixels, bool, String)>,
    prompt: bool,
    saving_all: Option<SaveBatch>,
    tools: Option<Tools>,
    focus: FocusHandle,
    busy: bool,
    error: Option<String>,
}
#[derive(Clone)]
struct SourceDrag(usize);
struct DragThumb(Arc<RenderImage>);
impl Render for DragThumb {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        img(ImageSource::Render(self.0.clone()))
            .w(px(66.))
            .h(px(48.))
    }
}

struct Preview {
    image: Arc<RenderImage>,
    dimensions: (u32, u32),
    label: String,
    result: Request,
    stats: tab_tools::Comparison,
    region: Option<usize>,
    detail: Option<(Arc<RenderImage>, u32, u32, u32, u32)>,
}

impl Preview {
    fn reset_detail(&mut self, w: &mut Window) {
        if let Some((old, ..)) = self.detail.take() {
            let _ = w.drop_image(old);
        }
    }
    // Upload only the visible full-resolution area. A long capture can be
    // substantially larger than the maximum texture size.
    fn inspect(&mut self, w: &mut Window, step: i32, pan: (i32, i32)) {
        let size = w.viewport_size();
        let scale = w.scale_factor();
        let (width, height) = self.dimensions;
        let vw = (((f32::from(size.width) - 68.).max(1.) * scale) as u32)
            .clamp(1, 4096)
            .min(width);
        let vh = (((f32::from(size.height) - 174.).max(1.) * scale) as u32)
            .clamp(1, 4096)
            .min(height);
        let (x, y) = if step != 0 && !self.stats.centers.is_empty() {
            let n = self.stats.centers.len() as i32;
            let current = self
                .region
                .map(|i| i as i32)
                .unwrap_or(if step > 0 { -1 } else { 0 });
            let index = (current + step).rem_euclid(n) as usize;
            self.region = Some(index);
            let (x, y) = self.stats.centers[index];
            (x.saturating_sub(vw / 2), y.saturating_sub(vh / 2))
        } else if let Some((_, x, y, old_width, old_height)) = &self.detail {
            // Keep the same source pixel at the center when the viewport
            // gains or loses device pixels across a DPI boundary.
            (
                x.saturating_add_signed(pan.0.saturating_add((*old_width as i32 - vw as i32) / 2)),
                y.saturating_add_signed(pan.1.saturating_add((*old_height as i32 - vh as i32) / 2)),
            )
        } else {
            (0, 0)
        };
        let (x, y) = (x.min(width - vw), y.min(height - vh));
        if let Some((_, old_x, old_y, old_w, old_h)) = &self.detail
            && (x, y, vw, vh) == (*old_x, *old_y, *old_w, *old_h)
        {
            return;
        }
        self.reset_detail(w);
        let image = surface::render_image(&self.result.image, x, y, vw, vh);
        self.detail = Some((image, x, y, vw, vh));
    }
}
/// Avalonia's DownOnly preview uses a bitmap sized at the display DPI.
fn preview_scale(width_ratio: f32, height_ratio: f32, dpi_scale: f32) -> f32 {
    width_ratio.min(height_ratio).min(1. / dpi_scale)
}

fn input(value: impl Into<String>, w: &mut Window, cx: &mut Context<Tabs>) -> Entity<InputState> {
    let text = value.into();
    let state = cx.new(|cx| InputState::new(w, cx).default_value(text));
    cx.subscribe(
        &state,
        |_, _, event: &gpui::component::input::InputEvent, cx| {
            if matches!(event, gpui::component::input::InputEvent::Change) {
                cx.notify();
            }
        },
    )
    .detach();
    state
}
fn field(s: &Entity<InputState>, width: f32, p: &sharex_theme::Palette) -> impl IntoElement {
    sharex_ui::form::text_box_frame(true, p)
        .flex_none()
        .w(px(width))
        .h(px(30.))
        .child(sharex_ui::text_menu::input(
            Input::new(s).appearance(false).px_0(),
            s,
        ))
}
const PRESETS: [(&str, [&str; 2]); 5] = [
    ("Expected | Actual", ["Expected", "Actual"]),
    ("Before | After", ["Before", "After"]),
    ("Design | Actual", ["Design", "Actual"]),
    ("Actual | Expected", ["Actual", "Expected"]),
    ("Tab names", ["", ""]),
];
const COMBINE_TITLE_PRESETS: [(&str, [&str; 2]); 6] = [
    ("Expected | Actual", ["Expected", "Actual"]),
    ("Before | After", ["Before", "After"]),
    ("Design | Actual", ["Design", "Actual"]),
    ("Actual | Expected", ["Actual", "Expected"]),
    ("Tab names", ["", ""]),
    ("Custom", ["", ""]),
];
const CUSTOM_PRESET_INDEX: usize = COMBINE_TITLE_PRESETS.len() - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CombineCombo {
    Layout,
    Background,
    Titles,
}
#[derive(PartialEq, Eq)]
struct PreviewKey {
    options: Options,
    sources: Vec<usize>,
    values: Vec<SharedString>,
}
#[derive(Clone, Copy)]
enum StripAction {
    All,
    Remove,
    Keep,
    Rename,
    Left,
    Right,
    Restore,
}

struct ExtraSource {
    name: String,
    image: Arc<RgbaImage>,
    thumb: Arc<RenderImage>,
}

struct Tools {
    key: Option<PreviewKey>,
    scaling_suggested: bool,
    expanded: bool,
    fit_width: bool,
    titles: Vec<Entity<InputState>>,
    preset_texts: Vec<String>,
    title_preset: usize,
    open_combo: Option<CombineCombo>,
    fields: Vec<(&'static str, Entity<InputState>)>,
    preview: Option<Preview>,
    // Combine renders all the sources in selected, regardless of which cards
    // are marked for a group operation. Compare uses selected as its pair.
    selected: Vec<usize>,
    marked: Vec<usize>,
    anchor: Option<usize>,
    menu: Option<Point<Pixels>>,
    extras: Vec<ExtraSource>,
    strip: ScrollHandle,
    options: Options,
}

impl Tools {
    fn mark(&mut self, i: usize, ctrl: bool, shift: bool) {
        self.menu = None;
        if shift
            && let Some(a) = self
                .anchor
                .and_then(|id| self.selected.iter().position(|&x| x == id))
            && let Some(b) = self.selected.iter().position(|&x| x == i)
        {
            if !ctrl {
                self.marked.clear();
            }
            for &id in &self.selected[a.min(b)..=a.max(b)] {
                if !self.marked.contains(&id) {
                    self.marked.push(id);
                }
            }
            return;
        }
        self.anchor = Some(i);
        if !ctrl {
            self.marked.clear();
        }
        if let Some(j) = self.marked.iter().position(|&id| id == i) {
            self.marked.remove(j);
        } else {
            self.marked.push(i);
        }
    }

    fn drag_group(&mut self, from: usize, to: usize) {
        let id = self.selected[from];
        if !self.marked.contains(&id) {
            self.mark(id, false, false);
        }
        if self.marked.contains(&self.selected[to]) {
            return;
        }
        let dest = self.selected[..to + usize::from(from < to)]
            .iter()
            .filter(|id| !self.marked.contains(id))
            .count();
        let moving: Vec<_> = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.marked.contains(id))
            .collect();
        self.selected.retain(|id| !self.marked.contains(id));
        self.selected.splice(dest..dest, moving);
        self.strip.scroll_to_item(dest);
    }

    fn strip_action(&mut self, action: StripAction, w: &mut Window, cx: &mut Context<Tabs>) {
        self.menu = None;
        match action {
            StripAction::All => self.marked.clone_from(&self.selected),
            StripAction::Remove | StripAction::Keep => {
                if self.marked.is_empty() {
                    return;
                }
                let keep = matches!(action, StripAction::Keep);
                let first = self
                    .selected
                    .iter()
                    .position(|id| self.marked.contains(id))
                    .unwrap_or_default();
                self.selected.retain(|id| self.marked.contains(id) == keep);
                if !keep {
                    self.marked.clear();
                    self.anchor = None;
                    if let Some(&next) = self.selected.get(first).or_else(|| self.selected.last()) {
                        self.mark(next, false, false);
                    }
                }
            }
            StripAction::Left | StripAction::Right => {
                let right = matches!(action, StripAction::Right);
                let n = self.selected.len();
                for k in 1..n {
                    let (a, b) = if right {
                        (n - k - 1, n - k)
                    } else {
                        (k, k - 1)
                    };
                    if self.marked.contains(&self.selected[a])
                        && !self.marked.contains(&self.selected[b])
                    {
                        self.selected.swap(a, b);
                    }
                }
                let mut positions = self
                    .selected
                    .iter()
                    .enumerate()
                    .filter(|(_, id)| self.marked.contains(id));
                if let Some((pos, _)) = if right {
                    positions.next_back()
                } else {
                    positions.next()
                } {
                    self.strip.scroll_to_item(pos);
                }
            }
            StripAction::Restore => {
                for id in 0..self.titles.len() {
                    if !self.selected.contains(&id) {
                        self.selected.push(id);
                    }
                }
            }
            StripAction::Rename => {
                if let &[id] = self.marked.as_slice()
                    && self.options.captions
                {
                    self.titles[id].update(cx, |s, cx| {
                        s.focus(w, cx);
                        s.select_all(w, cx);
                    });
                }
            }
        }
        cx.notify();
    }

    fn new_pair(&mut self, tabs: &[Tab], w: &mut Window, cx: &mut Context<Tabs>) {
        if self.options.mode == Mode::Combine {
            return;
        }
        self.reset_alignment(w, cx);
        let &[a, b] = self.selected.as_slice() else {
            return;
        };
        let width = |i: usize| u64::from(tabs[i].view.read(cx).editor.document.width());
        let (a, b) = (width(a), width(b));
        let scaled = a.max(b) * 10 >= a.min(b) * 14;
        // Preserve manual thresholds when replacing a source with another
        // of the same scale class, just like CompareTabsWindow.SuggestScaling.
        if self.scaling_suggested == scaled {
            return;
        }
        self.scaling_suggested = scaled;
        self.options.resize = scaled;
        self.options.antialias = scaled;
        self.fields[0].1.update(cx, |s, cx| {
            s.set_value(if scaled { "25" } else { "10" }, w, cx)
        });
        self.fields[1].1.update(cx, |s, cx| {
            s.set_value(if scaled { "30" } else { "4" }, w, cx)
        });
    }

    fn reset_alignment(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        self.options.align = false;
        for (_, field) in &self.fields[2..4] {
            field.update(cx, |s, cx| s.set_value("0", w, cx));
        }
    }

    fn swap_pair(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        if self.selected.len() != 2 || self.options.mode == Mode::Combine {
            return;
        }
        self.selected.swap(0, 1);
        for (_, field) in &self.fields[2..4] {
            let value = field
                .read(cx)
                .value()
                .trim()
                .parse::<i64>()
                .ok()
                .and_then(i64::checked_neg)
                .unwrap_or_default();
            field.update(cx, |s, cx| s.set_value(value.to_string(), w, cx));
        }
    }

    fn is_custom_preset(&self) -> bool {
        self.title_preset >= CUSTOM_PRESET_INDEX
    }

    fn sync_custom_preset(&mut self, cx: &App) {
        if self.options.mode != Mode::Combine || self.is_custom_preset() {
            return;
        }
        let edited = self.selected.iter().any(|&id| {
            let expected = self.preset_texts.get(id).map(String::as_str).unwrap_or("");
            self.titles[id].read(cx).value().as_ref() != expected
        });
        if edited {
            self.title_preset = CUSTOM_PRESET_INDEX;
        }
    }

    fn apply_title_preset(&mut self, tabs: &[Tab], w: &mut Window, cx: &mut Context<Tabs>) {
        if self.options.mode != Mode::Combine || self.is_custom_preset() {
            return;
        }
        let (preset_name, values) = COMBINE_TITLE_PRESETS[self.title_preset];
        let use_tab_names = preset_name == "Tab names";
        for (pos, &id) in self.selected.iter().enumerate() {
            let card_name = if let Some(tab) = tabs.get(id) {
                title(tab, cx).trim_start_matches("• ").to_owned()
            } else {
                self.extras[id - tabs.len()].name.clone()
            };
            let text = if use_tab_names {
                card_name
            } else {
                values
                    .get(pos)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or(card_name)
            };
            if let Some(slot) = self.preset_texts.get_mut(id) {
                *slot = text.clone();
            }
            self.titles[id].update(cx, |s, cx| s.set_value(text, w, cx));
        }
    }

    fn after_list_changed(&mut self, tabs: &[Tab], w: &mut Window, cx: &mut Context<Tabs>) {
        if !self.is_custom_preset() {
            self.apply_title_preset(tabs, w, cx);
        }
    }

    fn key(&self, cx: &App) -> PreviewKey {
        let mut values: Vec<_> = self
            .fields
            .iter()
            .map(|(_, field)| field.read(cx).value())
            .collect();
        if self.options.captions {
            values.extend(
                self.selected
                    .iter()
                    .map(|&i| self.titles[i].read(cx).value()),
            );
        }
        PreviewKey {
            options: self.options,
            sources: self.selected.clone(),
            values,
        }
    }
}

pub fn open(
    image: RgbaImage,
    path: Option<PathBuf>,
    options: EditorOptions,
    config: EditorConfig,
    screen: Option<TargetScreen>,
    done: Option<TaskCallback>,
    cx: &mut App,
) -> Task<anyhow::Result<AnyWindowHandle>> {
    let request = Request {
        image,
        path,
        options,
        config,
        done,
        label: None,
    };
    let existing = cx.default_global::<Shared>().0;
    if let Some(handle) = existing.filter(|h| h.update(cx, |_, w, _| w.activate_window()).is_ok()) {
        let result = handle
            .update(cx, |tabs, w, cx| tabs.add(request, w, cx))
            .map(|_| handle.into());
        return Task::ready(result);
    }
    let pending = sharex_ui::single_window::begin_awaiting(
        "traninc editor",
        cx,
        request,
        |request, h: &WindowHandle<Tabs>, cx| {
            let _ = h.update(cx, |tabs, w, cx| tabs.add(request, w, cx));
        },
    );
    let (pending, request) = match pending {
        Ok(v) => v,
        Err(joined) => return cx.spawn(async move |_| joined.await.map(Into::into)),
    };
    let (options, state) = editor_window_options(&request.options, screen, cx);
    let opening = cx.open_window(options, move |w, cx| {
        let root = cx.new(Tabs::new);
        let view = root.downgrade();
        w.observe_window_visibility(move |_, _, cx| {
            let _ = view.update(cx, |_, cx| cx.notify());
        })
        .detach();
        root.update(cx, |tabs, cx| {
            tabs.add(request, w, cx);
            EditorView::watch_window_state(&tabs.tabs[0].view, state.maximized, w, cx);
        });
        let weak = root.downgrade();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |tabs, cx| tabs.close_all(false, w, cx))
                .unwrap_or(true)
        });
        root
    });
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            if let Ok(h) = &result {
                cx.default_global::<Shared>().0 = Some(*h);
                window_changed(cx);
            }
            pending.finish(&result, cx);
            result.map(Into::into)
        })
    })
}

// Saving to a known path can complete synchronously. Defer the next tab until
// both the current EditorView and the parent window have finished updating.
pub(crate) fn save_finished(ticket: u64, id: EntityId, ok: bool, w: &Window, cx: &mut App) {
    let Some(h) = w.window_handle().downcast::<Tabs>() else {
        return;
    };
    cx.defer(move |cx| {
        let _ = h.update(cx, |tabs, w, cx| tabs.saved_one(ticket, id, ok, w, cx));
    });
}

pub fn dismiss(id: EntityId, w: &Window, cx: &mut App) {
    let Some(h) = w.window_handle().downcast::<Tabs>() else {
        return;
    };
    cx.defer(move |cx| {
        let _ = h.update(cx, |tabs, w, cx| {
            if let Some(i) = tabs.tabs.iter().position(|t| t.view.entity_id() == id) {
                tabs.saving_all = None;
                tabs.prompt = false;
                let old = tabs.tabs.remove(i);
                old.view.update(cx, |v, _| v.suspend(w));
                let _ = w.drop_image(old.thumb);
                tabs.clear_preview(w);
                tabs.dismiss_tools(w, cx);
                if tabs.tabs.is_empty() {
                    cx.default_global::<Shared>().0 = None;
                    window_changed(cx);
                    w.remove_window();
                } else {
                    let next = if i < tabs.active {
                        tabs.active - 1
                    } else {
                        tabs.active.min(tabs.tabs.len() - 1)
                    };
                    tabs.active = next;
                    tabs.select(next, w, cx);
                }
            }
        });
    });
}

pub fn cycle(back: bool, w: &Window, cx: &mut App) {
    let Some(h) = w.window_handle().downcast::<Tabs>() else {
        return;
    };
    cx.defer(move |cx| {
        let _ = h.update(cx, |tabs, w, cx| {
            let n = tabs.tabs.len();
            if n > 1 && tabs.tools.is_none() && !tabs.prompt {
                tabs.select((tabs.active + if back { n - 1 } else { 1 }) % n, w, cx);
            }
        });
    });
}

pub(crate) fn load_new(
    image: RgbaImage,
    path: Option<PathBuf>,
    options: EditorOptions,
    mut config: EditorConfig,
    w: &Window,
    cx: &mut App,
) {
    let Some(h) = w.window_handle().downcast::<Tabs>() else {
        return;
    };
    config.show_start_screen = false;
    config.open_background_panel = false;
    cx.defer(move |cx| {
        let _ = h.update(cx, |tabs, w, cx| {
            tabs.add(
                Request {
                    image,
                    path,
                    options,
                    config,
                    done: None,
                    label: None,
                },
                w,
                cx,
            )
        });
    });
}

fn thumbnail(image: &RgbaImage) -> Arc<RenderImage> {
    // Twice C# CombineTabsWindow's 164x112 card thumbnail so cards stay sharp at 125%-200% DPI.
    const W: u32 = 328;
    const H: u32 = 224;
    let scale = (W as f64 / image.width().max(1) as f64).min(H as f64 / image.height().max(1) as f64);
    let small = image::imageops::thumbnail(
        image,
        ((image.width() as f64 * scale).round() as u32).max(1),
        ((image.height() as f64 * scale).round() as u32).max(1),
    );
    let mut thumb = RgbaImage::new(W, H);
    image::imageops::replace(
        &mut thumb,
        &small,
        ((W - small.width()) / 2) as i64,
        ((H - small.height()) / 2) as i64,
    );
    surface::render_image(&thumb, 0, 0, thumb.width(), thumb.height())
}

impl Tabs {
    fn new(cx: &mut Context<Self>) -> Self {
        Tabs {
            generation: 0,
            rendering: false,
            debounce: None,
            preview_delay: std::time::Duration::from_millis(180),
            tabs: vec![],
            active: 0,
            serial: 0,
            scroll: ScrollHandle::new(),
            reveal: true,
            strip_layout: None,
            prompt: false,
            saving_all: None,
            tools: None,
            focus: cx.focus_handle(),
            busy: false,
            error: None,
        }
    }

    fn add(&mut self, r: Request, w: &mut Window, cx: &mut Context<Self>) {
        self.saving_all = None;
        self.prompt = false;
        self.clear_preview(w);
        self.dismiss_tools(w, cx);
        self.error = None;
        self.serial += 1;
        let generated = r.label.is_some();
        let label = r.label.unwrap_or_else(|| {
            format!(
                "{} {}",
                trx(if r.done.is_some() { "Capture" } else { "Image" }),
                self.serial
            )
        });
        let thumb = thumbnail(&r.image);
        let view = cx.new(|cx| {
            let mut v = EditorView::new(r.image, r.options, r.config, cx);
            v.tabbed = true;
            v.generated = generated;
            // Screen captures need the same file menu and insert placement choices as files.
            v.config.show_file_menu = true;
            v.empty_tab = v.config.show_start_screen;
            let o = &mut v.editor.options;
            // The C# fork keeps a crop pending until the user chooses Crop, Copy or Cancel.
            if o.other
                .get("QuickCropConfirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
            {
                o.quick_crop = false;
            }
            if o.canvas_fill_color == sharex_annotate::Rgba8::TRANSPARENT {
                o.canvas_fill_color = sharex_annotate::Rgba8::WHITE;
            }
            o.apply_traninc_text_style();
            v.task = r.done;
            if let Some(p) = &r.path {
                v.remember_recent(p);
            }
            v.file_path = r.path;
            if v.config.show_start_screen {
                v.open_start_screen(cx);
            }
            if v.config.open_background_panel {
                v.toggle_background_panel(cx);
            }
            v
        });
        let image = sharex_render::ImageKey::of(&view.read(cx).editor.document.image);
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.tabs.push(Tab {
            view,
            thumb,
            label,
            image,
        });
        self.select(self.tabs.len() - 1, w, cx);
    }

    fn select(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if self.active != index {
            self.tabs[self.active].view.update(cx, |v, cx| {
                v.commit_text(w, cx);
                v.suspend(w);
                v.editor.compact_inactive();
            });
        }
        self.active = index;
        let tab = &mut self.tabs[index];
        let view = tab.view.read(cx);
        if view.editor.document.loaded().is_none() {
            // Decoding restores the exact same pixels, so reuse the existing thumbnail.
            tab.image = sharex_render::ImageKey::of(&view.editor.document.image);
        }
        w.set_window_title(&view.title());
        let focus = view.focus.clone();
        w.focus(&focus, cx);
        self.reveal = true;
        cx.notify();
    }

    fn close_tab(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.select(i, w, cx);
        self.tabs[i].view.update(cx, |v, cx| {
            v.commit_text(w, cx);
            if v.empty_tab && !v.is_dirty() {
                v.close_now(w, cx);
            } else {
                v.request_close(w, cx);
            }
        });
    }

    fn start_save_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_all.is_some() || !self.prompt {
            return;
        }
        let ids = self
            .tabs
            .iter()
            .filter_map(|t| {
                let v = t.view.read(cx);
                (v.is_dirty() || (v.task.is_some() && v.file_path.is_none()))
                    .then_some(t.view.entity_id())
            })
            .collect();
        self.generation += 1;
        self.error = None;
        self.saving_all = Some(SaveBatch {
            ticket: self.generation,
            ids,
            next: 0,
        });
        self.save_next(w, cx);
    }

    fn save_next(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = &self.saving_all else {
            return;
        };
        let ticket = batch.ticket;
        if let Some(&id) = batch.ids.get(batch.next)
            && let Some(index) = self.tabs.iter().position(|t| t.view.entity_id() == id)
        {
            self.select(index, w, cx);
            w.focus(&self.focus, cx);
            self.tabs[index]
                .view
                .update(cx, |v, cx| v.save_for_close_all(ticket, w, cx));
            cx.notify();
            return;
        }
        self.saving_all = None;
        if self.tabs.iter().any(|t| t.view.read(cx).is_dirty()) {
            self.error = Some("Saving stopped. All tabs are still open.".into());
            cx.notify();
        } else if self.close_all(true, w, cx) {
            w.remove_window();
        }
    }

    fn saved_one(
        &mut self,
        ticket: u64,
        id: EntityId,
        ok: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(batch) = &mut self.saving_all else {
            return;
        };
        if batch.ticket != ticket || batch.ids.get(batch.next) != Some(&id) {
            return;
        }
        if !ok {
            self.saving_all = None;
            self.error = Some("Saving stopped. All tabs are still open.".into());
            w.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        batch.next += 1;
        self.save_next(w, cx);
    }

    fn close_all(&mut self, confirmed: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.saving_all.is_some() {
            return false;
        }
        if !confirmed && let Some(tab) = self.tabs.get(self.active) {
            tab.view.update(cx, |v, cx| v.commit_text(w, cx));
        }
        if !confirmed
            && self.tabs.iter().any(|t| {
                let v = t.view.read(cx);
                v.editor.options.show_exit_confirmation
                    && (v.is_dirty() || v.editor.editing_text().is_some() || v.task.is_some())
            })
        {
            self.clear_preview(w);
            self.dismiss_tools(w, cx);
            self.error = None;
            self.prompt = true;
            w.focus(&self.focus, cx);
            cx.notify();
            return false;
        }
        for tab in &self.tabs {
            tab.view.update(cx, |v, cx| {
                v.hand_back_options(w, cx);
                if let Some(done) = v.task.take() {
                    cx.defer(move |cx| done(None, cx));
                }
            });
        }
        cx.default_global::<Shared>().0 = None;
        window_changed(cx);
        true
    }

    fn cancel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_all.is_some() {
            return;
        }
        self.prompt = false;
        self.clear_preview(w);
        self.dismiss_tools(w, cx);
        self.error = None;
        self.select(self.active, w, cx);
    }

    fn show_tools(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        self.tabs[self.active]
            .view
            .update(cx, |v, cx| v.commit_text(w, cx));
        let mut selected: Vec<_> = (0..self.tabs.len()).collect();
        if mode != Mode::Combine && selected.len() >= 2 {
            selected = vec![self.active.checked_sub(1).unwrap_or(1), self.active];
        }
        let params: &[(&str, &str)] = if mode == Mode::Combine {
            &[("Spacing", "20"), ("Margin", "20")]
        } else {
            &[
                ("Tolerance %", "10"),
                ("Min. area", "4"),
                ("Move X", "0"),
                ("Y", "0"),
                ("Opacity %", "50"),
            ]
        };
        let fields = params
            .iter()
            .map(|&(label, v)| (label, input(v, w, cx)))
            .collect();
        let title_preset = if self.tabs.len() == 2 { 0 } else { 4 };
        let mut preset_texts = Vec::with_capacity(self.tabs.len());
        let titles = (0..self.tabs.len())
            .map(|i| {
                let name = if self.tabs.len() == 2 {
                    PRESETS[0].1[i].to_string()
                } else {
                    title(&self.tabs[i], cx).trim_start_matches("• ").into()
                };
                preset_texts.push(name.clone());
                input(name, w, cx)
            })
            .collect();
        let initial_marked = if mode == Mode::Combine && !selected.is_empty() {
            vec![self.active.min(selected.len() - 1)]
        } else {
            Vec::new()
        };
        let initial_anchor = initial_marked.first().copied();
        let mut tools = Tools {
            key: None,
            scaling_suggested: false,
            expanded: false,
            fit_width: false,
            fields,
            titles,
            preset_texts,
            title_preset,
            open_combo: None,
            preview: None,
            selected,
            marked: initial_marked,
            anchor: initial_anchor,
            menu: None,
            extras: Vec::new(),
            strip: ScrollHandle::new(),
            options: Options {
                mode,
                ..Default::default()
            },
        };
        tools.new_pair(&self.tabs, w, cx);
        self.tools = Some(tools);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn inspect_difference(&mut self, step: i32, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.has_current_preview(cx) {
            return;
        }
        let Some(t) = &mut self.tools else { return };
        let Some(preview) = &mut t.preview else {
            return;
        };
        if preview.stats.centers.is_empty() {
            return;
        }
        t.expanded = true;
        preview.inspect(w, step, (0, 0));
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn open_boxed_pair(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.rendering || !self.has_current_preview(cx) {
            return;
        }
        let Some(t) = &mut self.tools else { return };
        if t.options.mode == Mode::Combine {
            return;
        }
        // Reuse the current offsets, tolerance and titles. The live comparison
        // bitmap is not the pair, so it cannot be committed as the result.
        t.options.mode = Mode::Pair;
        self.clear_preview(w);
        self.start_render(false, w, cx);
    }

    fn process(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.has_current_preview(cx) {
            if let Some(result) = self.clear_preview(w) {
                self.add(result, w, cx);
            }
            return;
        }
        self.start_render(false, w, cx);
    }

    fn has_current_preview(&self, cx: &App) -> bool {
        self.tools
            .as_ref()
            .is_some_and(|t| t.preview.is_some() && t.key.as_ref() == Some(&t.key(cx)))
    }

    // Coalesce edits into one render. Only one live job may own full-size snapshots.
    fn schedule_preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.rendering {
            return;
        }
        let Some(t) = &self.tools else { return };
        let key = t.key(cx);
        if t.key.as_ref() == Some(&key) {
            return;
        }
        self.clear_preview(w);
        self.error = None;
        self.debounce = None;
        let t = self.tools.as_mut().unwrap();
        t.key = Some(key);
        t.expanded = false;
        let min_needed = if t.options.mode == Mode::Combine { 1 } else { 2 };
        if t.selected.len() < min_needed {
            return;
        }
        let pause = cx.background_executor().timer(self.preview_delay);
        self.debounce = Some(cx.spawn_in(w, async move |this, cx| {
            pause.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                if tabs
                    .tools
                    .as_ref()
                    .is_some_and(|t| t.key.as_ref() == Some(&t.key(cx)))
                {
                    tabs.start_render(true, w, cx);
                }
            });
        }));
    }

    fn start_render(&mut self, preview: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tool) = &self.tools else { return };
        let min_needed = if tool.options.mode == Mode::Combine { 1 } else { 2 };
        if self.busy
            || self.rendering
            || tool.selected.len() < min_needed
            || (tool.options.mode != Mode::Combine && tool.selected.len() != 2)
        {
            return;
        }
        let key = tool.key(cx);
        let mut options = tool.options;
        let param = |i: usize, min: i64, max: i64| {
            tool.fields[i]
                .1
                .read(cx)
                .value()
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
        };
        let valid = if options.mode == Mode::Combine {
            if let (Some(spacing), Some(padding)) = (param(0, 0, 500), param(1, 0, 500)) {
                options.spacing = spacing as u32;
                options.padding = padding as u32;
                true
            } else {
                false
            }
        } else if let (Some(t), Some(area), Some(x), Some(y), Some(opacity)) = (
            param(0, 0, 50),
            param(1, 1, 10000),
            if options.align {
                Some(0)
            } else {
                param(2, -5000, 5000)
            },
            if options.align {
                Some(0)
            } else {
                param(3, -5000, 5000)
            },
            if options.mode == Mode::Overlay {
                param(4, 0, 100)
            } else {
                Some(50)
            },
        ) {
            options.tolerance = (t as f64 * 255. / 100.).round_ties_even() as u8;
            options.min_area = area as u32;
            options.offset = (x, y);
            options.opacity = opacity as u8;
            true
        } else {
            false
        };
        if !valid {
            self.error = Some(
                if options.mode == Mode::Combine {
                    "Spacing and margin must be 0–500 px."
                } else {
                    "Use tolerance 0–50, area 1–10000, offsets ±5000 and opacity 0–100."
                }
                .into(),
            );
            cx.notify();
            return;
        }
        let titles: Vec<String> = tool
            .selected
            .iter()
            .map(|&i| tool.titles[i].read(cx).value().chars().take(512).collect())
            .collect();
        self.error = None;
        let source = self.tabs[self.active].view.read(cx);
        let mut config = source.config.clone();
        config.show_start_screen = false;
        config.open_background_panel = false;
        let mut editor_options = source.editor.options.clone();
        editor_options.zoom_to_fit_on_open = true;
        let total: u64 = tool
            .selected
            .iter()
            .map(|&i| {
                if i >= self.tabs.len() {
                    let image = &tool.extras[i - self.tabs.len()].image;
                    return u64::from(image.width()) * u64::from(image.height());
                }
                let doc = &self.tabs[i].view.read(cx).editor.document;
                u64::from(doc.width()) * u64::from(doc.height())
            })
            .sum();
        if total > tab_tools::LIMIT {
            self.error = Some("Selected images exceed 120 megapixels".into());
            cx.notify();
            return;
        }
        let images: Vec<_> = tool
            .selected
            .iter()
            .map(|&i| {
                if i >= self.tabs.len() {
                    return tool.extras[i - self.tabs.len()].image.clone();
                }
                self.tabs[i].view.update(cx, |v, _| {
                    // Untouched sources can be shared with the worker. Repeated preview
                    // changes should not flatten every unannotated tab on the UI thread.
                    let image = if v.editor.document.annotations.is_empty()
                        && v.background_settings().is_none()
                    {
                        v.editor.document.image.clone()
                    } else {
                        Arc::new(v.exported())
                    };
                    if i != self.active {
                        v.suspend(w);
                    }
                    image
                })
            })
            .collect();
        self.generation += 1;
        let generation = self.generation;
        self.busy = !preview;
        self.rendering = true;
        self.tools.as_mut().unwrap().key = Some(key);
        cx.notify();
        let work = cx.background_executor().spawn(async move {
            let mut stats = tab_tools::Comparison::default();
            let (image, label) =
                tab_tools::render_with_regions(&images, options, &titles, &mut stats)?;
            let small = preview.then(|| {
                let ratio = (1600.0 / image.width() as f64)
                    .min(4800.0 / image.height() as f64)
                    .min((2_400_000.0 / (image.width() as f64 * image.height() as f64)).sqrt())
                    .min(1.);
                let width = ((image.width() as f64 * ratio).round() as u32).max(1);
                let height = ((image.height() as f64 * ratio).round() as u32).max(1);
                image::imageops::thumbnail(&image, width, height)
            });
            Ok::<_, &'static str>((image, label, small, stats))
        });
        cx.spawn_in(w, async move |this, cx| {
            let output = work.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.rendering = false;
                tabs.busy = false;
                if tabs.tools.is_none() {
                    tabs.compact_inactive(cx);
                }
                cx.notify();
                if tabs.generation != generation
                    || !tabs
                        .tools
                        .as_ref()
                        .is_some_and(|t| t.key.as_ref() == Some(&t.key(cx)))
                {
                    return;
                }
                match output {
                    Ok((image, label, small, stats)) => {
                        let label = match label.split_once(" · ") {
                            Some((kind, details)) => format!("{} · {details}", trx(kind)),
                            None => label,
                        };
                        let dimensions = image.dimensions();
                        let result = Request {
                            image,
                            options: editor_options,
                            config,
                            path: None,
                            done: None,
                            label: Some(label.clone()),
                        };
                        if let Some(small) = small {
                            if let Some(tool) = &mut tabs.tools {
                                // TRANINC writes the estimated translation back into X/Y.
                                // Further edits use these absolute offsets without re-aligning.
                                if tool.options.align {
                                    tool.options.align = false;
                                    for (i, v) in
                                        [stats.offset.0, stats.offset.1].into_iter().enumerate()
                                    {
                                        tool.fields[2 + i]
                                            .1
                                            .update(cx, |s, cx| s.set_value(v.to_string(), w, cx));
                                    }
                                    tool.key = Some(tool.key(cx));
                                }
                                let image = surface::render_image(
                                    &small,
                                    0,
                                    0,
                                    small.width(),
                                    small.height(),
                                );
                                tool.preview = Some(Preview {
                                    stats,
                                    detail: None,
                                    region: None,
                                    image,
                                    dimensions,
                                    label,
                                    result,
                                });
                                cx.notify();
                            }
                        } else {
                            tabs.add(result, w, cx);
                        }
                    }
                    Err(message) => {
                        tabs.error = Some(message.into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}
fn button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    chosen: bool,
    p: &sharex_theme::Palette,
) -> Stateful<Div> {
    let hover = hsla(if chosen {
        p.accent_light1
    } else {
        p.control_background_hover
    });
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .px(px(11.))
        .h(px(30.))
        .rounded(px(5.))
        .whitespace_nowrap()
        .bg(hsla(if chosen {
            p.accent
        } else {
            p.control_background
        }))
        .text_color(hsla(if chosen { p.accent_foreground } else { p.text }))
        .hover(move |s| s.bg(hover))
        .child({
            let label: SharedString = text.into();
            trx(&label).to_string()
        })
}

fn preview(tab: &Tab) -> impl IntoElement {
    img(ImageSource::Render(tab.thumb.clone()))
        .w(px(44.))
        .h(px(32.))
        .rounded(px(3.))
        .flex_none()
}
fn title(tab: &Tab, cx: &App) -> String {
    let v = tab.view.read(cx);
    let name = v
        .file_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or(&tab.label);
    format!("{}{}", if v.is_dirty() { "• " } else { "" }, name)
}

impl Tabs {
    fn files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.tools.as_ref().map(|t| t.fields[0].1.entity_id());
        let ask = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(w, async move |this, cx| {
            let Ok(Ok(Some(paths))) = ask.await else {
                return;
            };
            for path in paths {
                let data = cx
                    .background_executor()
                    .spawn(async move { (sharex_imaging::load_image(&path), path) })
                    .await;
                let _ = this.update_in(cx, |this, w, cx| {
                    if dialog != this.tools.as_ref().map(|t| t.fields[0].1.entity_id())
                        || this.tabs.is_empty()
                    {
                        return;
                    }
                    let Ok(image) = data.0 else {
                        this.error = Some("Could not open the selected image.".into());
                        cx.notify();
                        return;
                    };
                    if let Some(t) = &mut this.tools
                        && t.options.mode == Mode::Combine
                    {
                        let name = data
                            .1
                            .file_stem()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Image")
                            .to_owned();
                        let i = t.titles.len();
                        t.titles.push(input(&name, w, cx));
                        t.preset_texts.push(name.clone());
                        t.extras.push(ExtraSource {
                            name,
                            thumb: thumbnail(&image),
                            image: Arc::new(image),
                        });
                        t.selected.push(i);
                        t.mark(i, false, false);
                        t.after_list_changed(&this.tabs, w, cx);
                        let strip = t.strip.clone();
                        let last = t.selected.len() - 1;
                        cx.on_next_frame(w, move |_, _, cx| {
                            strip.scroll_to_item(last);
                            cx.notify();
                        });
                        w.focus(&this.focus, cx);
                        cx.notify();
                        return;
                    }
                    let v = this.tabs[this.active].view.read(cx);
                    let mut config = v.config.clone();
                    config.show_start_screen = false;
                    config.open_background_panel = false;
                    let options = v.editor.options.clone();
                    let mut tools = this.tools.take();
                    if let Some(t) = &mut tools {
                        t.key = None;
                        if let Some(mut old) = t.preview.take() {
                            old.reset_detail(w);
                            let _ = w.drop_image(old.image);
                        }
                        if t.selected.len() < 2 {
                            t.selected.push(this.tabs.len());
                        }
                        let name = data
                            .1
                            .file_stem()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Image");
                        t.titles.push(input(name, w, cx));
                        t.preset_texts.push(name.to_owned());
                    }
                    this.add(
                        Request {
                            image,
                            path: Some(data.1),
                            options,
                            config,
                            done: None,
                            label: None,
                        },
                        w,
                        cx,
                    );
                    if let Some(t) = &mut tools
                        && t.selected.last() == Some(&(this.tabs.len() - 1))
                    {
                        t.new_pair(&this.tabs, w, cx);
                    }
                    this.tools = tools;
                    if this.tools.is_some() {
                        w.focus(&this.focus, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn compact_inactive(&mut self, cx: &mut Context<Self>) {
        for (i, tab) in self.tabs.iter().enumerate() {
            if i != self.active {
                tab.view.update(cx, |v, _| v.editor.compact_inactive());
            }
        }
    }

    fn dismiss_tools(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.tools.take() {
            surface::drop_images(w, t.extras.into_iter().map(|s| s.thumb));
            self.compact_inactive(cx);
        }
    }

    fn clear_preview(&mut self, w: &mut Window) -> Option<Request> {
        self.generation += 1;
        self.debounce = None;
        let mut preview = self.tools.as_mut()?.preview.take()?;
        preview.reset_detail(w);
        let _ = w.drop_image(preview.image);
        Some(preview.result)
    }
}

fn dialog_button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    min_width: f32,
    p: &sharex_theme::Palette,
) -> Stateful<Div> {
    let hover = hsla(if primary {
        p.accent_light1
    } else {
        p.control_background_hover
    });
    let mut btn = div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(min_width))
        .h(px(32.))
        .px(px(12.))
        .rounded(px(4.))
        .border_1()
        .whitespace_nowrap()
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        });
    if !enabled {
        btn = btn
            .bg(hsla(p.control_background_disabled))
            .border_color(hsla(p.border))
            .text_color(hsla(p.text_disabled));
    } else if primary {
        btn = btn
            .cursor_pointer()
            .bg(sharex_ui::accent_gradient(p))
            .border_color(hsla(p.accent_border))
            .text_color(hsla(p.accent_foreground))
            .hover(move |s| s.bg(hover));
    } else {
        btn = btn
            .cursor_pointer()
            .bg(hsla(p.control_background))
            .border_color(hsla(p.border))
            .text_color(hsla(p.text))
            .hover(move |s| s.bg(hover));
    }
    let label: SharedString = text.into();
    btn.child(trx(&label).to_string())
}

fn combine_number_box(
    id: &'static str,
    state: &Entity<InputState>,
    p: &sharex_theme::Palette,
    cx: &mut Context<Tabs>,
) -> impl IntoElement {
    let parsed = state.read(cx).value().trim().parse::<i64>().ok();
    let can_up = parsed.is_none_or(|v| v < 500);
    let can_down = parsed.is_none_or(|v| v > 0);
    let step = |delta: i64, state: Entity<InputState>, entity: WeakEntity<Tabs>| {
        move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
            let current = state.read(cx).value().trim().parse::<i64>().unwrap_or(0);
            let next = (current + delta).clamp(0, 500);
            state.update(cx, |s, cx| s.set_value(next.to_string(), w, cx));
            let _ = entity.update(cx, |_, cx| cx.notify());
        }
    };
    let entity = cx.entity().downgrade();
    let up = sharex_ui::form::spin_button(
        SharedString::from(format!("{id}-up")),
        true,
        can_up,
        p,
        step(5, state.clone(), entity.clone()),
    );
    let down = sharex_ui::form::spin_button(
        SharedString::from(format!("{id}-down")),
        false,
        can_down,
        p,
        step(-5, state.clone(), entity),
    );
    sharex_ui::form::text_box_frame(true, p)
        .w_full()
        .h(px(32.))
        .pl(px(8.))
        .pr(px(0.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(sharex_ui::text_menu::input(
                    Input::new(state).appearance(false).px_0().py_0(),
                    state,
                )),
        )
        .child(sharex_ui::text_menu::keeps_press(
            div().h_full().flex().child(up).child(down),
        ))
}

impl Tabs {
    fn render_combine_combo(
        &self,
        which: CombineCombo,
        id: &'static str,
        list_id: &'static str,
        items: &[&str],
        selected: usize,
        enabled: bool,
        open: bool,
        w: &mut Window,
        p: &sharex_theme::Palette,
        cx: &mut Context<Self>,
        on_select: impl Fn(&mut Tabs, usize, &mut Window, &mut Context<Tabs>) + 'static,
    ) -> AnyElement {
        let labels: Vec<SharedString> = items
            .iter()
            .map(|&item| SharedString::from(trx(item).to_owned()))
            .collect();
        let current = labels
            .get(selected)
            .cloned()
            .unwrap_or_else(|| SharedString::from(""));
        let on_select = std::rc::Rc::new(on_select);
        let entity = cx.entity().downgrade();
        let select = std::rc::Rc::new({
            let entity = entity.clone();
            let on_select = on_select.clone();
            move |index: usize, w: &mut Window, cx: &mut App| {
                let _ = entity.update(cx, |this, cx| {
                    if let Some(t) = &mut this.tools {
                        t.open_combo = None;
                    }
                    on_select(this, index, w, cx);
                    w.focus(&this.focus, cx);
                    cx.notify();
                });
            }
        });
        let set_open = {
            let entity = entity.clone();
            move |want_open: bool, _: &mut Window, cx: &mut App| {
                let _ = entity.update(cx, |this, cx| {
                    if let Some(t) = &mut this.tools {
                        t.open_combo = want_open.then_some(which);
                        t.menu = None;
                    }
                    cx.notify();
                });
            }
        };
        let nav = sharex_ui::combo::state(id, w, cx);
        let trigger = sharex_ui::form::combo_box(id, current, 160., enabled, open, p)
            .w_full()
            .h(px(32.))
            .when(enabled, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(t) = &mut this.tools {
                        t.menu = None;
                        t.open_combo = if t.open_combo == Some(which) {
                            None
                        } else {
                            Some(which)
                        };
                        cx.notify();
                    }
                }))
            });
        let trigger: AnyElement = if enabled {
            let keys = sharex_ui::combo::ComboKeys::new(
                open,
                labels.clone(),
                Some(selected),
                set_open,
                {
                    let select = select.clone();
                    move |i, w, cx| select(i, w, cx)
                },
            );
            sharex_ui::combo::keyboard(trigger, &nav, keys, p, w, cx).into_any_element()
        } else {
            trigger.into_any_element()
        };
        let mut wrap = div().relative().w_full().child(trigger);
        if open && enabled {
            let list = sharex_ui::form::combo_list(
                list_id,
                labels,
                selected,
                250.,
                nav.read(cx).list(),
                p,
                move |i, w, cx| select(i, w, cx),
            );
            wrap = wrap.child(
                div()
                    .absolute()
                    .top(px(34.))
                    .left_0()
                    .child(
                        sharex_ui::dismiss::popup(
                            gpui::anchored()
                                .snap_to_window_with_margin(px(4.))
                                .child(list),
                        )
                        .with_priority(3),
                    ),
            );
        }
        wrap.into_any_element()
    }

    fn render_combine_dialog(
        &self,
        t: &Tools,
        w: &mut Window,
        p: &sharex_theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let space = w.viewport_size();
        let dialog_w = (f32::from(space.width) - 28.).clamp(480., 1160.);
        let dialog_h = (f32::from(space.height) - 28.).clamp(460., 780.);
        let wide_body = dialog_w >= 760.;
        let o = t.options;
        let count = t.selected.len();
        let count_text = format!("{count} {}", trx(if count == 1 { "image" } else { "images" }));

        let mut strip = div()
            .id("source-list")
            .size_full()
            .overflow_x_scroll()
            .track_scroll(&t.strip)
            .p(px(8.))
            .flex()
            .items_start()
            .gap(px(8.))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(60.));
                if d.x == px(0.)
                    && d.y != px(0.)
                    && let Some(t) = &this.tools
                {
                    let mut offset = t.strip.offset();
                    offset.x += d.y;
                    t.strip.set_offset(offset);
                    cx.notify();
                    cx.stop_propagation();
                }
            }));

        let selected_bg = sharex_theme::approach(p.background_panel, p.accent, 0.16);
        for (pos, &i) in t.selected.iter().enumerate() {
            let (name, thumb, (width, height)) = if let Some(tab) = self.tabs.get(i) {
                let doc = &tab.view.read(cx).editor.document;
                (
                    title(tab, cx),
                    tab.thumb.clone(),
                    (doc.width(), doc.height()),
                )
            } else {
                let extra = &t.extras[i - self.tabs.len()];
                (
                    extra.name.clone(),
                    extra.thumb.clone(),
                    extra.image.dimensions(),
                )
            };
            let is_selected = t.marked.contains(&i);
            let accent = hsla(p.accent);
            let tip: SharedString = format!("{name}\n{width} × {height} px").into();
            let title_box: AnyElement = if o.captions {
                sharex_ui::form::text_box_frame(true, p)
                    .w_full()
                    .h(px(28.))
                    .px(px(6.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(t) = &mut this.tools {
                                t.menu = None;
                                t.open_combo = None;
                                if t.marked.as_slice() != [i] {
                                    t.mark(i, false, false);
                                    cx.notify();
                                }
                            }
                        }),
                    )
                    .child(
                        div()
                            .id(("card-title-wrap", i))
                            .w_full()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(sharex_ui::text_menu::input(
                                Input::new(&t.titles[i]).appearance(false).px_0().py_0(),
                                &t.titles[i],
                            )),
                    )
                    .into_any_element()
            } else {
                let current = t.titles[i].read(cx).value();
                sharex_ui::form::text_box_frame(false, p)
                    .w_full()
                    .h(px(28.))
                    .px(px(6.))
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(hsla(p.text_disabled))
                            .child(if current.is_empty() {
                                trx("Title").to_owned()
                            } else {
                                current.to_string()
                            }),
                    )
                    .into_any_element()
            };

            let card = div()
                .id(("source-row", i))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.))
                .w(px(182.))
                .p(px(6.))
                .rounded(px(6.))
                .border_2()
                .border_color(if is_selected { accent } else { hsla(p.border) })
                .bg(hsla(if is_selected {
                    selected_bg
                } else {
                    p.background_panel
                }))
                .cursor_pointer()
                .tooltip(move |w, cx| sharex_ui::tooltip::Tooltip::view(tip.clone(), w, cx))
                .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                    if let Some(t) = &mut this.tools {
                        t.open_combo = None;
                        let m = e.modifiers();
                        t.mark(i, m.control || m.platform, m.shift);
                        w.focus(&this.focus, cx);
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                        if let Some(t) = &mut this.tools {
                            t.open_combo = None;
                            if !t.marked.contains(&i) {
                                t.mark(i, false, false);
                            }
                            t.menu = Some(e.position);
                            w.focus(&this.focus, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
                .on_drag(SourceDrag(i), {
                    let thumb = thumb.clone();
                    move |_, _, _, cx| cx.new(|_| DragThumb(thumb.clone()))
                })
                .drag_over::<SourceDrag>(move |s, _, _, _| s.border_color(accent))
                .on_drop(cx.listener(move |this, drag: &SourceDrag, w, cx| {
                    if let Some(t) = &mut this.tools
                        && let Some(from) = t.selected.iter().position(|n| *n == drag.0)
                        && pos < t.selected.len()
                        && from != pos
                    {
                        t.drag_group(from, pos);
                        t.after_list_changed(&this.tabs, w, cx);
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(112.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            img(ImageSource::Render(thumb))
                                .w(px(164.))
                                .h(px(112.))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .left(px(4.))
                                .w(px(20.))
                                .h(px(20.))
                                .rounded_full()
                                .bg(sharex_ui::accent_gradient(p))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hsla(p.accent_foreground))
                                .child((pos + 1).to_string()),
                        ),
                )
                .child(title_box)
                .child(
                    div()
                        .w_full()
                        .text_size(px(11.))
                        .opacity(0.8)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(name),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(px(10.))
                        .opacity(0.55)
                        .whitespace_nowrap()
                        .child(format!("{width} × {height} px")),
                );
            strip = strip.child(card);
        }

        let strip_well = div()
            .id("combine-strip-well")
            .flex_none()
            .w_full()
            .h(px(238.))
            .rounded(px(4.))
            .border_1()
            .border_color(hsla(p.border))
            .bg(hsla(p.background_toolbar))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    if let Some(t) = &mut this.tools {
                        t.open_combo = None;
                        t.menu = Some(e.position);
                        w.focus(&this.focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .child(strip);

        let remove_enabled = !t.marked.is_empty() && !self.busy;
        let show_restore = t.selected.len() < t.titles.len();
        let strip_actions = div()
            .flex_none()
            .mt(px(8.))
            .mb(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                dialog_button("add", "Add...", false, !self.busy, 90., p).when(
                    !self.busy,
                    |b| b.on_click(cx.listener(|this, _, w, cx| this.files(w, cx))),
                ),
            )
            .child(
                dialog_button("remove-selected", "Remove", false, remove_enabled, 90., p).when(
                    remove_enabled,
                    |b| {
                        b.on_click(cx.listener(|this, _, w, cx| {
                            if let Some(t) = &mut this.tools {
                                w.focus(&this.focus, cx);
                                t.strip_action(StripAction::Remove, w, cx);
                                t.after_list_changed(&this.tabs, w, cx);
                            }
                        }))
                    },
                ),
            )
            .when(show_restore, |row| {
                row.child(
                    dialog_button("restore-images", "Restore images", false, !self.busy, 110., p)
                        .when(!self.busy, |b| {
                            b.on_click(cx.listener(|this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    w.focus(&this.focus, cx);
                                    t.strip_action(StripAction::Restore, w, cx);
                                    t.after_list_changed(&this.tabs, w, cx);
                                }
                            }))
                        }),
                )
            })
            .child(
                div()
                    .ml(px(4.))
                    .flex_1()
                    .min_w_0()
                    .opacity(0.75)
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(trx(
                        "Drag to arrange the order. Ctrl/Shift+click selects several; right-click for more.",
                    )),
            );

        let layout_combo = self.render_combine_combo(
            CombineCombo::Layout,
            "combine-layout",
            "combine-layout-list",
            &["Side by side (horizontal)", "Stacked (vertical)"],
            usize::from(o.vertical),
            !self.busy,
            t.open_combo == Some(CombineCombo::Layout),
            w,
            p,
            cx,
            |this, idx, _, _| {
                if let Some(t) = &mut this.tools {
                    t.options.vertical = idx == 1;
                }
            },
        );
        let bg_index = match o.paper {
            Paper::White => 0,
            Paper::Gray => 1,
            Paper::Dark => 2,
            Paper::Transparent => 3,
        };
        let bg_combo = self.render_combine_combo(
            CombineCombo::Background,
            "combine-background",
            "combine-background-list",
            &["White", "Light gray", "Dark", "Transparent"],
            bg_index,
            !self.busy,
            t.open_combo == Some(CombineCombo::Background),
            w,
            p,
            cx,
            |this, idx, _, _| {
                if let Some(t) = &mut this.tools {
                    t.options.paper = match idx {
                        1 => Paper::Gray,
                        2 => Paper::Dark,
                        3 => Paper::Transparent,
                        _ => Paper::White,
                    };
                }
            },
        );
        let title_items: Vec<&str> = COMBINE_TITLE_PRESETS.iter().map(|(n, _)| *n).collect();
        let titles_combo = self.render_combine_combo(
            CombineCombo::Titles,
            "combine-titles",
            "combine-titles-list",
            &title_items,
            t.title_preset.min(CUSTOM_PRESET_INDEX),
            o.captions && !self.busy,
            t.open_combo == Some(CombineCombo::Titles),
            w,
            p,
            cx,
            |this, idx, w, cx| {
                if let Some(t) = &mut this.tools {
                    t.title_preset = idx.min(CUSTOM_PRESET_INDEX);
                    t.apply_title_preset(&this.tabs, w, cx);
                }
            },
        );

        let option_row = |label: &str, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .mb(px(8.))
                .child(
                    div()
                        .w(px(94.))
                        .flex_none()
                        .text_color(hsla(p.text))
                        .child(trx(label).to_owned()),
                )
                .child(div().flex_1().min_w_0().child(control))
        };

        let entity = cx.entity().downgrade();
        let make_check = |id: &'static str,
                          label: &str,
                          checked: bool,
                          toggle: fn(&mut Options, bool)| {
            let entity = entity.clone();
            sharex_ui::form::check_box(
                id,
                trx(label).to_owned(),
                checked,
                !self.busy,
                p,
                move |next, w, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if let Some(t) = &mut this.tools {
                            t.open_combo = None;
                            toggle(&mut t.options, next);
                        }
                        w.focus(&this.focus, cx);
                        cx.notify();
                    });
                },
            )
        };

        let check_titles = make_check("combine-show-titles", "Show titles", o.captions, |o, v| {
            o.captions = v
        });
        let check_numbers = make_check(
            "combine-show-numbers",
            "Number images (1, 2, 3...)",
            o.numbers,
            |o, v| o.numbers = v,
        );
        let check_shadow =
            make_check("combine-shadow", "Shadow", o.shadow, |o, v| o.shadow = v).tooltip(
                |w, cx| {
                    sharex_ui::tooltip::Tooltip::view(
                        trx("Soft drop shadow behind every image").into(),
                        w,
                        cx,
                    )
                },
            );
        let check_resize = make_check(
            "combine-resize",
            if o.vertical {
                "Same width"
            } else {
                "Same height"
            },
            o.resize,
            |o, v| o.resize = v,
        )
        .tooltip(|w, cx| {
            sharex_ui::tooltip::Tooltip::view(
                trx("Scale the larger images down to the smallest one so they line up (never scales up)")
                    .into(),
                w,
                cx,
            )
        });

        let options_col = div()
            .flex_none()
            .when(wide_body, |d| d.w(px(360.)))
            .when(!wide_body, |d| d.w_full())
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb(px(8.))
                    .child(trx("Options")),
            )
            .child(option_row("Layout", layout_combo))
            .child(option_row("Background", bg_combo))
            .child(option_row(
                "Spacing (px)",
                combine_number_box("combine-spacing", &t.fields[0].1, p, cx).into_any_element(),
            ))
            .child(option_row(
                "Margin (px)",
                combine_number_box("combine-margin", &t.fields[1].1, p, cx).into_any_element(),
            ))
            .child(option_row("Titles", titles_combo))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(16.))
                    .mt(px(2.))
                    .child(check_titles)
                    .child(check_numbers),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(16.))
                    .child(check_shadow)
                    .child(check_resize),
            )
            .when_some(self.error.as_ref(), |col, err| {
                col.child(
                    div()
                        .mt(px(6.))
                        .text_size(px(12.))
                        .text_color(hsla(p.status_error))
                        .child(trx(err).to_owned()),
                )
            });

        let preview_w = if wide_body {
            (dialog_w - 32. - 360. - 16. - 16.).max(140.)
        } else {
            (dialog_w - 32. - 16.).max(140.)
        };
        let preview_h = if wide_body {
            (dialog_h - 32. - 24. - 238. - 48. - 44. - 64.).max(120.)
        } else {
            220.
        };
        let preview_center: AnyElement = if let Some(prev) = &t.preview {
            let (x, y) = (prev.dimensions.0 as f32, prev.dimensions.1 as f32);
            let dpi_scale = w.scale_factor();
            let scale = preview_scale(preview_w / x, preview_h / y, dpi_scale);
            div()
                .id("combine-preview-image")
                .cursor_pointer()
                .tooltip(|w, cx| {
                    sharex_ui::tooltip::Tooltip::view(trx("Click preview to zoom").into(), w, cx)
                })
                .on_click(cx.listener(|this, _, w, cx| {
                    if let Some(t) = &mut this.tools {
                        t.open_combo = None;
                        t.expanded = true;
                    }
                    w.focus(&this.focus, cx);
                    cx.notify();
                }))
                .child(
                    img(ImageSource::Render(prev.image.clone()))
                        .w(px(x * scale))
                        .h(px(y * scale)),
                )
                .into_any_element()
        } else if self.rendering {
            div()
                .text_color(hsla(p.text_secondary))
                .opacity(0.75)
                .child(trx("Preparing images…"))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let preview_info = if let Some(prev) = &t.preview {
            format!("{} × {} px", prev.dimensions.0, prev.dimensions.1)
        } else if t.selected.is_empty() {
            trx("Add at least one image.").to_owned()
        } else if let Some(err) = &self.error {
            trx(err).to_owned()
        } else {
            String::new()
        };

        let preview_col = div()
            .flex_1()
            .min_w_0()
            .min_h(px(200.))
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb(px(8.))
                    .child(trx("Preview")),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .w_full()
                    .min_h(px(160.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(hsla(p.border))
                    .overflow_hidden()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(sharex_ui::fields::checkered(p.checker_base, p.checker_alt))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .w_full()
                            .min_h_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(preview_center),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .mt(px(6.))
                            .text_size(px(13.))
                            .text_color(hsla(p.text))
                            .child(preview_info),
                    ),
            );

        let ready = !t.selected.is_empty() && !self.rendering && !self.busy && self.error.is_none();
        let footer = div()
            .flex_none()
            .mt(px(12.))
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .child(
                dialog_button("apply", "Combine", true, ready, 100., p).when(ready, |b| {
                    b.on_click(cx.listener(|this, _, w, cx| this.process(w, cx)))
                }),
            )
            .child(
                dialog_button("cancel", "Cancel", false, !self.busy, 100., p).when(
                    !self.busy,
                    |b| b.on_click(cx.listener(|this, _, w, cx| this.cancel(w, cx))),
                ),
            );

        let panel = div()
            .relative()
            .w(px(dialog_w))
            .h(px(dialog_h))
            .max_w_full()
            .max_h_full()
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(p.border))
            .bg(hsla(p.background_main))
            .p(px(16.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb(px(8.))
                    .child(count_text),
            )
            .child(strip_well)
            .child(strip_actions)
            .child(
                div()
                    .id("combine-body")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!wide_body, |d| d.flex_col().overflow_y_scroll())
                    .gap(px(16.))
                    .child(options_col)
                    .child(preview_col),
            )
            .child(footer)
            .when(self.busy, |panel| {
                panel.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(8.))
                        .bg(rgba(0x0000006E))
                        .occlude()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(hsla(p.border))
                                .bg(hsla(p.background_panel))
                                .px(px(28.))
                                .py(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(trx("Processing...")),
                        ),
                )
            });

        let mut overlay = div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(hsla(p.overlay_modal))
            .p(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .child(panel);

        if t.open_combo.is_some() {
            let entity = cx.entity().downgrade();
            overlay = overlay.child(sharex_ui::dismiss::layer(
                sharex_ui::dismiss::Kind::Popup,
                2,
                move |_, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if let Some(t) = &mut this.tools {
                            t.open_combo = None;
                        }
                        cx.notify();
                    });
                },
            ));
        }

        if let Some(pos) = t.menu {
            let selected_count = t.marked.len();
            let total_count = t.selected.len();
            let menu_row = |id: usize,
                            label: &str,
                            shortcut: &str,
                            enabled: bool,
                            action: StripAction| {
                let hover = hsla(p.control_background_hover);
                div()
                    .id(("combine-menu", id))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(4.))
                    .text_color(hsla(if enabled { p.text } else { p.text_disabled }))
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.strip_action(action, w, cx);
                                    if !matches!(action, StripAction::All | StripAction::Rename) {
                                        t.after_list_changed(&this.tabs, w, cx);
                                    }
                                }
                            }))
                    })
                    .child(trx(label).to_owned())
                    .when(!shortcut.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(hsla(p.text_disabled))
                                .child(shortcut.to_owned()),
                        )
                    })
            };
            let menu = div()
                .absolute()
                .left(pos.x.min((space.width - px(250.)).max(px(0.))))
                .top(pos.y.min((space.height - px(165.)).max(px(0.))))
                .w(px(244.))
                .border_1()
                .border_color(hsla(p.border))
                .bg(hsla(p.background_menu))
                .p(px(5.))
                .rounded(px(6.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(menu_row(
                    0,
                    "Rename title",
                    "F2",
                    selected_count == 1 && o.captions,
                    StripAction::Rename,
                ))
                .child(menu_row(
                    1,
                    "Remove",
                    "Del",
                    selected_count > 0,
                    StripAction::Remove,
                ))
                .child(menu_row(
                    2,
                    "Remove Unselected Images",
                    "",
                    selected_count > 0 && selected_count < total_count,
                    StripAction::Keep,
                ))
                .child(div().h(px(1.)).my(px(3.)).bg(hsla(p.separator)))
                .child(menu_row(
                    3,
                    "Select all",
                    "Ctrl+A",
                    total_count > 0,
                    StripAction::All,
                ));

            overlay = overlay.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let Some(t) = &mut this.tools {
                                t.menu = None;
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            if let Some(t) = &mut this.tools {
                                t.menu = None;
                                cx.notify();
                            }
                        }),
                    )
                    .child(menu),
            );
        }

        overlay.into_any_element()
    }

    fn dialog(
        &self,
        w: &mut Window,
        p: &sharex_theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.saving_all.is_none()
            && !self.prompt
            && let Some(t) = &self.tools
            && t.options.mode == Mode::Combine
            && !t.expanded
        {
            return self.render_combine_dialog(t, w, p, cx);
        }
        let mut card = div()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(p.border))
            .bg(hsla(p.background_panel))
            .p(px(18.))
            .w(px(730.))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .gap(px(14.));
        let cancel = button("cancel", "Cancel", false, p)
            .on_click(cx.listener(|this, _, w, cx| this.cancel(w, cx)));
        if let Some(batch) = &self.saving_all {
            card = card.child(format!(
                "{}  {} / {}    {}",
                trx("Saving"),
                batch.next + 1,
                batch.ids.len(),
                title(&self.tabs[self.active], cx)
            ));
        } else if self.prompt {
            card =
                card.child(trx("Save images before closing the editor?"))
                    .when_some(self.error.as_ref(), |card, error| {
                        card.child(
                            div()
                                .text_color(hsla(p.status_error))
                                .child(trx(error).to_owned()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .justify_end()
                            .child(cancel)
                            .child(button("close-all", "Discard all", false, p).on_click(
                                cx.listener(|this, _, w, cx| {
                                    if this.close_all(true, w, cx) {
                                        w.remove_window();
                                    }
                                }),
                            ))
                            .child(button("save-all", "Save all", true, p).on_click(
                                cx.listener(|this, _, w, cx| this.start_save_all(w, cx)),
                            )),
                    );
        } else if self.busy {
            card = card.child(trx("Preparing images…"));
        } else if let Some(t) = &self.tools {
            if t.expanded
                && let Some(preview) = &t.preview
            {
                let (width, height) = preview.dimensions;
                let size = w.viewport_size();
                let available = (f32::from(size.width) - 68.).max(1.);
                let max_height = (f32::from(size.height) - 174.).max(60.);
                let height_ratio = if t.fit_width {
                    f32::INFINITY
                } else {
                    max_height / height as f32
                };
                let dpi_scale = w.scale_factor();
                let scale = preview_scale(available / width as f32, height_ratio, dpi_scale);
                return div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .bg(hsla(p.background_main))
                    .child(format!(
                        "{}    {} × {}    {:.0}%",
                        preview.label,
                        width,
                        height,
                        if preview.detail.is_some() {
                            100.
                        } else {
                            scale * dpi_scale * 100.
                        }
                    ))
                    .child(if let Some((image, .., vw, vh)) = &preview.detail {
                        div()
                            .flex_none()
                            .on_scroll(cx.listener(|this, e: &ScrollEvent, w, cx| {
                                let delta = e.delta.pixel_delta(px(48.));
                                let scale = w.scale_factor();
                                let (dx, dy) = (
                                    (-f32::from(delta.x) * scale).round() as i32,
                                    (-f32::from(delta.y) * scale).round() as i32,
                                );
                                let pan = if e.modifiers.shift && dx == 0 {
                                    (dy, 0)
                                } else {
                                    (dx, dy)
                                };
                                if let Some(p) =
                                    this.tools.as_mut().and_then(|t| t.preview.as_mut())
                                {
                                    p.inspect(w, 0, pan);
                                    cx.notify();
                                    cx.stop_propagation();
                                }
                            }))
                            .child(
                                img(ImageSource::Render(image.clone()))
                                    .w(px(*vw as f32 / w.scale_factor()))
                                    .h(px(*vh as f32 / w.scale_factor())),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .id("zoom-scroll")
                            .max_h(px(max_height))
                            .overflow_y_scroll()
                            .child(
                                img(ImageSource::Render(preview.image.clone()))
                                    .flex_none()
                                    .w(px(width as f32 * scale))
                                    .h(px(height as f32 * scale)),
                            )
                            .into_any_element()
                    })
                    .child({
                        let mut zoom = div().flex().flex_wrap().items_center().gap(px(8.)).child(
                            button("actual-pixels", "100%", preview.detail.is_some(), p).on_click(
                                cx.listener(|this, _, w, cx| {
                                    if let Some(p) =
                                        this.tools.as_mut().and_then(|t| t.preview.as_mut())
                                    {
                                        if p.detail.is_some() {
                                            p.reset_detail(w);
                                        } else {
                                            p.inspect(w, 0, (0, 0));
                                        }
                                        cx.notify();
                                    }
                                }),
                            ),
                        );
                        if !preview.stats.centers.is_empty() {
                            for (label, step) in [("◀", -1), ("Next difference ▶", 1)] {
                                let tip = if step < 0 {
                                    "Previous difference (Shift+F3)"
                                } else {
                                    "Next difference (F3 or N)"
                                };
                                zoom = zoom.child(
                                    button(label, label, false, p)
                                        .tooltip(move |w, cx| {
                                            sharex_ui::tooltip::Tooltip::view(
                                                trx(tip).into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.inspect_difference(step, w, cx)
                                        })),
                                );
                            }
                            zoom = zoom.child(format!(
                                "{} / {}",
                                preview.region.map_or(0, |n| n + 1),
                                preview.stats.centers.len()
                            ));
                        }
                        if preview.detail.is_some() {
                            zoom = zoom.child(trx("Wheel to pan · Shift for horizontal"));
                        }
                        zoom
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(button("back", "Back to options", false, p).on_click(
                                cx.listener(|this, _, w, cx| {
                                    if let Some(t) = &mut this.tools {
                                        t.expanded = false;
                                        if let Some(p) = &mut t.preview {
                                            p.reset_detail(w);
                                        }
                                    }
                                    w.focus(&this.focus, cx);
                                    cx.notify();
                                }),
                            ))
                            .child(
                                button(
                                    "fit-width",
                                    if t.fit_width || preview.detail.is_some() {
                                        "Fit window"
                                    } else {
                                        "Fit width"
                                    },
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    |this, _, w, cx| {
                                        if let Some(t) = &mut this.tools {
                                            if let Some(p) = &mut t.preview
                                                && p.detail.is_some()
                                            {
                                                p.reset_detail(w);
                                                t.fit_width = false;
                                            } else {
                                                t.fit_width = !t.fit_width;
                                            }
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                            .child(
                                button("use-result", "Open result in new tab", true, p).on_click(
                                    cx.listener(|this, _, w, cx| {
                                        if let Some(result) = this.clear_preview(w) {
                                            this.add(result, w, cx);
                                        }
                                    }),
                                ),
                            ),
                    )
                    .into_any_element();
            }
            let combine = t.options.mode == Mode::Combine;
            let mut list = div()
                .id("source-list")
                .flex()
                .when(combine, |d| {
                    d.overflow_x_scroll()
                        .track_scroll(&t.strip)
                        .h(px(if t.options.captions { 205. } else { 169. }))
                })
                .when(!combine, |d| {
                    d.flex_col()
                        .overflow_y_scroll()
                        .max_h(px(
                            (f32::from(w.viewport_size().height) - 370.).clamp(80., 255.)
                        ))
                })
                .gap(px(8.));
            let order = t
                .selected
                .iter()
                .copied()
                .chain((0..self.tabs.len()).filter(|i| !combine && !t.selected.contains(i)));
            for i in order {
                let at = t.selected.iter().position(|&idx| idx == i);
                let (name, thumb, (width, height)) = if let Some(tab) = self.tabs.get(i) {
                    let doc = &tab.view.read(cx).editor.document;
                    (
                        title(tab, cx),
                        tab.thumb.clone(),
                        (doc.width(), doc.height()),
                    )
                } else {
                    let extra = &t.extras[i - self.tabs.len()];
                    (
                        extra.name.clone(),
                        extra.thumb.clone(),
                        extra.image.dimensions(),
                    )
                };
                let mut row = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .h(px(40.));
                row = row
                    .child(
                        button(
                            ("check", i),
                            at.map_or("+".into(), |idx| (idx + 1).to_string()),
                            at.is_some(),
                            p,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if let Some(t) = &mut this.tools {
                                if combine {
                                    t.mark(i, false, false);
                                    w.focus(&this.focus, cx);
                                    cx.notify();
                                    return;
                                }
                                if let Some(j) = t.selected.iter().position(|&n| n == i) {
                                    t.selected.remove(j);
                                } else if combine || t.selected.len() < 2 {
                                    t.selected.push(i);
                                } else {
                                    return;
                                }
                                t.new_pair(&this.tabs, w, cx);
                                this.error = None;
                                cx.notify();
                            }
                        })),
                    )
                    .when(!combine, |row| row.child(preview(&self.tabs[i])))
                    .when(!combine, |row| {
                        row.child(
                            div()
                                .text_size(px(12.))
                                .child(format!("{width} × {height}")),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(name),
                    );
                if let Some(at) = at {
                    for (delta, arrow) in if combine {
                        [(-1, "←"), (1, "→")]
                    } else {
                        [(-1, "↑"), (1, "↓")]
                    } {
                        let j = at as isize + delta;
                        if j >= 0 && j < t.selected.len() as isize {
                            row = row.child(button((arrow, i), arrow, false, p).on_click(
                                cx.listener(move |this, _, w, cx| {
                                    if let Some(t) = &mut this.tools {
                                        if combine {
                                            if !t.marked.contains(&i) {
                                                t.mark(i, false, false);
                                            }
                                            t.strip_action(
                                                if delta < 0 {
                                                    StripAction::Left
                                                } else {
                                                    StripAction::Right
                                                },
                                                w,
                                                cx,
                                            );
                                        } else {
                                            t.swap_pair(w, cx);
                                        }
                                        cx.notify();
                                    }
                                }),
                            ));
                        }
                    }
                }
                let row = if combine {
                    let mut card = div()
                        .flex()
                        .flex_none()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .w(px(212.))
                        .rounded(px(6.))
                        .p(px(5.))
                        .bg(hsla(p.control_background))
                        .child(
                            div()
                                .id(("card-select", i))
                                .w_full()
                                .flex()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                                    if let Some(t) = &mut this.tools {
                                        let m = e.modifiers();
                                        t.mark(i, m.control || m.platform, m.shift);
                                        w.focus(&this.focus, cx);
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    img(ImageSource::Render(thumb.clone()))
                                        .w(px(110.))
                                        .h(px(80.))
                                        .flex_none(),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .child(format!("{} × {}", width, height)),
                        )
                        .child(row.w_full());
                    if t.options.captions {
                        card = card.child(field(&t.titles[i], 196., p));
                    }
                    card
                } else {
                    row
                };
                let mut row = row.id(("source-row", i));
                if let Some(to) = at {
                    let accent = hsla(p.accent);
                    row = row
                        .when(combine, |row| {
                            row.border_2().on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                    if let Some(t) = &mut this.tools {
                                        if !t.marked.contains(&i) {
                                            t.mark(i, false, false);
                                        }
                                        t.menu = Some(e.position);
                                        w.focus(&this.focus, cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                }),
                            )
                        })
                        .when(!combine, |row| row.border_b_2())
                        .border_color(if t.marked.contains(&i) {
                            accent
                        } else {
                            gpui::transparent_black()
                        })
                        .on_drag(SourceDrag(i), move |_, _, _, cx| {
                            cx.new(|_| DragThumb(thumb.clone()))
                        })
                        .drag_over::<SourceDrag>(move |s, _, _, _| s.border_color(accent))
                        .on_drop(cx.listener(move |this, drag: &SourceDrag, w, cx| {
                            if let Some(t) = &mut this.tools
                                && let Some(from) = t.selected.iter().position(|n| *n == drag.0)
                                && to < t.selected.len()
                                && from != to
                            {
                                if combine {
                                    t.drag_group(from, to);
                                } else {
                                    t.swap_pair(w, cx);
                                }
                                cx.notify();
                            }
                        }));
                }
                list = list.child(row);
            }
            if combine {
                let mut bar = div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(format!(
                        "{}  ·  {} / {}",
                        trx("Combine images"),
                        t.marked.len(),
                        t.selected.len()
                    ));
                for (name, action) in [
                    ("Select all", StripAction::All),
                    ("Remove", StripAction::Remove),
                    ("Remove unselected", StripAction::Keep),
                    ("Restore images", StripAction::Restore),
                ] {
                    if matches!(action, StripAction::Restore) && t.selected.len() == t.titles.len()
                    {
                        continue;
                    }
                    bar = bar.child(button(name, name, false, p).on_click(cx.listener(
                        move |this, _, w, cx| {
                            if let Some(t) = &mut this.tools {
                                w.focus(&this.focus, cx);
                                t.strip_action(action, w, cx);
                            }
                        },
                    )));
                }
                card = card.child(bar).child(div().text_size(px(12.)).child(trx(
                    "Ctrl/Shift+click to select, drag to reorder, right-click for more",
                )));
            } else {
                let header = match t.options.pair_titles {
                    ["Before", "After"] => trx("Compare images · 1 Before    2 After"),
                    ["Design", "Actual"] => trx("Compare images · 1 Design    2 Actual"),
                    _ => trx("Compare images · 1 Expected    2 Actual"),
                };
                card = card.child(header);
            }
            card = card.child(list);
            let o = t.options;
            let mut choices = div().flex().flex_wrap().gap(px(6.));
            let settings: Vec<(&'static str, bool, fn(&mut Options))> = if combine {
                vec![
                    ("Horizontal", !o.vertical, |o| o.vertical = false),
                    ("Vertical", o.vertical, |o| o.vertical = true),
                    (
                        if o.vertical {
                            "Same width"
                        } else {
                            "Same height"
                        },
                        o.resize,
                        |o| o.resize = !o.resize,
                    ),
                    ("Shadow", o.shadow, |o| o.shadow = !o.shadow),
                    ("Show titles", o.captions, |o| o.captions = !o.captions),
                    ("Number images", o.numbers, |o| o.numbers = !o.numbers),
                ]
            } else {
                vec![
                    ("Highlight", o.mode == Mode::Highlight, |o| {
                        o.mode = Mode::Highlight
                    }),
                    ("Overlay", o.mode == Mode::Overlay, |o| {
                        o.mode = Mode::Overlay
                    }),
                    ("Difference", o.mode == Mode::Difference, |o| {
                        o.mode = Mode::Difference
                    }),
                    ("Side by side", o.mode == Mode::Pair, |o| {
                        o.mode = Mode::Pair
                    }),
                    ("Ignore 1 px shifts", o.antialias, |o| {
                        o.antialias = !o.antialias
                    }),
                    ("Fade unchanged", o.fade, |o| o.fade = !o.fade),
                    ("Boxes", o.boxes, |o| o.boxes = !o.boxes),
                    (
                        if o.align { "Aligning…" } else { "Auto align" },
                        o.align,
                        |o| o.align = true,
                    ),
                    ("Match widths", o.resize, |o| o.resize = !o.resize),
                ]
            };
            for (name, on, action) in settings {
                if (name == "Boxes" && o.mode == Mode::Pair)
                    || (name == "Fade unchanged" && o.mode != Mode::Highlight)
                {
                    continue;
                }
                choices = choices.child(button(name, name, on, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(t) = &mut this.tools {
                            action(&mut t.options);
                            cx.notify();
                        }
                    },
                )));
            }
            if !combine {
                choices = choices
                    .child(
                        button("swap-pair", "⇅ Swap", false, p).on_click(cx.listener(
                            |this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.swap_pair(w, cx);
                                    cx.notify();
                                }
                            },
                        )),
                    )
                    .child(
                        button("reset-align", "Reset", false, p).on_click(cx.listener(
                            |this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.reset_alignment(w, cx);
                                    cx.notify();
                                }
                            },
                        )),
                    );
            }
            card = card.child(choices);
            if !combine {
                let mut presets = div().flex().flex_wrap().gap(px(5.));
                for (name, values) in PRESETS.into_iter().take(3) {
                    presets =
                        presets.child(button(name, name, o.pair_titles == values, p).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.options.pair_titles = values;
                                    cx.notify();
                                }
                            }),
                        ));
                }
                if o.mode != Mode::Pair && !self.rendering && self.has_current_preview(cx) {
                    presets = presets.child(
                        button("open-boxed", "Open boxed pair", false, p)
                            .on_click(cx.listener(|this, _, w, cx| this.open_boxed_pair(w, cx))),
                    );
                }
                card = card.child(presets);
            }
            if combine {
                let mut paper = div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(trx("Background"));
                for (name, value) in [
                    ("White", Paper::White),
                    ("Light gray", Paper::Gray),
                    ("Dark", Paper::Dark),
                    ("Transparent", Paper::Transparent),
                ] {
                    paper = paper.child(button(name, name, o.paper == value, p).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(t) = &mut this.tools {
                                t.options.paper = value;
                                cx.notify();
                            }
                        }),
                    ));
                }
                card = card.child(paper);
                if o.captions {
                    let mut row = div().flex().flex_wrap().gap(px(5.));
                    for (name, values) in PRESETS {
                        row = row.child(button(name, name, false, p).on_click(cx.listener(
                            move |this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    for (n, &i) in t.selected.iter().enumerate() {
                                        let text = if name == "Tab names" && i >= this.tabs.len() {
                                            t.extras[i - this.tabs.len()].name.clone()
                                        } else if name == "Tab names" {
                                            title(&this.tabs[i], cx)
                                                .trim_start_matches("• ")
                                                .to_owned()
                                        } else {
                                            values.get(n).copied().unwrap_or("").to_string()
                                        };
                                        t.titles[i].update(cx, |s, cx| s.set_value(text, w, cx));
                                    }
                                    cx.notify();
                                }
                            },
                        )));
                    }
                    card = card.child(row);
                }
            }
            let mut params = div().flex().flex_wrap().items_center().gap(px(7.));
            for (label, s) in &t.fields {
                if *label == "Opacity %" && o.mode != Mode::Overlay {
                    continue;
                }
                params = params.child(trx(label)).child(field(s, 65., p));
            }
            card = card.child(params);
            let ready = if combine {
                t.selected.len() >= 2
            } else {
                t.selected.len() == 2
            };
            if let Some(err) = &self.error {
                card = card.child(
                    div()
                        .text_color(hsla(p.status_error))
                        .child(trx(err).to_string()),
                );
            } else if !ready {
                card = card.child(trx(if combine {
                    "Select at least two images."
                } else {
                    "Select two images."
                }));
            }
            card = card.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("add", "Add files…", false, p)
                            .on_click(cx.listener(|this, _, w, cx| this.files(w, cx))),
                    )
                    .child(button("preview", "Preview", false, p).when(
                        self.has_current_preview(cx),
                        |b| {
                            b.on_click(cx.listener(|this, _, w, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.expanded = true;
                                }
                                w.focus(&this.focus, cx);
                                cx.notify();
                            }))
                        },
                    ))
                    .child(div().flex_1())
                    .when(
                        t.preview
                            .as_ref()
                            .is_some_and(|prev| !prev.stats.centers.is_empty()),
                        |bar| {
                            bar.child(
                                button("prev-region", "◀", false, p)
                                    .tooltip(|w, cx| {
                                        sharex_ui::tooltip::Tooltip::view(
                                            trx("Previous difference (Shift+F3)").into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.inspect_difference(-1, w, cx)
                                    })),
                            )
                            .child(
                                button("next-region", "F3 ▶", false, p)
                                    .tooltip(|w, cx| {
                                        sharex_ui::tooltip::Tooltip::view(
                                            trx("Next difference (F3 or N)").into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.inspect_difference(1, w, cx)
                                    })),
                            )
                        },
                    )
                    .child(cancel)
                    .child(
                        button(
                            "apply",
                            "Open result in new tab",
                            ready && !self.rendering,
                            p,
                        )
                        .when(ready && !self.rendering, |b| {
                            b.on_click(cx.listener(|this, _, w, cx| this.process(w, cx)))
                        }),
                    ),
            );
        }
        // Keep the live result beside the controls. A narrow window stacks it below.
        let space = w.viewport_size();
        let wide = f32::from(space.width) >= 980.;
        let show = self.tools.is_some() && !self.busy && !self.prompt;
        let width = if wide {
            (f32::from(space.width) - 784.).min(820.)
        } else {
            (f32::from(space.width) - 48.).clamp(60., 690.)
        };
        let height = if wide {
            (f32::from(space.height) - 114.).clamp(80., 620.)
        } else {
            (f32::from(space.height) - 570.).clamp(80., 300.)
        };
        let mut pane = div()
            .id("live-preview")
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .rounded(px(10.))
            .bg(hsla(p.background_panel))
            .p(px(12.))
            .w(px(width + 24.))
            .h(px(height + 80.));
        if let Some(tool) = &self.tools {
            if let Some(prev) = &tool.preview {
                let (x, y) = (prev.dimensions.0 as f32, prev.dimensions.1 as f32);
                let report = &prev.stats;
                let compare = report.compared > 0;
                let available = if compare {
                    (height - 60.).max(20.)
                } else {
                    height
                };
                let dpi_scale = w.scale_factor();
                let scale = preview_scale(width / x, available / y, dpi_scale);
                if compare {
                    let pct = 100. * report.changed as f64 / report.compared as f64;
                    let (summary, color) = if report.changed == 0 {
                        (trx("✓ No differences").to_owned(), p.status_success)
                    } else {
                        let areas = trx(if report.regions == 1 {
                            "area differs"
                        } else {
                            "areas differ"
                        });
                        (
                            format!(
                                "{} {} · {} px ({:.2}%)",
                                report.regions, areas, report.changed, pct
                            ),
                            p.status_error,
                        )
                    };
                    let [(aw, ah), (bw, bh)] = report.sizes;
                    let sizes = if report.scaled {
                        Some(trx("After scaling"))
                    } else if (aw, ah) != (bw, bh) {
                        Some(trx("Different sizes · Only the overlap is compared"))
                    } else {
                        None
                    };
                    let [first, second] = tool.options.pair_titles;
                    pane = pane
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(hsla(color))
                                .child(summary),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .child(format!("{first}  {aw} × {ah}      {second}  {bw} × {bh}")),
                        )
                        .when_some(sizes, |pane, note| {
                            pane.child(div().text_size(px(12.)).child(note))
                        })
                        .when(pct > 10., |pane| {
                            pane.child(
                                div()
                                    .text_size(px(12.))
                                    .child(trx("Check alignment, widths or tolerance.")),
                            )
                        });
                }
                pane = pane
                    .child(
                        div().flex_1().flex().items_center().justify_center().child(
                            img(ImageSource::Render(prev.image.clone()))
                                .w(px(x * scale))
                                .h(px(y * scale)),
                        ),
                    )
                    .child(div().text_size(px(12.)).child(prev.label.clone()))
                    .child(format!(
                        "{} × {}    {:.0}%",
                        prev.dimensions.0,
                        prev.dimensions.1,
                        scale * dpi_scale * 100.
                    ))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(t) = &mut this.tools {
                            t.expanded = true;
                        }
                        w.focus(&this.focus, cx);
                        cx.notify();
                    }));
            } else if self.error.is_none() && tool.selected.len() >= 2 {
                pane = pane.child(trx("Preparing images…"));
            } else {
                pane = pane.child(trx("Preview"));
            }
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(p.overlay_modal))
            .child(
                div()
                    .id("options-scroll")
                    .max_w_full()
                    .max_h_full()
                    .overflow_y_scroll()
                    .flex()
                    .when(!wide, |d| d.flex_col())
                    .items_center()
                    .gap(px(12.))
                    .child(card.flex_none())
                    .when(show, |d| d.child(pane)),
            )
            .when_some(self.tools.as_ref().and_then(|t| t.menu), |d, pos| {
                let mut menu = div()
                    .absolute()
                    .left(pos.x.min((space.width - px(232.)).max(px(0.))))
                    .top(pos.y.min((space.height - px(170.)).max(px(0.))))
                    .w(px(226.))
                    .border_1()
                    .border_color(hsla(p.border))
                    .bg(hsla(p.background_panel))
                    .p(px(6.))
                    .rounded(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .occlude();
                for (label, action, key) in [
                    ("Rename title", StripAction::Rename, "F2"),
                    ("Remove", StripAction::Remove, "Del"),
                    ("Remove unselected", StripAction::Keep, ""),
                    ("Select all", StripAction::All, "Ctrl+A"),
                ] {
                    if matches!(action, StripAction::Rename)
                        && !self
                            .tools
                            .as_ref()
                            .is_some_and(|t| t.options.captions && t.marked.len() == 1)
                    {
                        continue;
                    }
                    menu = menu.child(
                        button(
                            ("menu", action as usize),
                            format!("{}   {}", trx(label), key),
                            false,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if let Some(t) = &mut this.tools {
                                t.strip_action(action, w, cx);
                            }
                        })),
                    );
                }
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if let Some(t) = &mut this.tools {
                                    t.menu = None;
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            menu.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                        ),
                )
            })
            .into_any_element()
    }
}

impl Render for Tabs {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let p = &theme.palette;
        let mut root = div()
            .relative()
            .size_full()
            .bg(hsla(p.background_main))
            .text_size(px(13.))
            .text_color(hsla(p.text))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                let key = &e.keystroke;
                if this
                    .tools
                    .as_ref()
                    .is_some_and(|t| t.options.mode != Mode::Combine)
                    && (key.key == "f3"
                        || (key.key == "n"
                            && !key.modifiers.modified()
                            && this.focus.is_focused(w)))
                {
                    this.inspect_difference(if key.modifiers.shift { -1 } else { 1 }, w, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.focus.is_focused(w)
                    && !this.busy
                    && let Some(t) = &mut this.tools
                    && t.options.mode == Mode::Combine
                    && !t.expanded
                {
                    let m = e.keystroke.modifiers;
                    let action = match (e.keystroke.key.as_str(), m.control || m.platform) {
                        ("a", true) => Some(StripAction::All),
                        ("left", true) => Some(StripAction::Left),
                        ("right", true) => Some(StripAction::Right),
                        ("delete", false) => Some(StripAction::Remove),
                        ("f2", false) => Some(StripAction::Rename),
                        ("escape", _) if t.open_combo.take().is_some() || t.menu.take().is_some() => {
                            cx.notify();
                            cx.stop_propagation();
                            return;
                        }
                        _ => None,
                    };
                    if let Some(action) = action {
                        t.strip_action(action, w, cx);
                        if !matches!(action, StripAction::All | StripAction::Rename) {
                            t.after_list_changed(&this.tabs, w, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                }
                if this.focus.is_focused(w) && !this.busy {
                    if e.keystroke.key == "enter" && !e.keystroke.modifiers.modified() && this.tools.is_some() {
                        this.process(w, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if e.keystroke.key == "escape" {
                        if let Some(t) = &mut this.tools
                            && t.expanded
                        {
                            t.expanded = false;
                            if let Some(p) = &mut t.preview {
                                p.reset_detail(w);
                            }
                            cx.notify();
                        } else {
                            this.cancel(w, cx);
                        }
                    }
                }
            }));
        if self.tabs.is_empty() {
            return root;
        }
        let width = w.viewport_size().width;
        let docked = cx.default_global::<Header>().draw.is_some();
        let blocked = self.prompt || self.busy || self.tools.is_some();
        // The dock can occupy up to 48% of the header. Leave space for the
        // selected tab and its close button even after the window shrinks.
        let available = if docked { width * 0.52 } else { width };
        let compact = available < px(445.);
        let label_width =
            (available - px(if compact { 244. } else { 375. })).clamp(px(36.), px(180.));
        let layout = (width, docked, title(&self.tabs[self.active], cx));
        if !blocked && (self.reveal || self.strip_layout.as_ref() != Some(&layout)) {
            self.strip_layout = Some(layout);
            self.reveal = false;
            // GPUI applies the request in prepaint with this frame's new
            // child bounds. Waiting another frame can leave a hidden tab.
            self.scroll.scroll_to_item(self.active);
        }
        let mut strip = div()
            .id("tab-strip")
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(60.));
                if d.x == px(0.) && d.y != px(0.) {
                    let mut offset = this.scroll.offset();
                    offset.x += d.y;
                    this.scroll.set_offset(offset);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .track_scroll(&self.scroll);
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let v = tab.view.read(cx);
            if let Some(doc) = v.editor.document.loaded()
                && doc.board.is_none()
                && let key = sharex_render::ImageKey::of(&doc.image)
                && key != tab.image
            {
                let old = std::mem::replace(&mut tab.thumb, thumbnail(&doc.image));
                let _ = w.drop_image(old);
                tab.image = key;
            }
            let active = i == self.active;
            let hover = hsla(p.control_background_hover);
            let tip: SharedString = v
                .file_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| v.title())
                .into();
            let close = button(("close", i), "×", false, p)
                .tooltip(|w, cx| {
                    sharex_ui::tooltip::Tooltip::view(trx("Close tab (Ctrl+W)").into(), w, cx)
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.close_tab(i, w, cx);
                }));
            strip = strip.child(
                div()
                    .id(("doc", i))
                    .tooltip(move |w, cx| sharex_ui::tooltip::Tooltip::view(tip.clone(), w, cx))
                    .h_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(6.))
                    .gap(px(6.))
                    .bg(hsla(if active {
                        p.background_panel
                    } else {
                        p.background_toolbar
                    }))
                    .border_b_2()
                    .border_color(hsla(if active { p.accent } else { p.border }))
                    .hover(move |s| s.bg(hover))
                    .cursor_pointer()
                    .child(preview(tab))
                    .child(
                        div()
                            .max_w(label_width)
                            .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(title(tab, cx)),
                    )
                    .child(close)
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.close_tab(i, w, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.select(i, w, cx))),
            );
        }
        let controls = cx.default_global::<Header>().draw.map(|draw| draw(w, cx));
        let header = div()
            .absolute()
            .left_0()
            .right_0()
            .top_0()
            .h(px(HEIGHT))
            .occlude()
            .flex()
            .items_center()
            .gap(px(6.))
            .pr(px(8.))
            .bg(hsla(p.background_panel))
            .children(controls)
            .child(strip)
            .child(
                button("add-tab", "+", false, p)
                    .on_click(cx.listener(|this, _, w, cx| this.files(w, cx))),
            )
            .child(
                button(
                    "compare",
                    if compact { "≠" } else { "≠  Compare…" },
                    false,
                    p,
                )
                .tooltip(|w, cx| {
                    sharex_ui::tooltip::Tooltip::view(trx("≠  Compare…").into(), w, cx)
                })
                .on_click(cx.listener(|this, _, w, cx| this.show_tools(Mode::Highlight, w, cx))),
            )
            .child(
                button(
                    "combine",
                    if compact { "⧉" } else { "⧉  Combine…" },
                    false,
                    p,
                )
                .tooltip(|w, cx| {
                    sharex_ui::tooltip::Tooltip::view(trx("⧉  Combine…").into(), w, cx)
                })
                .on_click(cx.listener(|this, _, w, cx| this.show_tools(Mode::Combine, w, cx))),
            );
        if blocked {
            if let Some(tools) = &mut self.tools {
                tools.sync_custom_preset(cx);
            }
            self.schedule_preview(w, cx);
            if let Some(tools) = &mut self.tools
                && tools.expanded
                && let Some(preview) = &mut tools.preview
                && preview.detail.is_some()
            {
                preview.inspect(w, 0, (0, 0));
            }
            root = root.child(self.dialog(w, p, cx));
        } else {
            root = root
                .child(self.tabs[self.active].view.clone())
                .child(header);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EditorConfig, EditorOptions, Mode, Request, RgbaImage, StripAction, Tabs, Theme, cycle,
    };
    use crate::view::InsertPlacement;
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn request(n: u8) -> Request {
        Request {
            image: RgbaImage::from_pixel(80, 60, image::Rgba([n, 0, 0, 255])),
            options: EditorOptions::default(),
            config: EditorConfig::default(),
            path: None,
            done: None,
            label: None,
        }
    }
    fn setup(cx: &mut TestAppContext) -> (Entity<Tabs>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui::component::init(cx);
            Theme::init(cx, sharex_theme::ThemeKind::Dark);
        });
        cx.add_window_view(|_, cx| Tabs::new(cx))
    }
    #[gpui::test]
    fn combine_marks_are_independent_of_output_order(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            for id in 0..6 {
                tabs.add(request(id), w, cx);
            }
            tabs.show_tools(Mode::Combine, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            let key = t.key(cx);
            t.mark(1, false, false);
            t.mark(3, false, true);
            assert_eq!(t.marked, [1, 2, 3]);
            t.mark(2, true, false);
            assert!(t.key(cx) == key);
            t.drag_group(1, 4);
            assert_eq!(t.selected, [0, 2, 4, 1, 3, 5]);
            t.strip_action(StripAction::Left, w, cx);
            assert_eq!(t.selected, [0, 2, 1, 3, 4, 5]);
            t.strip_action(StripAction::Right, w, cx);
            assert_eq!(t.selected, [0, 2, 4, 1, 3, 5]);
            t.strip_action(StripAction::Keep, w, cx);
            assert_eq!(t.selected, [1, 3]);
            t.strip_action(StripAction::Restore, w, cx);
            assert_eq!(t.selected, [1, 3, 0, 2, 4, 5]);
            tabs.cancel(w, cx);
            assert_eq!(tabs.tabs.len(), 6);
        });
    }

    #[gpui::test]
    fn combine_keyboard_shortcuts_respect_caption_focus(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(10), w, cx);
            tabs.add(request(20), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            t.options.captions = true;
            t.mark(0, false, false);
        });
        cx.simulate_keystrokes("ctrl-right");
        root.update_in(cx, |tabs, _, _| {
            assert_eq!(tabs.tools.as_ref().unwrap().selected, [1, 0])
        });
        cx.simulate_keystrokes("f2");
        root.update_in(cx, |tabs, w, cx| {
            assert!(!tabs.focus.is_focused(w));
            w.focus(&tabs.focus, cx);
        });
        cx.simulate_keystrokes("ctrl-a delete");
        root.update_in(cx, |tabs, _, _| {
            assert!(tabs.tools.as_ref().unwrap().selected.is_empty());
            assert_eq!(tabs.tabs.len(), 2);
        });
    }

    #[gpui::test]
    fn inactive_images_round_trip_through_combine_and_tab_switching(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            for n in [42, 73] {
                let mut r = request(n);
                r.image = RgbaImage::from_pixel(800, 450, image::Rgba([n, 17, 130, 255]));
                tabs.add(r, w, cx);
            }
            assert!(
                tabs.tabs[0]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .loaded()
                    .is_none()
            );
            tabs.show_tools(Mode::Combine, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            let result = &tabs
                .tools
                .as_ref()
                .unwrap()
                .preview
                .as_ref()
                .unwrap()
                .result
                .image;
            assert_eq!(result[(25, 25)].0, [42, 17, 130, 255]);
            assert_eq!(result[(850, 25)].0, [73, 17, 130, 255]);
            tabs.cancel(w, cx);
            assert!(
                tabs.tabs[0]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .loaded()
                    .is_none()
            );
            tabs.select(0, w, cx);
            assert!(
                tabs.tabs[1]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .loaded()
                    .is_none()
            );
            assert_eq!(
                tabs.tabs[0].view.read(cx).editor.document.image[(799, 449)].0,
                [42, 17, 130, 255]
            );
        });
    }

    #[gpui::test]
    fn shrinking_the_window_keeps_the_selected_tab_visible(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(790.)));
        root.update_in(cx, |tabs, w, cx| {
            for i in 0..4 {
                let mut r = request(i);
                r.path = Some(format!("editor-screenshot-{i}.png").into());
                tabs.add(r, w, cx);
            }
        });
        cx.run_until_parked();
        cx.simulate_resize(gpui::size(gpui::px(640.), gpui::px(500.)));
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            let area = tabs.scroll.bounds();
            let tab = tabs.scroll.bounds_for_item(3).unwrap();
            let x = tabs.scroll.offset().x;
            assert!(area.size.width > gpui::px(0.));
            assert!(
                tab.left() + x >= area.left() - gpui::px(1.)
                    && tab.right() + x <= area.right() + gpui::px(1.),
                "{tab:?} {x:?} {area:?}"
            );
        });
    }

    #[gpui::test]
    fn active_first_tab_is_actual_and_comparable_sources_keep_custom_thresholds(
        cx: &mut TestAppContext,
    ) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
            tabs.select(0, w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            assert_eq!(t.selected, [1, 0]);
            t.fields[0].1.update(cx, |s, cx| s.set_value("3", w, cx));
            t.fields[2].1.update(cx, |s, cx| s.set_value("77", w, cx));
            t.new_pair(&tabs.tabs, w, cx);
            assert_eq!(t.fields[0].1.read(cx).value().as_ref(), "3");
            assert_eq!(t.fields[2].1.read(cx).value().as_ref(), "0");
        });
    }

    #[gpui::test]
    fn keyboard_navigation_then_boxed_export_from_overlay(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(0), w, cx);
            let mut b = request(0);
            for x in [5, 61] {
                image::imageops::replace(
                    &mut b.image,
                    &RgbaImage::from_pixel(6, 5, image::Rgba([255; 4])),
                    x,
                    12,
                );
            }
            tabs.add(b, w, cx);
            tabs.show_tools(Mode::Overlay, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        for (key, index) in [("shift-f3", 1), ("n", 0), ("f3", 1)] {
            cx.simulate_keystrokes(key);
            root.update_in(cx, |tabs, _, _| {
                let t = tabs.tools.as_ref().unwrap();
                assert!(t.expanded);
                let p = t.preview.as_ref().unwrap();
                assert_eq!(p.region, Some(index));
                assert!(p.detail.is_some());
            });
        }
        cx.simulate_keystrokes("escape");
        root.update_in(cx, |tabs, w, cx| {
            assert!(!tabs.tools.as_ref().unwrap().expanded);
            tabs.open_boxed_pair(w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            assert_eq!(tabs.tabs.len(), 3);
            assert_eq!(
                tabs.tabs[2]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .image
                    .dimensions(),
                (220, 129)
            );
        });
    }

    #[gpui::test]
    fn inspector_preserves_the_source_pixel_at_its_center_when_dpi_changes(
        cx: &mut TestAppContext,
    ) {
        let (root, cx) = setup(cx);
        cx.simulate_resize(gpui::size(gpui::px(640.), gpui::px(490.)));
        cx.simulate_scale_factor_change(1.0);
        root.update_in(cx, |tabs, w, cx| {
            let mut a = request(0);
            a.image = RgbaImage::from_pixel(1600, 1200, image::Rgba([4, 7, 9, 255]));
            let mut b = request(0);
            b.image = a.image.clone();
            image::imageops::replace(
                &mut b.image,
                &RgbaImage::from_pixel(20, 20, image::Rgba([82, 170, 211, 255])),
                790,
                590,
            );
            tabs.add(a, w, cx);
            tabs.add(b, w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("f3");
        let mut last = None;
        for dpi in [1.0, 1.25, 1.5, 2.0, 1.0] {
            cx.simulate_scale_factor_change(dpi);
            cx.run_until_parked();
            root.update_in(cx, |tabs, w, _| {
                let p = tabs.tools.as_ref().unwrap().preview.as_ref().unwrap();
                let (_, x, y, width, height) = p.detail.as_ref().unwrap();
                let source_center = (*x + *width / 2, *y + *height / 2);
                assert!(source_center.0.abs_diff(799) <= 1 && source_center.1.abs_diff(599) <= 1);
                assert_eq!(p.region, Some(0));
                let viewport = w.viewport_size();
                assert_eq!(*width, ((f32::from(viewport.width) - 68.) * dpi) as u32);
                assert_eq!(*height, ((f32::from(viewport.height) - 174.) * dpi) as u32);
                if let Some((previous_dpi, previous_width)) = last {
                    assert!((previous_dpi < dpi) == (previous_width < *width));
                }
                last = Some((dpi, *width));
            });
        }
    }

    #[test]
    fn fitted_preview_scale_is_capped_at_one_device_pixel_per_image_pixel() {
        for dpi in [1.0, 1.25, 1.5, 2.0] {
            assert_eq!(super::preview_scale(3.0, f32::INFINITY, dpi) * dpi, 1.0);
            let fitted = super::preview_scale(0.3, 0.5, dpi);
            assert_eq!(fitted, 0.3);
        }
    }

    #[gpui::test]
    fn original_pixel_inspector_centers_and_wraps_differences(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(400.)));
        root.update_in(cx, |tabs, w, cx| {
            let mut a = request(0);
            a.image = RgbaImage::from_pixel(1100, 820, image::Rgba([4, 7, 9, 255]));
            let mut b = request(0);
            b.image = a.image.clone();
            for (x, y) in [(2, 5), (1095, 814)] {
                image::imageops::replace(
                    &mut b.image,
                    &RgbaImage::from_pixel(4, 4, image::Rgba([80, 90, 100, 255])),
                    x,
                    y,
                );
            }
            tabs.add(a, w, cx);
            tabs.add(b, w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            let p = tabs.tools.as_mut().unwrap().preview.as_mut().unwrap();
            p.inspect(w, 1, (0, 0));
            assert_eq!(p.region, Some(0));
            assert_eq!(p.detail.as_ref().unwrap().1, 0);
            p.inspect(w, -1, (0, 0));
            assert_eq!(p.region, Some(1));
            let (_, x, y, width, height) = p.detail.as_ref().unwrap();
            assert_eq!((x + width, y + height), (1100, 820));
            p.inspect(w, 0, (-9999, -9999));
            assert_eq!(p.detail.as_ref().unwrap().1, 0);
            tabs.process(w, cx);
            assert_eq!(
                tabs.tabs[2]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .image
                    .dimensions(),
                (1100, 820)
            );
        });
    }

    #[gpui::test]
    fn keyboard_and_canvas_pointer_input_reach_the_active_tab(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px, size};
        let (root, cx) = setup(cx);
        cx.simulate_resize(size(px(1280.), px(800.)));
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        let first = root.update_in(cx, |tabs, _, _| {
            assert_eq!(tabs.active, 0);
            tabs.tabs[0].view.clone()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let (edge, zoom) = first.update(cx, |v, _| {
            let edge = v.placement.to_window(sharex_annotate::Point::new(80., 15.));
            (edge, v.effective_zoom())
        });
        let control = Modifiers {
            control: true,
            ..Default::default()
        };
        let dest = point(edge.x + px(20. * zoom), edge.y);
        cx.simulate_mouse_move(edge, None, control);
        cx.simulate_mouse_down(edge, MouseButton::Left, control);
        cx.simulate_mouse_move(dest, MouseButton::Left, control);
        cx.simulate_mouse_up(dest, MouseButton::Left, control);
        cx.run_until_parked();
        first.update(cx, |v, _| assert_eq!(v.editor.document.width(), 100));
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            assert_eq!(tabs.active, 1);
            assert_eq!(tabs.tabs[1].view.read(cx).editor.document.width(), 80);
        });
    }

    #[gpui::test]
    fn save_all_stops_on_cancel_and_retries_only_unsaved_tabs(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        let writes = Rc::new(RefCell::new(Vec::new()));
        let closed = Rc::new(RefCell::new(Vec::new()));
        root.update_in(cx, |tabs, w, cx| {
            for n in [1, 2, 3] {
                let mut r = request(n);
                r.label = Some(format!("image {n}"));
                let saved = writes.clone();
                let finished = closed.clone();
                r.done = Some(Box::new(move |_, _| finished.borrow_mut().push(n)));
                r.config.services.save = Some(Rc::new(move |image, _, done, cx| {
                    saved.borrow_mut().push(image[(0, 0)][0]);
                    let path = (saved.borrow().len() != 2).then(|| format!("image{n}.png").into());
                    cx.defer(move |cx| done(path, cx));
                }));
                tabs.add(r, w, cx);
            }
            assert!(!tabs.close_all(false, w, cx));
            tabs.start_save_all(w, cx);
            tabs.start_save_all(w, cx);
        });
        cx.run_until_parked();
        assert_eq!(*writes.borrow(), vec![1, 2]);
        assert!(closed.borrow().is_empty());
        root.update_in(cx, |tabs, w, cx| {
            assert!(tabs.prompt && tabs.error.is_some());
            assert_eq!(tabs.tabs.len(), 3);
            assert!(!tabs.tabs[0].view.read(cx).is_dirty());
            assert!(tabs.tabs[1].view.read(cx).is_dirty());
            tabs.start_save_all(w, cx);
        });
        cx.run_until_parked();
        assert_eq!(*writes.borrow(), vec![1, 2, 2, 3]);
        assert_eq!(*closed.borrow(), vec![1, 2, 3]);
    }

    #[gpui::test]
    fn incoming_capture_interrupts_close_all(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            let mut r = request(1);
            r.label = Some("unsaved".into());
            r.config.services.save = Some(Rc::new(|_, _, done, cx| {
                cx.defer(move |cx| done(Some("image1.png".into()), cx))
            }));
            tabs.add(r, w, cx);
            assert!(!tabs.close_all(false, w, cx));
            tabs.start_save_all(w, cx);
            tabs.add(request(2), w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            assert!(tabs.saving_all.is_none() && !tabs.prompt);
            assert_eq!((tabs.tabs.len(), tabs.active), (2, 1));
        });
    }

    #[gpui::test]
    fn ctrl_f4_closes_one_clean_tab(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
        });
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_keystrokes("ctrl-f4");
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            assert_eq!(tabs.tabs.len(), 1);
            assert_eq!(
                tabs.tabs[0].view.read(cx).editor.document.image[(0, 0)][0],
                1
            );
        });
    }

    #[gpui::test]
    fn tab_switch_and_close_only_finish_the_intended_task(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        let results = Rc::new(RefCell::new(vec![]));
        root.update_in(cx, |tabs, w, cx| {
            for n in [1, 2] {
                let mut r = request(n);
                let sink = results.clone();
                r.done = Some(Box::new(move |out, _| {
                    sink.borrow_mut().push((n, out.map(|im| im[(0, 0)][0])))
                }));
                tabs.add(r, w, cx);
            }
            assert_eq!(tabs.active, 1);
            cycle(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            assert_eq!(tabs.active, 0);
            assert!(!tabs.close_all(false, w, cx));
            assert!(tabs.prompt);
            tabs.cancel(w, cx);
            tabs.tabs[0]
                .view
                .update(cx, |v, cx| v.finish_task(true, w, cx));
        });
        cx.run_until_parked();
        assert_eq!(*results.borrow(), vec![(1, Some(1))]);
        root.update_in(cx, |tabs, w, cx| {
            assert_eq!(tabs.tabs.len(), 1);
            assert_eq!(
                tabs.tabs[0].view.read(cx).editor.document.image[(0, 0)][0],
                2
            );
            assert!(tabs.close_all(true, w, cx));
        });
        cx.run_until_parked();
        assert_eq!(*results.borrow(), vec![(1, Some(1)), (2, None)]);
    }

    #[gpui::test]
    fn customized_combination_uses_selected_order_and_rejects_invalid_margins(
        cx: &mut TestAppContext,
    ) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(5), w, cx);
            tabs.add(request(99), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
            let tools = tabs.tools.as_mut().unwrap();
            tools.selected.swap(0, 1);
            tools.options.captions = true;
            tools.fields[1]
                .1
                .update(cx, |s, cx| s.set_value("501", w, cx));
            tabs.process(w, cx);
            assert!(tabs.error.is_some());
            assert!(!tabs.busy);
            let tools = tabs.tools.as_mut().unwrap();
            tools.fields[1]
                .1
                .update(cx, |s, cx| s.set_value("5", w, cx));
            tools.titles[0].update(cx, |s, cx| s.set_value("After", w, cx));
            tabs.process(w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            let result = &tabs.tabs[2].view.read(cx).editor.document.image;
            assert_eq!(result.dimensions(), (190, 99));
            assert_eq!(result[(5, 34)][0], 99);
            assert_eq!(result[(105, 34)][0], 5);
        });
    }

    #[gpui::test]
    fn swapping_comparison_reverses_both_offsets_and_reset_clears_alignment(
        cx: &mut TestAppContext,
    ) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            t.fields[2].1.update(cx, |s, cx| s.set_value("7", w, cx));
            t.fields[3].1.update(cx, |s, cx| s.set_value("-5", w, cx));
            t.swap_pair(w, cx);
            assert_eq!(t.selected, vec![1, 0]);
            assert_eq!(t.fields[2].1.read(cx).value().as_ref(), "-7");
            assert_eq!(t.fields[3].1.read(cx).value().as_ref(), "5");
            t.options.align = true;
            t.reset_alignment(w, cx);
            assert!(!t.options.align);
            for (_, field) in &t.fields[2..4] {
                assert_eq!(field.read(cx).value().as_ref(), "0");
            }
        });
    }

    #[gpui::test]
    fn auto_align_replaces_old_offsets_and_keeps_the_preview_current(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            let mut original = request(255);
            let rect = RgbaImage::from_pixel(20, 18, image::Rgba([5, 0, 0, 255]));
            image::imageops::replace(&mut original.image, &rect, 15, 10);
            let mut moved = request(255);
            image::imageops::replace(&mut moved.image, &original.image, 5, 3);
            tabs.add(original, w, cx);
            tabs.add(moved, w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            t.fields[2].1.update(cx, |s, cx| s.set_value("90", w, cx));
            t.options.align = true;
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            assert!(tabs.has_current_preview(cx));
            let t = tabs.tools.as_ref().unwrap();
            assert!(!t.options.align);
            assert_eq!(t.fields[2].1.read(cx).value().as_ref(), "-5");
            assert_eq!(t.fields[3].1.read(cx).value().as_ref(), "-3");
            let stats = &t.preview.as_ref().unwrap().stats;
            assert_eq!(
                (stats.changed, stats.compared, stats.regions),
                (0, 75 * 57, 0)
            );
        });
    }

    #[gpui::test]
    fn compare_tolerance_is_a_percentage_rounded_to_channel_values(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(0), w, cx);
            tabs.add(request(26), w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            let t = tabs.tools.as_mut().unwrap();
            assert!(t.preview.as_ref().unwrap().label.contains("· 0 / 4800 px"));
            t.fields[0].1.update(cx, |s, cx| s.set_value("9", w, cx));
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            assert!(
                tabs.tools
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .label
                    .contains("· 4800 / 4800 px")
            );
        });
    }

    #[gpui::test]
    fn preview_follows_settings_without_creating_tabs(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            // Exercise the full scheduling and completion path without a wall-clock delay.
            tabs.preview_delay = std::time::Duration::ZERO;
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
        });
        let update = |cx: &mut VisualTestContext| {
            cx.update(|w, cx| w.draw(cx).clear(cx));
            cx.run_until_parked();
        };
        update(cx);
        root.update_in(cx, |tabs, w, cx| {
            assert!(tabs.has_current_preview(cx));
            let t = tabs.tools.as_mut().unwrap();
            assert_eq!(t.preview.as_ref().unwrap().dimensions, (220, 100));
            t.options.vertical = true;
            t.fields[1]
                .1
                .update(cx, |field, cx| field.set_value("7", w, cx));
            assert!(!tabs.has_current_preview(cx));
        });
        update(cx);
        root.update_in(cx, |tabs, w, cx| {
            assert_eq!(tabs.tabs.len(), 2);
            assert_eq!(
                tabs.tools
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .dimensions,
                (94, 154)
            );
            tabs.process(w, cx);
            assert_eq!(tabs.tabs.len(), 3);
            assert_eq!(
                tabs.tabs[2]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .image
                    .dimensions(),
                (94, 154)
            );
        });
    }

    #[gpui::test]
    fn closing_a_running_preview_cannot_overwrite_a_new_dialog(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(10), w, cx);
            tabs.add(request(20), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
            tabs.start_render(true, w, cx);
            tabs.cancel(w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            assert_eq!(tabs.tabs.len(), 2);
            assert!(tabs.tools.as_ref().unwrap().preview.is_none());
            assert!(!tabs.rendering);
        });
    }

    #[gpui::test]
    fn preview_does_not_create_a_document_until_accepted(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(1), w, cx);
            tabs.add(request(2), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
            tabs.start_render(true, w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            assert_eq!(tabs.tabs.len(), 2);
            let result = tabs.clear_preview(w).unwrap();
            tabs.add(result, w, cx);
            assert!(tabs.tabs[2].view.read(cx).is_dirty());
        });
    }
    #[gpui::test]
    fn capture_gets_the_file_menu_and_insert_options(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            let mut req = request(40);
            req.config.show_file_menu = false;
            req.done = Some(Box::new(|_, _| {}));
            tabs.add(req, w, cx);
            tabs.tabs[0].view.update(cx, |v, cx| {
                assert!(v.config.show_file_menu);
                v.editor.options.other.insert("PasteIntoBoard".into(), false.into());
                v.insert_external_image(RgbaImage::new(5, 5), None, w, cx);
                assert!(matches!(
                    v.modal,
                    Some(crate::view::Modal::InsertImage { .. })
                ));
            });
        });
    }

    #[gpui::test]
    fn capture_inserts_an_editable_board_by_default(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(40), w, cx);
            tabs.tabs[0].view.update(cx, |v, cx| {
                let original = v.editor.document.image.clone();
                let red = image::Rgba([180, 0, 0, 255]);
                v.insert_external_image(RgbaImage::from_pixel(5, 5, red), None, w, cx);
                assert!(v.modal.is_none());
                let cards: Vec<_> = v.editor.document.annotations.iter().filter(|a| a.is_board_card()).collect();
                assert_eq!(cards.len(), 2);
                let position = cards[1].start;
                assert_eq!(v.editor.selected().unwrap().id, cards[1].id);
                let exported = v.exported();
                assert_eq!(exported[(0, 0)], original[(0, 0)]);
                assert_eq!(exported[(position.x as u32, position.y as u32)], red);
                v.editor.undo();
                assert!(v.editor.document.board.is_none());
                assert_eq!(v.exported(), *original);
            });
        });
    }

    #[gpui::test]
    fn insert_on_each_side_is_one_undoable_bitmap_edit(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(42), w, cx);
            tabs.tabs[0].view.update(cx, |v, cx| {
                assert!(!v.editor.options.quick_crop);
                assert_eq!(v.editor.options.text_font_family, "Arial");
                for (side, size, at) in [
                    (InsertPlacement::CanvasExpandLeft, (110, 60), (0, 0)),
                    (InsertPlacement::CanvasExpandRight, (110, 60), (100, 0)),
                    (InsertPlacement::CanvasExpandDown, (80, 90), (0, 80)),
                ] {
                    let image = RgbaImage::from_pixel(10, 10, image::Rgba([180, 0, 0, 255]));
                    v.insert_image_with(image, None, side, w, cx);
                    assert_eq!(v.editor.document.image.dimensions(), size);
                    assert_eq!(v.editor.document.image[at][0], 180);
                    assert!(v.editor.document.annotations.is_empty());
                    v.editor.undo();
                    assert_eq!(v.editor.document.image.dimensions(), (80, 60));
                    assert_eq!(v.editor.document.image[(0, 0)][0], 42);
                }
            });
        });
    }
    #[gpui::test]
    fn compare_and_combine_leave_the_original_tabs_intact(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(10), w, cx);
            tabs.add(request(100), w, cx);
            tabs.show_tools(Mode::Highlight, w, cx);
            tabs.process(w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            assert_eq!(tabs.tabs.len(), 3);
            assert_eq!(
                tabs.tabs[2].view.read(cx).editor.document.image[(0, 0)][0],
                162
            );
            tabs.show_tools(Mode::Combine, w, cx);
            tabs.process(w, cx);
        });
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, cx| {
            assert_eq!(tabs.active, 3);
            assert_eq!(
                tabs.tabs[3]
                    .view
                    .read(cx)
                    .editor
                    .document
                    .image
                    .dimensions(),
                (320, 100)
            );
            assert_eq!(
                tabs.tabs[0].view.read(cx).editor.document.image[(0, 0)][0],
                10
            );
            assert_eq!(
                tabs.tabs[1].view.read(cx).editor.document.image[(0, 0)][0],
                100
            );
        });
    }

    #[gpui::test]
    fn quick_expand_respects_crop_and_board_and_board_text_returns_to_select(
        cx: &mut TestAppContext,
    ) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(50), w, cx);
            tabs.tabs[0].view.update(cx, |v, cx| {
                v.editor.set_tool(sharex_annotate::EditorTool::Rectangle);
                assert!(v.show_expand_handles());
                let edge = v
                    .placement
                    .to_window(sharex_annotate::Point::new(80., 30.));
                assert!(!v.quick_expand_edges_at(edge, true).is_none());

                v.editor.set_tool(sharex_annotate::EditorTool::Crop);
                assert!(!v.show_expand_handles());
                assert!(v.quick_expand_edges_at(edge, true).is_none());

                v.editor.set_tool(sharex_annotate::EditorTool::CutOut);
                assert!(!v.show_expand_handles());
                assert!(v.quick_expand_edges_at(edge, true).is_none());

                // Entering board hides expand handles and disables Ctrl+drag quick expand.
                v.editor.set_tool(sharex_annotate::EditorTool::Rectangle);
                v.insert_external_image(
                    RgbaImage::from_pixel(10, 10, image::Rgba([200, 10, 10, 255])),
                    None,
                    w,
                    cx,
                );
                assert!(!v.show_expand_handles());
                let board_edge = v
                    .placement
                    .to_window(sharex_annotate::Point::new(
                        v.editor.document.width() as f32,
                        30.,
                    ));
                assert!(v.quick_expand_edges_at(board_edge, true).is_none());

                // Committing text on a board returns to Select unless KeepToolAfterDrawing is set.
                v.editor.set_tool(sharex_annotate::EditorTool::Text);
                v.editor.press(
                    sharex_annotate::Point::new(10., 10.),
                    sharex_annotate::Modifiers::default(),
                );
                v.editor.release(
                    sharex_annotate::Point::new(10., 10.),
                    sharex_annotate::Modifiers::default(),
                );
                crate::text_box::sync_text_box(v, w, cx);
                v.commit_text(w, cx);
                assert_eq!(v.editor.tool, sharex_annotate::EditorTool::Select);

                v.editor
                    .options
                    .other
                    .insert("KeepToolAfterDrawing".into(), true.into());
                v.editor.set_tool(sharex_annotate::EditorTool::Text);
                v.editor.press(
                    sharex_annotate::Point::new(15., 15.),
                    sharex_annotate::Modifiers::default(),
                );
                v.editor.release(
                    sharex_annotate::Point::new(15., 15.),
                    sharex_annotate::Modifiers::default(),
                );
                crate::text_box::sync_text_box(v, w, cx);
                v.commit_text(w, cx);
                assert_eq!(v.editor.tool, sharex_annotate::EditorTool::Text);
            });
        });
    }

    #[gpui::test]
    fn enter_submits_combine_dialog_when_canvas_focus_holds_dialog(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        root.update_in(cx, |tabs, w, cx| {
            tabs.add(request(10), w, cx);
            tabs.add(request(80), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            assert!(tabs.tools.is_none());
            assert_eq!(tabs.tabs.len(), 3);
            assert_eq!(tabs.active, 2);
        });
    }

    #[gpui::test]
    fn combine_title_presets_and_single_image_match_csharp_behavior(cx: &mut TestAppContext) {
        let (root, cx) = setup(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
        root.update_in(cx, |tabs, w, cx| {
            tabs.preview_delay = std::time::Duration::ZERO;
            tabs.add(request(11), w, cx);
            tabs.add(request(22), w, cx);
            tabs.show_tools(Mode::Combine, w, cx);
            let t = tabs.tools.as_mut().unwrap();
            assert_eq!(t.title_preset, 0);
            assert_eq!(t.marked, vec![1]);
            assert_eq!(t.titles[0].read(cx).value().as_ref(), "Expected");
            assert_eq!(t.titles[1].read(cx).value().as_ref(), "Actual");

            // Reordering with a non-custom preset keeps positional preset titles.
            t.drag_group(1, 0);
            t.after_list_changed(&tabs.tabs, w, cx);
            assert_eq!(t.selected, [1, 0]);
            assert_eq!(t.titles[1].read(cx).value().as_ref(), "Expected");
            assert_eq!(t.titles[0].read(cx).value().as_ref(), "Actual");

            // Manual edit switches preset to Custom so subsequent reorders preserve it.
            t.titles[1].update(cx, |s, cx| s.set_value("My Custom", w, cx));
            t.sync_custom_preset(cx);
            assert!(t.is_custom_preset());
            t.drag_group(0, 1);
            t.after_list_changed(&tabs.tabs, w, cx);
            assert_eq!(t.titles[1].read(cx).value().as_ref(), "My Custom");
        });
        // Render wide & narrow layouts, plus open combo & context menu, with zero panics.
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.run_until_parked();
        root.update_in(cx, |tabs, _, _| {
            let t = tabs.tools.as_mut().unwrap();
            assert!(t.preview.is_some());
            t.options.captions = true;
            t.open_combo = Some(super::CombineCombo::Titles);
            t.menu = Some(gpui::point(gpui::px(120.), gpui::px(120.)));
        });
        cx.simulate_resize(gpui::size(gpui::px(680.), gpui::px(560.)));
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.run_until_parked();

        // Removing down to 1 image still previews and combines cleanly like C# CombineTabsWindow.
        root.update_in(cx, |tabs, w, cx| {
            let t = tabs.tools.as_mut().unwrap();
            t.open_combo = None;
            t.menu = None;
            t.mark(0, false, false);
            t.strip_action(StripAction::Remove, w, cx);
            assert_eq!(t.selected.len(), 1);
        });
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.run_until_parked();
        root.update_in(cx, |tabs, w, cx| {
            assert!(tabs.has_current_preview(cx));
            tabs.process(w, cx);
            assert_eq!(tabs.tabs.len(), 3);
        });
    }
}
