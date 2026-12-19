//! Editing controls for the fixed-page picture board.
use super::*;
use gpui::AnyElement;
use sharex_annotate::{
    BoardGuide, BoardGuideKind, BoardGuideLabel, BoardGuides, BoardLayout, BoardPlacement,
    BoardResizeReadout, BoardResizeSnap, Kind, Rect,
};

/// Canva pink/magenta used for snap guides, guide labels, and resize readouts in TRANINC.
pub(super) const BOARD_GUIDE_COLOR: Rgba8 = Rgba8::rgb(0xD4537E);
/// Blue used for multi-selection outlines and marquee borders on a board in TRANINC.
pub(super) const BOARD_SELECTION_COLOR: Rgba8 = Rgba8::rgb(0x378ADD);
/// Blue used for board resize handles (with a white ring) in TRANINC.
pub(super) const BOARD_HANDLE_COLOR: Rgba8 = Rgba8::rgb(0x1F7AE8);

pub(crate) struct PictureCrop {
    id: uuid::Uuid,
    full: Rect,
    draft: Rect,
    source_size: (u32, u32),
    pub(super) drag: Option<(CropHandle, sharex_annotate::Point, Rect, Rect)>,
    tiles: Vec<(u32, u32, u32, u32, Arc<RenderImage>)>,
}

pub(super) fn board_label(en: &'static str) -> &'static str {
    board_label_for(en, sharex_l10n::language().starts_with("vi"))
}

fn board_label_for(en: &'static str, vi: bool) -> &'static str {
    if !vi {
        return en;
    }
    match en {
        "← Left" => "← Trái",
        "Below ↓" => "Dưới ↓",
        "Right →" => "Phải →",
        "Over" => "Đè lên giữa",
        "Fit to content" => "Vừa nội dung",
        "Crop picture" => "Cắt ảnh",
        "2 × 2 grid" => "Lưới 2×2",
        "Align tops" => "Căn trên",
        "Group" => "Nhóm",
        "Ungroup" => "Bỏ nhóm",
        "Keep tool" => "Giữ công cụ",
        "Done" => "Xong",
        "Show all" => "Hiện cả ảnh",
        "Cancel" => "Huỷ",
        "outside the page (not exported)" => "mục lòi ra ngoài trang (không xuất ra)",
        "Editable picture board" => "Bảng ảnh có thể chỉnh sửa",
        "Reset picture rotation before cropping" => "Đặt lại góc xoay trước khi cắt ảnh",
        "Left edges" => "Mép trái",
        "Right edges" => "Mép phải",
        "Centres" => "Giữa",
        "Top edges" => "Mép trên",
        "Bottom edges" => "Mép dưới",
        "Middles" => "Giữa",
        "Page" => "Trang",
        "Same height" => "Cùng chiều cao",
        "Same width" => "Cùng chiều rộng",
        _ => en,
    }
}

pub(super) fn guide_label_text(label: BoardGuideLabel) -> String {
    guide_label_text_for(label, sharex_l10n::language().starts_with("vi"))
}

fn guide_label_text_for(label: BoardGuideLabel, vi: bool) -> String {
    match label {
        BoardGuideLabel::LeftEdges => board_label_for("Left edges", vi).to_string(),
        BoardGuideLabel::RightEdges => board_label_for("Right edges", vi).to_string(),
        BoardGuideLabel::Centres => board_label_for("Centres", vi).to_string(),
        BoardGuideLabel::TopEdges => board_label_for("Top edges", vi).to_string(),
        BoardGuideLabel::BottomEdges => board_label_for("Bottom edges", vi).to_string(),
        BoardGuideLabel::Middles => board_label_for("Middles", vi).to_string(),
        BoardGuideLabel::Gap(gap) => {
            if vi {
                format!("Cách {gap} px")
            } else {
                format!("Gap {gap} px")
            }
        }
        BoardGuideLabel::Page => board_label_for("Page", vi).to_string(),
    }
}

pub(super) fn resize_readout_text(readout: BoardResizeReadout) -> String {
    resize_readout_text_for(readout, sharex_l10n::language().starts_with("vi"))
}

fn resize_readout_text_for(readout: BoardResizeReadout, vi: bool) -> String {
    match readout {
        BoardResizeReadout::Card {
            percent,
            width,
            height,
            snap,
            ..
        } => {
            let mut text = format!("{percent}% · {width} × {height}");
            match snap {
                Some(BoardResizeSnap::SameHeight) => {
                    text.push_str(" · ");
                    text.push_str(board_label_for("Same height", vi));
                }
                Some(BoardResizeSnap::SameWidth) => {
                    text.push_str(" · ");
                    text.push_str(board_label_for("Same width", vi));
                }
                Some(BoardResizeSnap::ActualSize) | None => {}
            }
            text
        }
        BoardResizeReadout::Selection { percent, .. } => format!("{percent}%"),
    }
}

/// Computes the guide line bounds and its label anchor, both in window pixels, matching TRANINC C#.
pub(super) fn guide_geometry(
    guide: &BoardGuide,
    selection: Rect,
    pl: Placement,
) -> (Bounds<Pixels>, Point<Pixels>) {
    let o = guide.other;
    match guide.kind {
        BoardGuideKind::Vertical => {
            let top = pl.to_window(sharex_annotate::Point::new(
                guide.position,
                o.top.min(selection.top),
            ));
            let bottom = pl.to_window(sharex_annotate::Point::new(
                guide.position,
                o.bottom.max(selection.bottom),
            ));
            let y0 = top.y - px(12.);
            let y1 = bottom.y + px(12.);
            (
                Bounds::new(point(top.x, y0), size(px(1.), (y1 - y0).max(px(1.)))),
                point(top.x + px(4.), y0 - px(20.)),
            )
        }
        BoardGuideKind::Horizontal => {
            let left = pl.to_window(sharex_annotate::Point::new(
                o.left.min(selection.left),
                guide.position,
            ));
            let right = pl.to_window(sharex_annotate::Point::new(
                o.right.max(selection.right),
                guide.position,
            ));
            let x0 = left.x - px(12.);
            let x1 = right.x + px(12.);
            (
                Bounds::new(point(x0, left.y), size((x1 - x0).max(px(1.)), px(1.))),
                point(x1 + px(4.), left.y - px(9.)),
            )
        }
        BoardGuideKind::GapHorizontal => {
            let overlap_top = o.top.max(selection.top);
            let overlap_bottom = o.bottom.min(selection.bottom);
            let y = if overlap_top < overlap_bottom {
                (overlap_top + overlap_bottom) / 2.
            } else {
                (o.center().y + selection.center().y) / 2.
            };
            let from = pl.to_window(sharex_annotate::Point::new(guide.from, y));
            let to = pl.to_window(sharex_annotate::Point::new(guide.to, y));
            (
                Bounds::new(from, size((to.x - from.x).max(px(1.)), px(2.))),
                point(from.x, from.y - px(22.)),
            )
        }
        BoardGuideKind::GapVertical => {
            let overlap_left = o.left.max(selection.left);
            let overlap_right = o.right.min(selection.right);
            let x = if overlap_left < overlap_right {
                (overlap_left + overlap_right) / 2.
            } else {
                (o.center().x + selection.center().x) / 2.
            };
            let from = pl.to_window(sharex_annotate::Point::new(x, guide.from));
            let to = pl.to_window(sharex_annotate::Point::new(x, guide.to));
            (
                Bounds::new(from, size(px(2.), (to.y - from.y).max(px(1.)))),
                point(from.x + px(6.), from.y),
            )
        }
    }
}

pub(super) fn paint_board_guides(guides: &BoardGuides, pl: Placement, window: &mut Window) {
    let Some(selection) = guides.selection else {
        return;
    };
    if guides.guides.is_empty() {
        return;
    }
    window.with_content_mask(Some(gpui::ContentMask { bounds: pl.host }), |w| {
        let color = hsla(BOARD_GUIDE_COLOR);
        for guide in &guides.guides {
            let (bounds, _) = guide_geometry(guide, selection, pl);
            w.paint_quad(fill(bounds, color));
        }
    });
}

fn board_pill(text: String) -> gpui::Div {
    div()
        .bg(hsla(BOARD_GUIDE_COLOR))
        .rounded(px(3.))
        .px(px(5.))
        .py(px(1.))
        .text_size(px(11.))
        .line_height(px(15.))
        .text_color(hsla(Rgba8::WHITE))
        .whitespace_nowrap()
        .child(text)
}

fn board_button(label: &'static str, p: &sharex_theme::Palette) -> gpui::Stateful<gpui::Div> {
    let hover = hsla(p.control_background_hover);
    div()
        .id(label)
        .py(px(7.))
        .px(px(10.))
        .rounded(px(4.))
        .bg(hsla(p.control_background))
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hover))
        .child(board_label(label))
}

#[derive(Clone)]
pub(super) struct PictureCropPaint {
    pub full: Rect,
    pub draft: Rect,
    pub source_size: (u32, u32),
    pub tiles: Vec<(u32, u32, u32, u32, Arc<RenderImage>)>,
}

impl PictureCropPaint {
    pub fn paint(&self, pl: Placement, window: &mut Window) {
        let origin = pl.to_window(sharex_annotate::Point::new(self.full.left, self.full.top));
        let sx = self.full.width() * pl.zoom / self.source_size.0 as f32;
        let sy = self.full.height() * pl.zoom / self.source_size.1 as f32;
        for (x, y, width, height, image) in &self.tiles {
            let bounds = Bounds::new(
                point(origin.x + px(*x as f32 * sx), origin.y + px(*y as f32 * sy)),
                size(px(*width as f32 * sx), px(*height as f32 * sy)),
            );
            let _ =
                window.paint_image(pl.host, bounds, Corners::default(), image.clone(), 0, false);
        }
        let full_tl = pl.to_window(self.full.top_left());
        let full_br = pl.to_window(self.full.bottom_right());
        let draft_tl = pl.to_window(self.draft.top_left());
        let draft_br = pl.to_window(self.draft.bottom_right());
        let fl = f32::from(full_tl.x);
        let ft = f32::from(full_tl.y);
        let fr = f32::from(full_br.x);
        let fb = f32::from(full_br.y);
        let dl = f32::from(draft_tl.x);
        let dt = f32::from(draft_tl.y);
        let dr = f32::from(draft_br.x);
        let db = f32::from(draft_br.y);
        let dw = (dr - dl).max(1.);
        let dh = (db - dt).max(1.);

        // Canva-style darkened cut-away area around the crop frame (alpha 150).
        let shade = hsla(Rgba8::argb(0x9600_0000));
        for (x0, y0, x1, y1) in [
            (fl, ft, fr, dt),
            (fl, db, fr, fb),
            (fl, dt, dl, db),
            (dr, dt, fr, db),
        ] {
            if x1 > x0 && y1 > y0 {
                window.paint_quad(fill(
                    Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0))),
                    shade,
                ));
            }
        }

        // Rule-of-thirds lines (alpha 90 white).
        let thirds = hsla(Rgba8::argb(0x5AFF_FFFF));
        for i in 1..=2 {
            let fx = dl + dw * i as f32 / 3.;
            let fy = dt + dh * i as f32 / 3.;
            window.paint_quad(fill(
                Bounds::new(point(px(fx), px(dt)), size(px(1.), px(dh))),
                thirds,
            ));
            window.paint_quad(fill(
                Bounds::new(point(px(dl), px(fy)), size(px(dw), px(1.))),
                thirds,
            ));
        }

        // Subtle dark outer hairline + crisp white frame.
        let outline = hsla(Rgba8::argb(0x6E00_0000));
        let white = hsla(Rgba8::WHITE);
        window.paint_quad(gpui::quad(
            Bounds::new(
                point(px(dl - 1.), px(dt - 1.)),
                size(px(dw + 2.), px(dh + 2.)),
            ),
            Corners::default(),
            gpui::transparent_black(),
            Edges::all(px(1.)),
            outline,
            BorderStyle::Solid,
        ));
        window.paint_quad(gpui::quad(
            Bounds::new(point(px(dl), px(dt)), size(px(dw), px(dh))),
            Corners::default(),
            gpui::transparent_black(),
            Edges::all(px(1.)),
            white,
            BorderStyle::Solid,
        ));

        // White L corners with dark outline.
        let arm = 20.0_f32.min(dw / 2.).min(dh / 2.).max(4.);
        for (cx, cy, sx, sy) in [
            (dl, dt, 1.0_f32, 1.0_f32),
            (dr, dt, -1.0_f32, 1.0_f32),
            (dr, db, -1.0_f32, -1.0_f32),
            (dl, db, 1.0_f32, -1.0_f32),
        ] {
            for (thickness, color) in [(6.5_f32, outline), (4.5_f32, white)] {
                let half = thickness / 2.;
                let hx0 = if sx > 0. { cx - half } else { cx - arm };
                let hx1 = if sx > 0. { cx + arm } else { cx + half };
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(hx0), px(cy - half)),
                        size(px((hx1 - hx0).max(thickness)), px(thickness)),
                    ),
                    color,
                ));
                let vy0 = if sy > 0. { cy - half } else { cy - arm };
                let vy1 = if sy > 0. { cy + arm } else { cy + half };
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(cx - half), px(vy0)),
                        size(px(thickness), px((vy1 - vy0).max(thickness))),
                    ),
                    color,
                ));
            }
        }

        // Short white edge bars with dark outline.
        let bar_long = 24.0_f32;
        let bar_short = 5.0_f32;
        let radius = Corners::all(px(bar_short / 2.));
        for (cx, cy, horizontal) in [
            ((dl + dr) / 2., dt, true),
            ((dl + dr) / 2., db, true),
            (dl, (dt + db) / 2., false),
            (dr, (dt + db) / 2., false),
        ] {
            let (bw, bh) = if horizontal {
                (bar_long.min(dw), bar_short)
            } else {
                (bar_short, bar_long.min(dh))
            };
            window.paint_quad(gpui::quad(
                Bounds::new(point(px(cx - bw / 2.), px(cy - bh / 2.)), size(px(bw), px(bh))),
                radius,
                white,
                Edges::all(px(1.)),
                outline,
                BorderStyle::Solid,
            ));
        }
    }
}

impl EditorView {
    pub(super) fn refresh_board_ghost(&mut self, pl: Placement, scale: f32) {
        self.stale
            .extend(self.board_ghost.take().map(|(image, _)| image));
        let document = &self.editor.document;
        if document.board.is_none() || self.picture_crop.is_some() {
            return;
        }
        let page = document.image_rect();
        let cards: Vec<_> = self
            .editor
            .board_selected_ids()
            .iter()
            .filter_map(|&id| document.find(id))
            .filter(|a| a.is_board_card())
            .filter(|a| {
                let r = a.rect();
                [
                    r.top_left(),
                    r.bottom_right(),
                    sharex_annotate::Point::new(r.left, r.bottom),
                    sharex_annotate::Point::new(r.right, r.top),
                ]
                .iter()
                .any(|p| !page.contains(p.rotate_around(r.center(), a.rotation)))
            })
            .collect();
        let view = View {
            transform: tiny_skia::Transform::from_row(
                pl.zoom * scale,
                0.,
                0.,
                pl.zoom * scale,
                f32::from(pl.origin.x) * scale,
                f32::from(pl.origin.y) * scale,
            ),
            scale: pl.zoom * scale,
        };
        let Some([l, t, r, b]) = annotation_canvas::layer_device_area(&self.editor, &cards, view)
        else {
            return;
        };
        let l = l.max((f32::from(pl.host.origin.x) * scale).floor());
        let t = t.max((f32::from(pl.host.origin.y) * scale).floor());
        let r = r.min((f32::from(pl.host.origin.x + pl.host.size.width) * scale).ceil());
        let b = b.min((f32::from(pl.host.origin.y + pl.host.size.height) * scale).ceil());
        if r <= l || b <= t {
            return;
        }
        let Some(mut pixmap) = tiny_skia::Pixmap::new((r - l) as u32, (b - t) as u32) else {
            return;
        };
        let view = View {
            transform: view.transform.post_translate(-l, -t),
            ..view
        };
        self.renderer
            .draw(&mut pixmap, document, cards, view, &|a| {
                self.editor.step_radius(a)
            });
        let (x, y, s) = (view.transform.tx, view.transform.ty, view.scale);
        if let Some(visible) = tiny_skia::Rect::from_xywh(x, y, page.width() * s, page.height() * s)
        {
            let clear = tiny_skia::Paint {
                blend_mode: tiny_skia::BlendMode::Clear,
                anti_alias: false,
                ..Default::default()
            };
            pixmap.fill_rect(visible, &clear, tiny_skia::Transform::identity(), None);
        }
        for byte in pixmap.data_mut() {
            *byte = ((u16::from(*byte) * 45 + 50) / 100) as u8;
        }
        if let Some(rect) = surface::content_rect(&pixmap) {
            let bounds = Bounds::new(
                point(
                    px((l + rect.x as f32) / scale),
                    px((t + rect.y as f32) / scale),
                ),
                size(
                    px(rect.width as f32 / scale),
                    px(rect.height as f32 / scale),
                ),
            );
            self.board_ghost = Some((surface::pixmap_region_image(&pixmap, rect), bounds));
        }
    }

    pub(crate) fn board_operation_source(&mut self) -> Arc<image::RgbaImage> {
        self.renderer
            .board_bitmap(&self.editor.document)
            .map(Arc::new)
            .unwrap_or_else(|| self.editor.document.image.clone())
    }

    pub(crate) fn bake_board(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(bitmap) = self.renderer.board_bitmap(&self.editor.document) {
            let changes = self
                .editor
                .apply_image_operation(bitmap, sharex_annotate::ImageTransform::None);
            self.board_chip = None;
            self.apply(changes, w, cx);
        }
    }

    pub(super) fn confirm_page_crop(&mut self) -> Changes {
        let board = self.renderer.board_bitmap(&self.editor.document);
        self.editor.confirm_crop_from(board.as_ref())
    }

    pub(super) fn board_gap(&self) -> f32 {
        self.editor
            .options
            .other
            .get("CanvasExpandGap")
            .and_then(|v| v.as_u64())
            .unwrap_or(20)
            .min(1000) as f32
    }

    pub(super) fn paste_into_board(&self) -> bool {
        self.tabbed
            && self
                .editor
                .options
                .other
                .get("PasteIntoBoard")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
    }

    pub(super) fn insert_board_image(
        &mut self,
        image: image::RgbaImage,
        path: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_text(w, cx);
        let changes = self.editor.insert_board_picture(
            image,
            path,
            self.editor.options.canvas_fill_color,
            self.board_gap(),
        );
        if !changes.any() {
            self.notify(None, crate::tabs::trx("Canvas is too large"), cx);
            return;
        }
        self.board_chip = self
            .editor
            .selected()
            .map(|a| (a.id, BoardPlacement::Right));
        self.apply(changes, w, cx);
        // Only shrink the view when necessary to reveal the full new page.
        if self.fitting_zoom(w, 1.) < self.zoom {
            self.zoom_to_fit(w, cx);
        }
        self.notify(
            Some(sharex_icons::image_editor::IMAGE),
            tr(s::MainViewModel_ImageInserted),
            cx,
        );
    }

    pub(super) fn board_finish_tool(&mut self) {
        if self.editor.document.board.is_some()
            && !self
                .editor
                .options
                .other
                .get("KeepToolAfterDrawing")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            && !matches!(
                self.editor.tool,
                EditorTool::Freehand | EditorTool::Step | EditorTool::Select
            )
        {
            self.editor.set_tool(EditorTool::Select);
        }
    }

    pub(super) fn begin_picture_crop(
        &mut self,
        id: uuid::Uuid,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.editor.board_selected_ids().len() > 1 {
            self.editor.select(Some(id));
        }
        if self.editor.document.board.is_none() {
            return false;
        }
        let Some(a) = self.editor.document.find(id).filter(|a| a.is_board_card()) else {
            return false;
        };
        let Kind::Image { image, .. } = &a.kind else {
            return false;
        };
        if a.rotation != 0. {
            self.notify(
                None,
                board_label("Reset picture rotation before cropping"),
                cx,
            );
            return true;
        }
        let [x, y, sw, sh] = a.picture_source().unwrap();
        let draft = a.rect();
        let sx = draft.width() / sw as f32;
        let sy = draft.height() / sh as f32;
        if sx <= 0. || sy <= 0. {
            return true;
        }
        let (iw, ih) = (image.width(), image.height());
        let full = Rect::from_xywh(
            draft.left - x as f32 * sx,
            draft.top - y as f32 * sy,
            iw as f32 * sx,
            ih as f32 * sy,
        );
        let tiles = surface::tiles(&image.0)
            .into_iter()
            .map(|t| (t.x, t.y, t.width, t.height, t.image))
            .collect();
        self.cancel_picture_crop(w);
        self.editor.select(Some(id));
        self.board_chip = None;
        self.picture_crop = Some(PictureCrop {
            id,
            full,
            draft,
            source_size: (iw, ih),
            drag: None,
            tiles,
        });
        self.layer_dirty = true;
        w.focus(&self.focus, cx);
        cx.notify();
        true
    }

    pub(super) fn cancel_picture_crop(&mut self, w: &mut Window) {
        if let Some(crop) = self.picture_crop.take() {
            surface::drop_images(w, crop.tiles.into_iter().map(|(_, _, _, _, image)| image));
            self.layer_dirty = true;
        }
    }

    fn apply_picture_crop(&mut self, show_all: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(crop) = &self.picture_crop else {
            return;
        };
        let (iw, ih) = crop.source_size;
        let (sx, sy) = (
            iw as f32 / crop.full.width(),
            ih as f32 / crop.full.height(),
        );
        let rect = if show_all { crop.full } else { crop.draft };
        let x = ((rect.left - crop.full.left) * sx)
            .round()
            .clamp(0., (iw - 1) as f32) as u32;
        let y = ((rect.top - crop.full.top) * sy)
            .round()
            .clamp(0., (ih - 1) as f32) as u32;
        let right = ((rect.right - crop.full.left) * sx)
            .round()
            .clamp((x + 1) as f32, iw as f32) as u32;
        let bottom = ((rect.bottom - crop.full.top) * sy)
            .round()
            .clamp((y + 1) as f32, ih as f32) as u32;
        let snapped = Rect::from_xywh(
            crop.full.left + x as f32 / sx,
            crop.full.top + y as f32 / sy,
            (right - x) as f32 / sx,
            (bottom - y) as f32 / sy,
        );
        let id = crop.id;
        self.cancel_picture_crop(w);
        let changes = self.editor.crop_board_picture_in_rect(
            id,
            (!show_all).then_some([x, y, right - x, bottom - y]),
            Some(snapped),
        );
        self.renderer.retain(&self.editor.document);
        self.apply(changes, w, cx);
        cx.notify();
    }

    pub(super) fn picture_crop_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.picture_crop.is_none() {
            return false;
        }
        if key == "enter" {
            self.apply_picture_crop(false, w, cx);
        }
        if key == "escape" {
            self.cancel_picture_crop(w);
            cx.notify();
        }
        true
    }

    pub(super) fn picture_crop_press(
        &mut self,
        position: Point<Pixels>,
        click_count: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(crop) = &self.picture_crop else {
            return false;
        };
        let p = self.placement.to_image(position);
        let handles = CropHandle::RESIZE.map(|h| (h, h.position(crop.draft)));
        let h = crop_handle_at(&handles, position, self.placement).or_else(|| {
            if crop.draft.contains(p) {
                Some(CropHandle::Move)
            } else {
                None
            }
        });
        match h {
            Some(CropHandle::Move) if click_count == 2 => {
                self.apply_picture_crop(false, w, cx);
                true
            }
            Some(handle) => {
                if let Some(crop) = &mut self.picture_crop {
                    crop.drag = Some((handle, p, crop.draft, crop.full));
                }
                cx.notify();
                true
            }
            None => {
                // Clicking outside the crop frame finishes the crop and lets the click act normally.
                self.apply_picture_crop(false, w, cx);
                false
            }
        }
    }

    pub(super) fn picture_crop_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(crop) = &mut self.picture_crop else {
            return false;
        };
        let Some((handle, start, rect, start_full)) = crop.drag else {
            return false;
        };
        let p = self.placement.to_image(position);
        let dx = p.x - start.x;
        let dy = p.y - start.y;
        if handle == CropHandle::Move {
            // Slide the picture under the fixed crop frame, keeping the frame covered.
            let cdx = dx.clamp(rect.right - start_full.right, rect.left - start_full.left);
            let cdy = dy.clamp(rect.bottom - start_full.bottom, rect.top - start_full.top);
            crop.full = start_full.offset(cdx, cdy);
        } else {
            let scale_x = crop.full.width() / crop.source_size.0.max(1) as f32;
            let scale_y = crop.full.height() / crop.source_size.1.max(1) as f32;
            let min_w = (8.0 * scale_x).min(crop.full.width());
            let min_h = (8.0 * scale_y).min(crop.full.height());
            let mut left = rect.left;
            let mut top = rect.top;
            let mut right = rect.right;
            let mut bottom = rect.bottom;
            if matches!(
                handle,
                CropHandle::TopLeft | CropHandle::Left | CropHandle::BottomLeft
            ) {
                left = (rect.left + dx).clamp(crop.full.left, right - min_w);
            }
            if matches!(
                handle,
                CropHandle::TopRight | CropHandle::Right | CropHandle::BottomRight
            ) {
                right = (rect.right + dx).clamp(left + min_w, crop.full.right);
            }
            if matches!(
                handle,
                CropHandle::TopLeft | CropHandle::Top | CropHandle::TopRight
            ) {
                top = (rect.top + dy).clamp(crop.full.top, bottom - min_h);
            }
            if matches!(
                handle,
                CropHandle::BottomLeft | CropHandle::Bottom | CropHandle::BottomRight
            ) {
                bottom = (rect.bottom + dy).clamp(top + min_h, crop.full.bottom);
            }
            crop.draft = Rect::new(left, top, right, bottom);
        }
        cx.notify();
        true
    }

    pub(super) fn picture_crop_cursor(&self) -> Option<CursorStyle> {
        let crop = self.picture_crop.as_ref()?;
        if let Some((handle, ..)) = crop.drag {
            return Some(if handle == CropHandle::Move {
                CursorStyle::ClosedHand
            } else {
                crop_cursor(handle)
            });
        }
        let ip = self.hover_point?;
        let wp = self.placement.to_window(ip);
        let handles = CropHandle::RESIZE.map(|h| (h, h.position(crop.draft)));
        if let Some(h) = crop_handle_at(&handles, wp, self.placement) {
            Some(crop_cursor(h))
        } else if crop.draft.contains(ip) {
            Some(CursorStyle::OpenHand)
        } else {
            Some(CursorStyle::Arrow)
        }
    }

    pub(super) fn picture_crop_paint(&self) -> Option<PictureCropPaint> {
        let crop = self.picture_crop.as_ref()?;
        Some(PictureCropPaint {
            full: crop.full,
            draft: crop.draft,
            source_size: crop.source_size,
            tiles: crop.tiles.clone(),
        })
    }

    pub(super) fn board_chrome(
        &self,
        p: &sharex_theme::Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.editor.document.board.is_none() || self.modal.is_some() {
            return Vec::new();
        }
        let mut elements = Vec::new();
        let panel = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .p(px(4.))
                .rounded(px(7.))
                .bg(hsla(p.background_toolbar))
                .border_1()
                .border_color(hsla(p.border))
        };
        if let Some(crop) = &self.picture_crop {
            let host = self.placement.host;
            let full_tl = self.placement.to_window(crop.full.top_left());
            let full_br = self.placement.to_window(crop.full.bottom_right());
            let draft_tl = self.placement.to_window(crop.draft.top_left());
            let (hx, hy) = (f32::from(host.origin.x), f32::from(host.origin.y));
            let (hw, hh) = (f32::from(host.size.width), f32::from(host.size.height));
            let bar_w = 340.0_f32;
            let bar_h = 44.0_f32;
            let gap = 10.0_f32;
            let x = f32::from(draft_tl.x).clamp(hx + gap, (hx + hw - bar_w - gap).max(hx + gap));
            let mut y = f32::from(full_br.y) + gap;
            if y + bar_h > hy + hh - gap {
                y = f32::from(full_tl.y) - gap - bar_h;
                if y < hy + gap {
                    y = (hy + hh - gap - bar_h).max(hy + gap);
                }
            }
            let keycap = |key: &'static str, accent: bool| {
                let border = if accent {
                    hsla(Rgba8::argb(0x8CFF_FFFF))
                } else {
                    hsla(p.border)
                };
                let bg = if accent {
                    hsla(Rgba8::argb(0x28FF_FFFF))
                } else {
                    hsla(p.background_main)
                };
                div()
                    .px(px(5.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(border)
                    .bg(bg)
                    .text_size(px(11.))
                    .child(key)
            };
            let crop_btn = |label: &'static str, key: Option<&'static str>, accent: bool| {
                let hover = if accent {
                    hsla(p.accent_start)
                } else {
                    hsla(p.control_background_hover)
                };
                div()
                    .id(label)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(7.))
                    .px(px(14.))
                    .rounded(px(4.))
                    .bg(hsla(if accent { p.accent } else { p.control_background }))
                    .when(accent, |d| d.text_color(hsla(p.accent_foreground)))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(hover))
                    .child(board_label(label))
                    .when_some(key, |d, k| d.child(keycap(k, accent)))
            };
            elements.push(
                panel()
                    .id("picture-crop-bar")
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        crop_btn("Done", Some("Enter"), true).on_click(
                            cx.listener(|v, _, w, cx| v.apply_picture_crop(false, w, cx)),
                        ),
                    )
                    .child(crop_btn("Show all", None, false).on_click(cx.listener(
                        |v, _, _, cx| {
                            if let Some(crop) = &mut v.picture_crop {
                                crop.draft = crop.full;
                                cx.notify();
                            }
                        },
                    )))
                    .child(
                        crop_btn("Cancel", Some("Esc"), false).on_click(cx.listener(|v, _, w, cx| {
                            v.cancel_picture_crop(w);
                            cx.notify()
                        })),
                    )
                    .into_any_element(),
            );
            return elements;
        }
        let multi = self.editor.board_selected_ids().len() > 1;
        let group = if self.editor.board_selection_is_grouped() {
            "Ungroup"
        } else {
            "Group"
        };
        let selected = self
            .editor
            .selected()
            .filter(|a| !multi && a.is_board_card())
            .map(|a| a.id);
        let cards = self
            .editor
            .document
            .annotations
            .iter()
            .filter(|a| a.is_board_card())
            .count();
        let spill = self.editor.board_spill();
        let keep = self
            .editor
            .options
            .other
            .get("KeepToolAfterDrawing")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let bar = panel()
            .id("board-bar")
            .absolute()
            .left(px(12.))
            .bottom(px(64.))
            .max_w(px((f32::from(w.viewport_size().width) - 24.).max(100.)))
            .occlude()
            .child(
                board_button("Fit to content", p).on_click(cx.listener(|v, _, w, cx| {
                    v.board_chip = None;
                    let (changes, left, top) = v.editor.fit_board_shifted();
                    if changes.image && (left != 0 || top != 0) {
                        let z = v.effective_zoom();
                        v.scroll.x = (v.scroll.x - left as f32 * z).max(0.);
                        v.scroll.y = (v.scroll.y - top as f32 * z).max(0.);
                    }
                    v.apply(changes, w, cx);
                    if changes.any() && v.fitting_zoom(w, 1.) < v.zoom {
                        v.zoom_to_fit(w, cx);
                    }
                })),
            )
            .when_some(selected, |bar, id| {
                bar.child(board_button("Crop picture", p).on_click(cx.listener(
                    move |v, _, w, cx| {
                        v.begin_picture_crop(id, w, cx);
                    },
                )))
            })
            .children(
                [
                    ("2 × 2 grid", BoardLayout::Grid, cards > 1),
                    ("Align tops", BoardLayout::AlignTops, multi),
                ]
                .into_iter()
                .map(|(label, layout, enabled)| {
                    board_button(label, p)
                        .when(!enabled, |b| b.opacity(0.45))
                        .when(enabled, |b| {
                            b.on_click(cx.listener(move |v, _, w, cx| {
                                v.board_chip = None;
                                let changes = v.editor.layout_board(layout, v.board_gap());
                                v.apply(changes, w, cx);
                                if changes.any() && v.fitting_zoom(w, 1.) < v.zoom {
                                    v.zoom_to_fit(w, cx);
                                }
                            }))
                        })
                }),
            )
            .child(
                board_button(group, p)
                    .when(!multi, |b| b.opacity(0.45))
                    .when(multi, |b| {
                        b.on_click(cx.listener(|v, _, w, cx| {
                            v.board_chip = None;
                            let changes = v.editor.toggle_board_group();
                            v.apply(changes, w, cx);
                        }))
                    }),
            )
            .child(
                board_button("Keep tool", p)
                    .when(keep, |b| {
                        b.bg(hsla(p.accent)).text_color(hsla(p.accent_foreground))
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.editor
                            .options
                            .other
                            .insert("KeepToolAfterDrawing".into(), (!keep).into());
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .px(px(6.))
                    .text_size(px(12.))
                    .text_color(hsla(p.text_secondary))
                    .when(spill > 0, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                    .child(if spill > 0 {
                        format!("{spill} {}", board_label("outside the page (not exported)"))
                    } else {
                        format!(
                            "{} × {}",
                            self.editor.document.width(),
                            self.editor.document.height()
                        )
                    }),
            );
        elements.push(bar.into_any_element());
        let guides = self.editor.board_guides();
        let readout = self.editor.board_resize_readout();
        if (!guides.guides.is_empty() && guides.selection.is_some()) || readout.is_some() {
            let host = self.placement.host;
            let mut overlay = div()
                .absolute()
                .left(host.origin.x)
                .top(host.origin.y)
                .w(host.size.width)
                .h(host.size.height)
                .overflow_hidden();
            if let Some(selection) = guides.selection {
                for guide in &guides.guides {
                    let (_, at) = guide_geometry(guide, selection, self.placement);
                    overlay = overlay.child(
                        div()
                            .absolute()
                            .left(at.x - host.origin.x)
                            .top(at.y - host.origin.y)
                            .child(board_pill(guide_label_text(guide.label))),
                    );
                }
            }
            if let Some(readout) = readout {
                let bounds = match readout {
                    BoardResizeReadout::Card { bounds, .. }
                    | BoardResizeReadout::Selection { bounds, .. } => bounds,
                };
                let anchor = self.placement.to_window(sharex_annotate::Point::new(
                    bounds.center().x,
                    bounds.bottom,
                ));
                let cx = anchor.x - host.origin.x;
                let top = anchor.y - host.origin.y + px(12.);
                overlay = overlay.child(
                    div()
                        .absolute()
                        .left(cx - px(240.))
                        .top(top)
                        .w(px(480.))
                        .flex()
                        .justify_center()
                        .child(board_pill(resize_readout_text(readout))),
                );
            }
            elements.push(overlay.into_any_element());
        }
        if let Some((id, current)) = self.board_chip
            && Some(id) == selected
            && let Some(card) = self.editor.document.find(id)
        {
            let r = card.rect();
            let edge = self.placement.to_window(r.top_left());
            let bottom = self.placement.to_window(r.bottom_right()).y;
            let x =
                f32::from(edge.x).clamp(8., (f32::from(w.viewport_size().width) - 290.).max(8.));
            let above = edge.y - px(48.);
            let top = if r.top * self.placement.zoom < 48. {
                bottom + px(8.)
            } else {
                above
            };
            let y = f32::from(top).clamp(
                self.header_height() + 102.,
                (f32::from(w.viewport_size().height) - 142.).max(self.header_height() + 102.),
            );
            let mut chip = div()
                .flex()
                .items_center()
                .gap(px(4.))
                .id("board-placement")
                .absolute()
                .left(px(x))
                .top(px(y))
                .occlude();
            for (label, placement) in [
                ("← Left", BoardPlacement::Left),
                ("Below ↓", BoardPlacement::Below),
                ("Right →", BoardPlacement::Right),
                ("Over", BoardPlacement::Over),
            ] {
                chip = chip.child(
                    board_button(label, p)
                        .when(placement == current, |b| {
                            b.bg(hsla(p.accent)).text_color(hsla(p.accent_foreground))
                        })
                        .on_click(cx.listener(move |v, _, w, cx| {
                            let changes =
                                v.editor.place_board_picture(id, placement, v.board_gap());
                            v.board_chip = Some((id, placement));
                            v.apply(changes, w, cx);
                            if changes.any() && v.fitting_zoom(w, 1.) < v.zoom {
                                v.zoom_to_fit(w, cx);
                            }
                        })),
                );
            }
            elements.push(chip.into_any_element());
        }
        elements
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_guide_labels_and_resize_readouts_match_traninc_in_en_and_vi() {
        for (label, en, vi) in [
            (BoardGuideLabel::LeftEdges, "Left edges", "Mép trái"),
            (BoardGuideLabel::RightEdges, "Right edges", "Mép phải"),
            (BoardGuideLabel::Centres, "Centres", "Giữa"),
            (BoardGuideLabel::TopEdges, "Top edges", "Mép trên"),
            (BoardGuideLabel::BottomEdges, "Bottom edges", "Mép dưới"),
            (BoardGuideLabel::Middles, "Middles", "Giữa"),
            (BoardGuideLabel::Gap(20), "Gap 20 px", "Cách 20 px"),
            (BoardGuideLabel::Page, "Page", "Trang"),
        ] {
            assert_eq!(guide_label_text_for(label, false), en);
            assert_eq!(guide_label_text_for(label, true), vi);
        }

        let bounds = Rect::from_xywh(10., 20., 60., 60.);
        assert_eq!(
            resize_readout_text_for(
                BoardResizeReadout::Card {
                    bounds,
                    percent: 100,
                    width: 40,
                    height: 40,
                    snap: Some(BoardResizeSnap::ActualSize),
                },
                false,
            ),
            "100% · 40 × 40"
        );
        assert_eq!(
            resize_readout_text_for(
                BoardResizeReadout::Card {
                    bounds,
                    percent: 150,
                    width: 60,
                    height: 60,
                    snap: Some(BoardResizeSnap::SameHeight),
                },
                false,
            ),
            "150% · 60 × 60 · Same height"
        );
        assert_eq!(
            resize_readout_text_for(
                BoardResizeReadout::Card {
                    bounds,
                    percent: 150,
                    width: 60,
                    height: 60,
                    snap: Some(BoardResizeSnap::SameHeight),
                },
                true,
            ),
            "150% · 60 × 60 · Cùng chiều cao"
        );
        assert_eq!(
            resize_readout_text_for(
                BoardResizeReadout::Card {
                    bounds,
                    percent: 200,
                    width: 80,
                    height: 80,
                    snap: Some(BoardResizeSnap::SameWidth),
                },
                true,
            ),
            "200% · 80 × 80 · Cùng chiều rộng"
        );
        assert_eq!(
            resize_readout_text_for(
                BoardResizeReadout::Selection {
                    bounds,
                    percent: 125,
                },
                false,
            ),
            "125%"
        );
    }

    #[test]
    fn snap_guide_geometry_uses_screen_pixel_overhangs_and_label_offsets() {
        let pl = Placement {
            origin: point(px(100.), px(50.)),
            zoom: 2.0,
            scale: 1.0,
            host: Bounds::new(point(px(0.), px(0.)), size(px(800.), px(600.))),
        };
        let other = Rect::from_xywh(0., 0., 80., 60.);
        let sel = Rect::from_xywh(100., 10., 40., 40.);

        // Vertical guide: 1px wide, 12px overhang top & bottom, label at (+4, top - 20).
        let vg = BoardGuide {
            kind: BoardGuideKind::Vertical,
            position: 0.,
            from: 0.,
            to: 0.,
            other,
            label: BoardGuideLabel::LeftEdges,
        };
        let (vb, vl) = guide_geometry(&vg, Rect::from_xywh(0., 80., 40., 40.), pl);
        assert_eq!(vb.origin, point(px(100.), px(50. - 12.)));
        assert_eq!(vb.size, size(px(1.), px(120. * 2. + 24.)));
        assert_eq!(vl, point(px(104.), px(50. - 12. - 20.)));

        // GapHorizontal: 2px tall bar at vertical overlap midpoint y = (10 + 50)/2 = 30 -> win y = 110.
        let hg = BoardGuide {
            kind: BoardGuideKind::GapHorizontal,
            position: 0.,
            from: 80.,
            to: 100.,
            other,
            label: BoardGuideLabel::Gap(20),
        };
        let (gb, gl) = guide_geometry(&hg, sel, pl);
        assert_eq!(gb.origin, point(px(260.), px(110.)));
        assert_eq!(gb.size, size(px(40.), px(2.)));
        assert_eq!(gl, point(px(260.), px(88.)));
    }
}
