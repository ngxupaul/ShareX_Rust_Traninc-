//! The canvas size tool (`EditorView.CanvasResize`): a frame with handles around the image. Dragging an edge outward
//! adds room filled with the canvas fill color, dragging it inward crops. A panel under the frame shows the new size,
//! the fill color, Apply and Cancel. Enter or a double click applies, Escape or a right click cancels.

use crate::toolbar::ToolbarHost;
use crate::view::EditorView;
use gpui::{
    div, fill, point, px, size, AnyElement, AppContext, Bounds, BorderStyle, Context, Corners, CursorStyle, Edges as GEdges,
    Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Subscription, Window,
};
use sharex_annotate::canvas_resize::{self, Edges};
use sharex_annotate::{Changes, Rect, Rgba8};
use sharex_l10n::{image_editor as s, tr};
use sharex_ui::color_picker::{ColorPicker, ColorPickerEvent};
use sharex_ui::hsla;

/// Free room shown around the image while the tool is open, as a share of the view (`CanvasResizeRoomFactor`).
const ROOM_FACTOR: f32 = 0.3;
/// A bigger image is zoomed out to this share of the view so the whole frame shows (`CanvasResizeFitFactor`).
const FIT_FACTOR: f32 = 0.7;
const HANDLE_SIZE: f32 = 12.0;

pub(crate) struct CanvasResize {
    /// The new canvas in image pixels; the image's own rectangle means no change.
    pub(crate) rect: Rect,
    /// The edges being dragged, where the drag started (image pixels) and the frame then.
    drag: Option<(Edges, sharex_annotate::Point, Rect)>,
    /// The frame edges under the pointer, for the cursor.
    hover: Edges,
    /// The zoom before the tool zoomed out, put back when it closes.
    saved_zoom: Option<f32>,
    fill_picker: Option<(Entity<ColorPicker>, Subscription)>,
}

/// What the canvas paints for the tool.
#[derive(Clone)]
pub(crate) struct CanvasResizePaint {
    frame: Rect,
    fill: Rgba8,
    accent: Rgba8,
    checker: (Rgba8, Rgba8),
    quick: bool,
}

/// WCAG contrast ratio of two colors.
fn contrast(a: Rgba8, b: Rgba8) -> f32 {
    let lum = |c: Rgba8| {
        let ch = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Black or white, whichever stands out more from `c` (`AccentPalette.GetHaloColor`).
fn halo(c: Rgba8) -> Rgba8 {
    if contrast(c, Rgba8::BLACK) >= contrast(c, Rgba8::WHITE) { Rgba8::BLACK } else { Rgba8::WHITE }
}

fn cursor(e: Edges) -> CursorStyle {
    match (e.horizontal(), e.vertical()) {
        (true, true) if (e.left && e.top) || (e.right && e.bottom) => CursorStyle::ResizeUpLeftDownRight,
        (true, true) => CursorStyle::ResizeUpRightDownLeft,
        (true, false) => CursorStyle::ResizeLeftRight,
        _ => CursorStyle::ResizeUpDown,
    }
}

impl EditorView {
    pub(crate) fn canvas_size_active(&self) -> bool {
        self.canvas_resize.is_some()
    }

    pub(crate) fn quick_expand_edges_at(&self, p: Point<Pixels>, ctrl: bool) -> Edges {
        if !self.tabbed
            || self.editor.document.board.is_some()
            || self.canvas_resize.is_some()
            || self.editor.pending_crop.is_some()
            || self.effect_panel_open()
            || self.modal.is_some()
            || matches!(
                self.editor.tool,
                sharex_annotate::EditorTool::Crop | sharex_annotate::EditorTool::CutOut
            )
        {
            return Edges::NONE;
        }
        let rect = self.editor.document.image_rect();
        let a = self.placement.to_window(rect.top_left());
        let b = self.placement.to_window(rect.bottom_right());
        let bounds = Rect::new(a.x.into(), a.y.into(), b.x.into(), b.y.into());
        let edges = canvas_resize::hit_test(bounds, sharex_annotate::Point::new(p.x.into(), p.y.into()));
        if edges.is_none() {
            return Edges::NONE;
        }
        if !ctrl {
            let grip = edges.handle_position(bounds);
            if !self.show_expand_handles()
                || (grip.x - f32::from(p.x)).abs() > 6.
                || (grip.y - f32::from(p.y)).abs() > 6.
            {
                return Edges::NONE;
            }
        }
        edges
    }

    pub(crate) fn quick_expand_cursor(&self) -> Option<CursorStyle> {
        if self.canvas_resize.is_some() || self.pointer_down {
            return None;
        }
        let ip = self.hover_point?;
        let edges = self.quick_expand_edges_at(self.placement.to_window(ip), false);
        (!edges.is_none()).then(|| cursor(edges))
    }

    pub(crate) fn start_quick_resize(&mut self, e: &gpui::MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let edges = self.quick_expand_edges_at(e.position, e.modifiers.control);
        if edges.is_none() {
            return false;
        }
        let rect = self.editor.document.image_rect();
        self.commit_text(window, cx);
        self.editor.pending_crop = None;
        let start = self.placement.to_image(e.position);
        self.quick_resize = true;
        self.canvas_resize = Some(CanvasResize { rect, drag: Some((edges, start, rect)), hover: edges, saved_zoom: None, fill_picker: None });
        cx.notify();
        true
    }

    /// The Canvas size item: opens the tool, or applies it when it is open (`OnCanvasSizeModeRequested`).
    pub(crate) fn toggle_canvas_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_resize.is_some() {
            self.confirm_canvas_size(window, cx);
        } else {
            self.begin_canvas_size(window, cx);
        }
    }

    /// Finishes text, a pending crop and the selection, then shows the frame, zooming out when the image does not fit
    /// (`BeginCanvasResize`, `StartCanvasResize`).
    fn begin_canvas_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_text(window, cx);
        let mut changes = self.editor.cancel_interaction();
        self.editor.pending_crop = None;
        changes = changes | self.editor.select(None);
        self.apply(changes | Changes::CONTENT, window, cx);
        let (w, h) = (self.editor.document.width() as f32, self.editor.document.height() as f32);
        let mut saved_zoom = None;
        let host = self.placement.host.size;
        let (hw, hh) = (f32::from(host.width), f32::from(host.height));
        if hw > 0.0 && hh > 0.0 {
            // `fit` is in window pixels per image pixel, like the effective zoom; the new zoom is in the picker's units.
            let fit = (hw * FIT_FACTOR / w).min(hh * FIT_FACTOR / h);
            let effective = self.effective_zoom();
            if fit < effective * 0.99 {
                let zoom = ((self.zoom * fit / effective * 100.0).floor() / 100.0).max(0.05);
                if zoom < self.zoom {
                    saved_zoom = Some(self.zoom);
                    self.set_zoom(zoom, None, cx);
                }
            }
        }
        self.canvas_resize = Some(CanvasResize { rect: Rect::new(0.0, 0.0, w, h), drag: None, hover: Edges::NONE, saved_zoom, fill_picker: None });
        self.ensure_canvas_room();
        self.layer_dirty = true;
        cx.notify();
    }

    /// Applies the new canvas size (`TryConfirmCanvasResize`).
    pub(crate) fn confirm_canvas_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.canvas_resize.as_ref() else { return };
        let (left, top, right, bottom) = canvas_resize::amounts(state.rect, self.editor.document.width(), self.editor.document.height());
        let saved = state.saved_zoom;
        // Keep the new top-left corner where it is on screen.
        let corner = self.placement.to_window(state.rect.top_left());
        self.end_canvas_size(window, cx);
        if (left, top, right, bottom) == (0, 0, 0, 0) {
            return;
        }
        let changes = self.editor.resize_canvas(left, top, right, bottom, self.editor.options.canvas_fill_color);
        if saved.is_none() {
            let host = self.placement.host.origin;
            self.scroll.x = f32::from(host.x - corner.x);
            self.scroll.y = f32::from(host.y - corner.y);
        }
        self.apply(changes, window, cx);
    }

    /// Closes the tool without changing the canvas (`CancelCanvasResize`).
    pub(crate) fn cancel_canvas_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_resize.is_some() {
            self.end_canvas_size(window, cx);
        }
    }

    /// Removes the frame and the room around the image, keeping the image where it is, and puts back the zoom.
    fn end_canvas_size(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.quick_resize = false;
        let Some(state) = self.canvas_resize.take() else { return };
        self.scroll.x -= self.room.0;
        self.scroll.y -= self.room.1;
        self.room = (0.0, 0.0);
        if let Some(zoom) = state.saved_zoom {
            self.set_zoom(zoom, None, cx);
        }
        self.layer_dirty = true;
        cx.notify();
    }

    /// Grows the room around the image so the frame can be dragged past it, the same on opposite sides
    /// (`EnsureCanvasResizeRoom`). The room only grows while the tool is open.
    fn ensure_canvas_room(&mut self) {
        let Some(state) = self.canvas_resize.as_ref() else { return };
        let r = state.rect;
        let (w, h) = (self.editor.document.width() as f32, self.editor.document.height() as f32);
        let host = self.placement.host.size;
        let zoom = self.effective_zoom();
        let room_x = f32::from(host.width) * ROOM_FACTOR + (-r.left).max(0.0).max((r.right - w).max(0.0)) * zoom;
        let room_y = f32::from(host.height) * ROOM_FACTOR + (-r.top).max(0.0).max((r.bottom - h).max(0.0)) * zoom;
        let (gx, gy) = (room_x.max(self.room.0) - self.room.0, room_y.max(self.room.1) - self.room.1);
        // Growing the room on the left and top moves the image: scroll with it.
        self.scroll.x += gx;
        self.scroll.y += gy;
        self.room = (self.room.0 + gx, self.room.1 + gy);
    }

    /// The frame in window pixels.
    fn canvas_frame_bounds(&self) -> Option<Rect> {
        let r = self.canvas_resize.as_ref()?.rect;
        let a = self.placement.to_window(r.top_left());
        let b = self.placement.to_window(r.bottom_right());
        Some(Rect::new(f32::from(a.x), f32::from(a.y), f32::from(b.x), f32::from(b.y)))
    }

    /// The frame edges under a window point.
    pub(crate) fn canvas_size_edges_at(&self, p: Point<Pixels>) -> Edges {
        match self.canvas_frame_bounds() {
            Some(f) => canvas_resize::hit_test(f, sharex_annotate::Point::new(f32::from(p.x), f32::from(p.y))),
            None => Edges::NONE,
        }
    }

    /// The cursor while the tool is open.
    pub(crate) fn canvas_size_cursor(&self) -> Option<CursorStyle> {
        let state = self.canvas_resize.as_ref()?;
        let edges = state.drag.map_or(state.hover, |(e, ..)| e);
        Some(if edges.is_none() { CursorStyle::Arrow } else { cursor(edges) })
    }

    /// A press while the tool is open (`OnCanvasResizePointerPressed`): right click cancels, a press on the frame
    /// starts dragging its edges, a double click elsewhere applies.
    pub(crate) fn canvas_size_mouse_down(&mut self, e: &gpui::MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e.button {
            gpui::MouseButton::Right => self.cancel_canvas_size(window, cx),
            gpui::MouseButton::Left => {
                let edges = self.canvas_size_edges_at(e.position);
                if edges.is_none() {
                    if e.click_count == 2 {
                        self.confirm_canvas_size(window, cx);
                    }
                    return;
                }
                let start = self.placement.to_image(e.position);
                if let Some(state) = self.canvas_resize.as_mut() {
                    state.fill_picker = None;
                    state.drag = Some((edges, start, state.rect));
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Drags the frame's edges, scrolling when the pointer leaves the view (`OnCanvasResizePointerMoved`).
    pub(crate) fn canvas_size_mouse_move(&mut self, e: &gpui::MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.canvas_resize.as_ref() else { return false };
        let Some((edges, start, start_rect)) = state.drag else {
            let hover = self.canvas_size_edges_at(e.position);
            if let Some(state) = self.canvas_resize.as_mut() {
                if state.hover != hover {
                    state.hover = hover;
                    cx.notify();
                }
            }
            return true;
        };
        // `AutoScrollForCanvasResize`: past 16px from the view's edge, scroll by half the distance.
        let host = self.placement.host;
        let (x, y) = (f32::from(e.position.x - host.origin.x), f32::from(e.position.y - host.origin.y));
        let (w, h) = (f32::from(host.size.width), f32::from(host.size.height));
        let auto = |v: f32, len: f32| if v < 16.0 { (v - 16.0) * 0.5 } else if v > len - 16.0 { (v - (len - 16.0)) * 0.5 } else { 0.0 };
        self.scroll.x = (self.scroll.x + auto(x, w)).max(0.0);
        self.scroll.y = (self.scroll.y + auto(y, h)).max(0.0);
        let p = self.placement.to_image(e.position);
        if let Some(state) = self.canvas_resize.as_mut() {
            state.rect = canvas_resize::resize_frame(start_rect, edges, p.x - start.x, p.y - start.y);
        }
        self.ensure_canvas_room();
        self.layer_dirty = true;
        cx.notify();
        true
    }

    pub(crate) fn canvas_size_mouse_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.canvas_resize.as_mut() else { return false };
        if state.drag.take().is_some() {
            cx.notify();
        }
        true
    }

    /// What the canvas paints for the tool.
    pub(crate) fn canvas_size_paint(&self, p: &sharex_theme::Palette) -> Option<CanvasResizePaint> {
        let state = self.canvas_resize.as_ref()?;
        Some(CanvasResizePaint {
            frame: state.rect,
            fill: self.editor.options.canvas_fill_color,
            accent: p.accent_start,
            checker: (p.checker_base, p.checker_alt),
            quick: self.quick_resize,
        })
    }

    /// The panel under the frame (`CreateCanvasResizePanel`, `PlaceCanvasResizePanel`), or during
    /// FastStone-style quick expand the compact dark size + per-side delta readout (`UpdateCanvasExpandPreview`).
    pub(crate) fn canvas_size_panel(&self, p: &sharex_theme::Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.canvas_resize.as_ref()?;
        let frame = self.canvas_frame_bounds()?;
        if self.quick_resize {
            let (left, top, right, bottom) =
                canvas_resize::amounts(state.rect, self.editor.document.width(), self.editor.document.height());
            let dragged = state.drag.map_or(state.hover, |(e, ..)| e);
            let label = format_quick_expand_readout(
                self.editor.document.width(),
                self.editor.document.height(),
                dragged,
                (left, top, right, bottom),
            );
            let host = self.placement.host;
            let (hx, hy) = (f32::from(host.origin.x), f32::from(host.origin.y));
            let (hw, hh) = (f32::from(host.size.width), f32::from(host.size.height));
            let est_w = (label.chars().count() as f32 * 7.0 + 16.0).max(120.0);
            let est_h = 22.0;
            let x = (frame.right + 8.0).clamp(hx + 4.0, (hx + hw - est_w - 4.0).max(hx + 4.0));
            let y = (frame.bottom + 8.0).clamp(hy + 4.0, (hy + hh - est_h - 4.0).max(hy + 4.0));
            return Some(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .bg(hsla(Rgba8::argb(0xDC1E_1E1E)))
                    .text_size(px(12.0))
                    .text_color(hsla(Rgba8::WHITE))
                    .whitespace_nowrap()
                    .child(label)
                    .into_any_element(),
            );
        }
        // Panel size: 32px buttons in a 6px padded row, about 330px wide.
        const PANEL: (f32, f32) = (330.0, 46.0);
        const GAP: f32 = 14.0;
        const EDGE: f32 = 8.0;
        let host = self.placement.host;
        let (hx, hy) = (f32::from(host.origin.x), f32::from(host.origin.y));
        let (hw, hh) = (f32::from(host.size.width), f32::from(host.size.height));
        let mut y = frame.bottom + GAP;
        if y + PANEL.1 > hy + hh - EDGE {
            y = frame.top - GAP - PANEL.1;
        }
        if y < hy + EDGE {
            y = hy + hh - PANEL.1 - EDGE;
        }
        let x = ((frame.left + frame.right) / 2.0 - PANEL.0 / 2.0).clamp(hx + EDGE, (hx + hw - PANEL.0 - EDGE).max(hx + EDGE));
        let y = y.clamp(hy + EDGE, (hy + hh - PANEL.1 - EDGE).max(hy + EDGE));

        let size_text = format!("{} × {}", state.rect.width().round() as i64, state.rect.height().round() as i64);
        let fill_color = self.editor.options.canvas_fill_color;
        let picker_open = state.fill_picker.as_ref().map(|(picker, _)| picker.clone());
        let hover = hsla(p.control_background_hover);
        let button = |id: &'static str, label: &'static str, bg: Rgba8| {
            div()
                .id(id)
                .h(px(32.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .rounded(px(4.0))
                .border_1()
                .border_color(hsla(p.border))
                .bg(hsla(bg))
                .hover(move |s| s.bg(hover))
                .cursor_pointer()
                .child(label)
        };
        let color_button = div().relative().child(
            sharex_ui::controls::DropdownButton::new("canvas-fill", div().mr(px(6.0)).child(sharex_ui::controls::color_swatch(fill_color, 24.0, 4.0, false, p)))
                .height(32.0)
                .open(picker_open.is_some())
                .tooltip(tr(s::EditorView_CanvasSizeFillColor))
                .on_click(cx.listener(move |this: &mut EditorView, _, window, cx| this.toggle_canvas_fill_picker(fill_color, window, cx))),
        );
        let color_button = match picker_open {
            Some(picker) => color_button.child(
                sharex_ui::dismiss::popup(
                    div()
                        .absolute()
                        .bottom(px(40.0))
                        .left_0()
                        .child(
                            div()
                                .id("canvas-fill-popup")
                                .occlude()
                                .bg(hsla(p.control_background))
                                .border_1()
                                .border_color(hsla(p.border))
                                .rounded(px(4.0))
                                .p(px(8.0))
                                .child(picker),
                        ),
                )
                .with_priority(2),
            ),
            None => color_button,
        };
        Some(
            div()
                .id("canvas-size-panel")
                .occlude()
                .absolute()
                .left(px(x))
                .top(px(y))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(hsla(p.border))
                .bg(hsla(p.background_toolbar))
                .cursor(CursorStyle::Arrow)
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().min_w(px(96.0)).font_weight(gpui::FontWeight::SEMIBOLD).child(size_text))
                .child(color_button)
                .child(button("canvas-apply", tr(s::EditorView_CanvasSizeApply), p.background_popup).on_click(cx.listener(|this, _, window, cx| this.confirm_canvas_size(window, cx))))
                .child(button("canvas-cancel", tr(s::EditorView_CanvasSizeCancel), p.control_background).on_click(cx.listener(|this, _, window, cx| this.cancel_canvas_size(window, cx))))
                .into_any_element(),
        )
    }

    /// Whether the fill color picker's hex field has the keyboard focus.
    pub(crate) fn canvas_fill_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.canvas_resize.as_ref().and_then(|s| s.fill_picker.as_ref()).is_some_and(|(p, _)| p.read(cx).is_typing(window, cx))
    }

    /// Opens or closes the fill color picker; a new color applies at once and is kept in the options.
    fn toggle_canvas_fill_picker(&mut self, color: Rgba8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.canvas_resize.as_mut() else { return };
        if let Some((picker, _)) = state.fill_picker.take() {
            let (c, original) = {
                let p = picker.read(cx);
                (p.color(), p.original())
            };
            if c != original {
                sharex_ui::color_picker::add_recent_color(c, cx);
            }
            cx.notify();
            return;
        }
        let picker = cx.new(|cx| ColorPicker::new(color, window, cx));
        let sub = cx.subscribe_in(&picker, window, |this: &mut EditorView, _, e: &ColorPickerEvent, _, cx| {
            if let ColorPickerEvent::Changed(c) = *e {
                this.editor.options.canvas_fill_color = c;
                this.layer_dirty = true;
                cx.notify();
            }
        });
        state.fill_picker = Some((picker, sub));
        cx.notify();
    }
}

/// Paints the tool (`UpdateCanvasResizeVisuals`), or during quick expand TRANINC's dashed
/// DeepSkyBlue/OrangeRed preview rectangle (`UpdateCanvasExpandPreview`).
pub(crate) fn paint(state: &CanvasResizePaint, image: (f32, f32), to_window: impl Fn(sharex_annotate::Point) -> Point<Pixels>, zoom: f32, window: &mut Window) {
    let to = |r: Rect| {
        let (a, b) = (to_window(r.top_left()), to_window(r.bottom_right()));
        Bounds::from_corners(a, b)
    };
    let image_rect = Rect::new(0.0, 0.0, image.0, image.1);
    if state.quick {
        let (l, t, r, b) = canvas_resize::amounts(state.frame, image.0.round() as u32, image.1.round() as u32);
        let shrinking = l < 0 || t < 0 || r < 0 || b < 0;
        let (stroke, tint) = if shrinking {
            (Rgba8::rgb(0xFF4500), Rgba8::argb(0x28FF_4500))
        } else {
            (Rgba8::rgb(0x00BFFF), Rgba8::argb(0x2800_BFFF))
        };
        let frame = to(state.frame);
        window.paint_quad(gpui::quad(
            frame,
            Corners::default(),
            hsla(tint),
            GEdges::all(px(1.5)),
            hsla(stroke),
            BorderStyle::Dashed,
        ));
        return;
    }
    for r in canvas_resize::subtract(state.frame, image_rect) {
        let b = to(r);
        if state.fill.a == 0 {
            window.paint_quad(fill(b, hsla(state.checker.0)));
            let cell = 15.0 * zoom;
            if cell >= 1.0 {
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                // Squares in step with the image's checkerboard.
                let origin = to_window(sharex_annotate::Point::ZERO);
                let (ox, oy) = (f32::from(b.origin.x - origin.x), f32::from(b.origin.y - origin.y));
                let (x0, y0) = ((ox / cell).floor() as i64, (oy / cell).floor() as i64);
                let (x1, y1) = (((ox + w) / cell).ceil() as i64, ((oy + h) / cell).ceil() as i64);
                for cy in y0..y1 {
                    for cx in x0..x1 {
                        if (cx + cy).rem_euclid(2) == 0 {
                            let cb = Bounds::new(point(origin.x + px(cx as f32 * cell), origin.y + px(cy as f32 * cell)), size(px(cell), px(cell))).intersect(&b);
                            window.paint_quad(fill(cb, hsla(state.checker.1)));
                        }
                    }
                }
            }
        } else {
            window.paint_quad(fill(b, hsla(state.fill)));
        }
    }
    for r in canvas_resize::subtract(image_rect, state.frame) {
        window.paint_quad(fill(to(r), hsla(Rgba8::argb(0x8C000000))));
    }
    let frame = to(state.frame);
    let halo_color = halo(state.accent);
    let outer = Bounds::new(frame.origin - point(px(1.0), px(1.0)), frame.size + size(px(2.0), px(2.0)));
    window.paint_quad(gpui::quad(outer, Corners::default(), gpui::transparent_black(), GEdges::all(px(4.0)), hsla(halo_color), BorderStyle::Solid));
    window.paint_quad(gpui::quad(frame, Corners::default(), gpui::transparent_black(), GEdges::all(px(2.0)), hsla(state.accent), BorderStyle::Solid));
    // Handles stay white unless the accent would not stand out from white.
    let handle_fill = if contrast(state.accent, Rgba8::WHITE) >= 3.0 { Rgba8::WHITE } else { halo_color };
    for e in Edges::HANDLES {
        let c = to_window(e.handle_position(state.frame));
        let b = Bounds::new(point(c.x - px(HANDLE_SIZE / 2.0), c.y - px(HANDLE_SIZE / 2.0)), size(px(HANDLE_SIZE), px(HANDLE_SIZE)));
        window.paint_quad(gpui::quad(b, Corners::all(px(2.0)), hsla(handle_fill), GEdges::all(px(2.0)), hsla(state.accent), BorderStyle::Solid));
    }
}

fn format_signed(n: i64) -> String {
    if n > 0 {
        format!("+{n}")
    } else {
        format!("{n}")
    }
}

pub(crate) fn format_quick_expand_readout(
    width: u32,
    height: u32,
    edges: Edges,
    (left, top, right, bottom): (i64, i64, i64, i64),
) -> String {
    let new_w = width as i64 + left + right;
    let new_h = height as i64 + top + bottom;
    let mut sides = Vec::new();
    if edges.left {
        sides.push(format!("left {}", format_signed(left)));
    }
    if edges.top {
        sides.push(format!("top {}", format_signed(top)));
    }
    if edges.right {
        sides.push(format!("right {}", format_signed(right)));
    }
    if edges.bottom {
        sides.push(format!("bottom {}", format_signed(bottom)));
    }
    format!("{new_w} × {new_h} px   ({})", sides.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halo_and_contrast() {
        assert_eq!(halo(Rgba8::rgb(0x0078D7)), Rgba8::BLACK);
        assert_eq!(halo(Rgba8::rgb(0x202020)), Rgba8::WHITE);
        assert!((contrast(Rgba8::BLACK, Rgba8::WHITE) - 21.0).abs() < 0.01);
    }

    #[test]
    fn quick_expand_readout_matches_traninc_format() {
        assert_eq!(
            format_quick_expand_readout(
                100,
                80,
                Edges { right: true, bottom: true, ..Edges::NONE },
                (0, 0, 20, -10),
            ),
            "120 × 70 px   (right +20, bottom -10)"
        );
        assert_eq!(
            format_quick_expand_readout(
                100,
                80,
                Edges { left: true, ..Edges::NONE },
                (0, 0, 0, 0),
            ),
            "100 × 80 px   (left 0)"
        );
    }
}
