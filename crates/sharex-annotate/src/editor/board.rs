//! Picture boards have a fixed page and keep the input bitmaps in editable cards.
use super::{
    Annotation, Changes, Editor, EditorTool, Handle, Interaction, Kind, Modifiers, Point, Rect,
    RgbaImage, SharedImage, Snapshot,
};
use crate::Rgba8;
use image::Rgba;
use std::sync::Arc;
use uuid::Uuid;

const MAX_BOARD_PIXELS: u64 = 100_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardPlacement {
    Left,
    Below,
    Right,
    Over,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EditorOptions;

    fn board() -> Editor {
        let mut editor = Editor::new(RgbaImage::new(80, 60), EditorOptions::default());
        editor.insert_board_picture(RgbaImage::new(40, 40), None, Rgba8::WHITE, 20.);
        editor
    }

    #[test]
    fn page_stays_fixed_on_move_and_fits_with_one_undo() {
        let mut editor = board();
        let card = editor.selected_id().unwrap();
        let from = Point::new(120., 20.);
        let fast = Modifiers {
            alt: true,
            ..Default::default()
        };
        let to = Point::new(155., 52.);
        editor.press(from, fast);
        editor.drag(to, fast);
        editor.release(to, fast);
        assert_eq!(editor.document.image.dimensions(), (140, 60));
        assert_eq!(editor.board_spill(), 1);
        editor.fit_board();
        assert_eq!(editor.document.image.dimensions(), (175, 72));
        assert_eq!(editor.board_spill(), 0);
        editor.undo();
        assert_eq!(editor.document.image.dimensions(), (140, 60));
        assert_eq!(
            editor.document.find(card).unwrap().start,
            Point::new(135., 32.)
        );
    }

    #[test]
    fn cropped_cards_keep_the_source_and_snap_at_their_shown_size() {
        let mut editor = board();
        let card = editor.selected_id().unwrap();
        editor.crop_board_picture(card, Some([5, 10, 24, 18]));
        assert_eq!(
            editor.selected().unwrap().picture_source(),
            Some([5, 10, 24, 18])
        );
        assert_eq!(editor.selected().unwrap().rect().width(), 24.);
        let from = editor.selected().unwrap().rect().bottom_right();
        editor.press_handle(Handle::BottomRight, from);
        let to = from + Point::new(3., 1.);
        editor.drag(to, Modifiers::default());
        editor.release(to, Modifiers::default());
        assert_eq!(editor.selected().unwrap().rect().width(), 24.);
        editor.crop_board_picture(card, None);
        assert_eq!(
            editor.selected().unwrap().picture_source(),
            Some([0, 0, 40, 40])
        );
        editor.undo();
        assert_eq!(
            editor.selected().unwrap().picture_source(),
            Some([5, 10, 24, 18])
        );
    }

    #[test]
    fn group_move_scale_delete_and_undo_keep_the_cards_together() {
        let mut editor = board();
        let from = Point::new(40., 40.);
        editor.press(
            from,
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        editor.release(from, Modifiers::default());
        assert_eq!(editor.board_selected_ids().len(), 2);
        editor.toggle_board_group();
        editor.select(None);
        editor.press(
            from,
            Modifiers {
                alt: true,
                ..Default::default()
            },
        );
        let to = from + Point::new(13., 17.);
        editor.drag(
            to,
            Modifiers {
                alt: true,
                ..Default::default()
            },
        );
        editor.release(to, Modifiers::default());
        let bounds = editor.board_selection_bounds().unwrap();
        assert_eq!(bounds.top_left(), Point::new(13., 17.));
        let end = bounds.bottom_right();
        editor.press_handle(Handle::BottomRight, end);
        let doubled = end + Point::new(bounds.width(), bounds.height());
        editor.drag(doubled, Modifiers::default());
        editor.release(doubled, Modifiers::default());
        assert_eq!(editor.board_selection_bounds().unwrap().width(), 280.);
        editor.delete_selected();
        assert!(editor.document.annotations.is_empty());
        editor.undo();
        assert!(editor.board_selection_is_grouped());
        assert_eq!(editor.board_selection_bounds().unwrap().width(), 280.);
    }

    #[test]
    fn marquee_and_grid_match_working_on_selected_cards() {
        let mut editor = board();
        let from = Point::new(-15., -15.);
        let to = Point::new(150., 66.);
        editor.press(from, Modifiers::default());
        editor.drag(to, Modifiers::default());
        editor.release(to, Modifiers::default());
        assert_eq!(editor.board_selected_ids().len(), 2);
        editor.layout_board(BoardLayout::Grid, 20.);
        assert_eq!(editor.document.image.dimensions(), (160, 60));
        assert!(
            editor
                .document
                .annotations
                .iter()
                .all(|a| a.rect().height() == 60.)
        );
    }

    #[test]
    fn snap_guides_report_edge_centre_gap_and_page_labels() {
        let mut editor = board();
        // Card 1: (0,0)-(80,60), Card 2 (selected): (100,0)-(140,40), Page: (0,0)-(140,60).
        let start = Point::new(120., 20.);
        editor.press(start, Modifiers::default());

        // Drag card 2 slightly right of its initial 20 px gap from card 1 -> snaps to GapHorizontal(20) and TopEdges.
        editor.drag_with_board(Point::new(123., 22.), Modifiers::default(), 1., 20.);
        let state = editor.board_guides();
        assert_eq!(state.selection, Some(Rect::from_xywh(100., 0., 40., 40.)));
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::GapHorizontal
                && g.from == 80.
                && g.to == 100.
                && g.label == BoardGuideLabel::Gap(20)
        }));
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Horizontal
                && g.position == 0.
                && g.label == BoardGuideLabel::TopEdges
        }));

        // Drag card 2 near card 1's left edge and below card 1 by 20 px -> LeftEdges + GapVertical(20).
        editor.drag_with_board(Point::new(22., 103.), Modifiers::default(), 1., 20.);
        let state = editor.board_guides();
        assert_eq!(state.selection, Some(Rect::from_xywh(0., 80., 40., 40.)));
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Vertical
                && g.position == 0.
                && g.label == BoardGuideLabel::LeftEdges
        }));
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::GapVertical
                && g.from == 60.
                && g.to == 80.
                && g.label == BoardGuideLabel::Gap(20)
        }));

        // Drag card 2 near card 1's centre X and middle Y -> Centres + Middles.
        editor.drag_with_board(Point::new(42., 31.), Modifiers::default(), 1., 20.);
        let state = editor.board_guides();
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Vertical
                && g.position == 40.
                && g.label == BoardGuideLabel::Centres
        }));
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Horizontal
                && g.position == 30.
                && g.label == BoardGuideLabel::Middles
        }));

        // Drag card 2 near page right edge (140) and page bottom (60) -> Page guides.
        editor.drag_with_board(Point::new(121., 42.), Modifiers::default(), 1., 20.);
        let state = editor.board_guides();
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Horizontal
                && g.position == 60.
                && g.label == BoardGuideLabel::BottomEdges
        }));

        // Drag card 2 near page centre X (70) -> Page vertical guide (card 1 is at x=0..80, center 40, right 80).
        editor.drag_with_board(Point::new(71., 180.), Modifiers::default(), 1., 20.);
        let state = editor.board_guides();
        assert!(state.guides.iter().any(|g| {
            g.kind == BoardGuideKind::Vertical
                && g.position == 70.
                && g.label == BoardGuideLabel::Page
        }));

        // Holding Alt disables snapping and clears guides.
        editor.drag_with_board(
            Point::new(123., 22.),
            Modifiers { alt: true, ..Default::default() },
            1.,
            20.,
        );
        assert!(editor.board_guides().guides.is_empty());

        editor.release(Point::new(123., 22.), Modifiers::default());
        assert!(editor.board_guides().guides.is_empty());
        assert!(editor.board_guides().selection.is_none());
    }

    #[test]
    fn live_resize_readout_reports_card_snaps_and_selection_scale() {
        let mut editor = board();
        // Card 1: 80x60, Card 2 (selected): 40x40 at (100,0)-(140,40).
        let br = editor.selected().unwrap().rect().bottom_right();
        editor.press_handle(Handle::BottomRight, br);

        // Near 100% -> snaps to ActualSize (100% · 40 × 40).
        editor.drag_with_board(br + Point::new(2., 2.), Modifiers::default(), 1., 20.);
        assert_eq!(
            editor.board_resize_readout(),
            Some(BoardResizeReadout::Card {
                bounds: Rect::from_xywh(100., 0., 40., 40.),
                percent: 100,
                width: 40,
                height: 40,
                snap: Some(BoardResizeSnap::ActualSize),
            })
        );

        // Near Card 1's height (60 -> 150%) -> snaps to SameHeight.
        editor.drag_with_board(br + Point::new(19., 19.), Modifiers::default(), 1., 20.);
        assert_eq!(
            editor.board_resize_readout(),
            Some(BoardResizeReadout::Card {
                bounds: Rect::from_xywh(100., 0., 60., 60.),
                percent: 150,
                width: 60,
                height: 60,
                snap: Some(BoardResizeSnap::SameHeight),
            })
        );

        // Near Card 1's width (80 -> 200%) -> snaps to SameWidth.
        editor.drag_with_board(br + Point::new(41., 41.), Modifiers::default(), 1., 20.);
        assert_eq!(
            editor.board_resize_readout(),
            Some(BoardResizeReadout::Card {
                bounds: Rect::from_xywh(100., 0., 80., 80.),
                percent: 200,
                width: 80,
                height: 80,
                snap: Some(BoardResizeSnap::SameWidth),
            })
        );

        // With Alt, snapping is disabled -> snap is None.
        editor.drag_with_board(
            br + Point::new(22., 22.),
            Modifiers { alt: true, ..Default::default() },
            1.,
            20.,
        );
        assert_eq!(
            editor.board_resize_readout(),
            Some(BoardResizeReadout::Card {
                bounds: Rect::from_xywh(100., 0., 62., 62.),
                percent: 155,
                width: 62,
                height: 62,
                snap: None,
            })
        );

        editor.release(br + Point::new(22., 22.), Modifiers::default());
        assert_eq!(editor.board_resize_readout(), None);

        // Multi-selection resize readout + whole-pixel rounding on release.
        editor.board_select_all();
        let bounds = editor.board_selection_bounds().unwrap();
        let corner = bounds.bottom_right();
        editor.press_handle(Handle::BottomRight, corner);
        let to = corner + Point::new(bounds.width() * 0.25, bounds.height() * 0.25);
        editor.drag_with_board(to, Modifiers::default(), 1., 20.);
        assert_eq!(
            editor.board_resize_readout(),
            Some(BoardResizeReadout::Selection {
                bounds: Rect::from_xywh(
                    bounds.left,
                    bounds.top,
                    bounds.width() * 1.25,
                    bounds.height() * 1.25,
                ),
                percent: 125,
            })
        );
        editor.release(to, Modifiers::default());
        assert_eq!(editor.board_resize_readout(), None);
        for card in editor.document.annotations.iter().filter(|a| a.is_board_card()) {
            let r = card.rect();
            assert_eq!(r.left, r.left.round());
            assert_eq!(r.top, r.top.round());
            assert_eq!(r.width(), r.width().round());
            assert_eq!(r.height(), r.height().round());
        }
    }

    #[test]
    fn highlight_inserts_above_board_cards_and_below_shapes() {
        let mut editor = board();
        // Draw a rectangle on top of the board.
        editor.set_tool(EditorTool::Rectangle);
        editor.press(Point::new(10., 10.), Modifiers::default());
        editor.drag(Point::new(50., 40.), Modifiers::default());
        editor.release(Point::new(50., 40.), Modifiers::default());
        let rect_id = editor.selected_id().unwrap();

        // Now draw a highlight: it must go above both board cards and below the rectangle.
        editor.set_tool(EditorTool::Highlight);
        editor.press(Point::new(15., 15.), Modifiers::default());
        editor.drag(Point::new(45., 35.), Modifiers::default());
        editor.release(Point::new(45., 35.), Modifiers::default());
        let hi_id = editor.selected_id().unwrap();

        let last_card = editor
            .document
            .annotations
            .iter()
            .rposition(Annotation::is_board_card)
            .unwrap();
        let hi_idx = editor
            .document
            .annotations
            .iter()
            .position(|a| a.id == hi_id)
            .unwrap();
        let rect_idx = editor
            .document
            .annotations
            .iter()
            .position(|a| a.id == rect_id)
            .unwrap();
        assert!(hi_idx > last_card, "highlight must be above board cards");
        assert!(hi_idx < rect_idx, "highlight must stay below shapes");
    }

    #[test]
    fn marquee_intersects_cards_and_board_nudges_coalesce() {
        let mut editor = board();
        // Partial overlap marquee starting on empty space above Card 1 (0..80) and crossing into Card 2 (100..140).
        editor.press(Point::new(70., -10.), Modifiers::default());
        editor.drag(Point::new(105., 20.), Modifiers::default());
        editor.release(Point::new(105., 20.), Modifiers::default());
        assert_eq!(editor.board_selected_ids().len(), 2);

        let before_bounds = editor.board_selection_bounds().unwrap();
        for _ in 0..4 {
            editor.nudge_selected(1., 0.);
        }
        assert_eq!(
            editor.board_selection_bounds().unwrap().left,
            before_bounds.left + 4.
        );
        // One undo reverts the whole burst.
        editor.undo();
        assert_eq!(
            editor.board_selection_bounds().unwrap().left,
            before_bounds.left
        );
    }

    #[test]
    fn crop_in_rect_keeps_window_fixed_when_sliding_picture() {
        let mut editor = board();
        let card = editor.selected_id().unwrap();
        let fixed_window = Rect::from_xywh(105., 5., 20., 20.);
        editor.crop_board_picture_in_rect(card, Some([12, 8, 20, 20]), Some(fixed_window));
        let updated = editor.document.find(card).unwrap();
        assert_eq!(updated.picture_source(), Some([12, 8, 20, 20]));
        assert_eq!(updated.rect(), fixed_window);
        editor.undo();
        let restored = editor.document.find(card).unwrap();
        assert_eq!(restored.picture_source(), Some([0, 0, 40, 40]));
        assert_eq!(restored.rect(), Rect::from_xywh(100., 0., 40., 40.));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardLayout {
    Grid,
    AlignTops,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardGuideKind {
    Vertical,
    Horizontal,
    GapHorizontal,
    GapVertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardGuideLabel {
    LeftEdges,
    RightEdges,
    Centres,
    TopEdges,
    BottomEdges,
    Middles,
    Gap(u32),
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardGuide {
    pub kind: BoardGuideKind,
    pub position: f32,
    pub from: f32,
    pub to: f32,
    pub other: Rect,
    pub label: BoardGuideLabel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardGuides {
    pub guides: Vec<BoardGuide>,
    pub selection: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardResizeSnap {
    ActualSize,
    SameHeight,
    SameWidth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoardResizeReadout {
    Card {
        bounds: Rect,
        percent: u32,
        width: u32,
        height: u32,
        snap: Option<BoardResizeSnap>,
    },
    Selection {
        bounds: Rect,
        percent: u32,
    },
}

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct BoardMove {
    pub origin: Point,
    axis: Option<usize>,
    pub guides: [Option<BoardGuide>; 2],
    pub selection: Option<Rect>,
}

impl BoardMove {
    pub fn new(origin: Point) -> Self {
        Self {
            origin,
            ..Self::default()
        }
    }

    pub(super) fn displacement(
        &mut self,
        editor: &Editor,
        original: &Annotation,
        before: &Snapshot,
        pointer: Point,
        mods: Modifiers,
        zoom: f32,
        gap: f32,
    ) -> Point {
        let mut delta = [pointer.x - self.origin.x, pointer.y - self.origin.y];
        self.guides = [None; 2];
        self.selection = None;
        if !mods.shift {
            self.axis = None;
        } else if self.axis.is_none() && delta[0].abs().max(delta[1].abs()) > 4. / zoom {
            self.axis = Some(usize::from(delta[1].abs() > delta[0].abs()));
        }
        if let Some(axis) = self.axis {
            delta[1 - axis] = 0.;
        }
        let bounds = before
            .annotations
            .iter()
            .filter(|a| before.board_selection.contains(&a.id))
            .map(|a| editor.bounds_of(a))
            .reduce(|a, b| a.union(&b))
            .unwrap_or_else(|| editor.bounds_of(original));
        if !mods.alt {
            let page = editor.document.image_rect();
            let gap_px = gap.round().max(0.) as u32;
            let (w, h) = (bounds.width(), bounds.height());
            let target_x = bounds.left + delta[0];
            let target_y = bounds.top + delta[1];
            let mut best_x = 8. / zoom;
            let mut best_y = 8. / zoom;
            let mut dx = delta[0];
            let mut dy = delta[1];
            let mut guide_x = None;
            let mut guide_y = None;
            let axis = self.axis;
            let mut consider_x = |value: f32, guide: BoardGuide| {
                if axis == Some(1) {
                    return;
                }
                let distance = (value - target_x).abs();
                if distance < best_x {
                    best_x = distance;
                    dx = value - bounds.left;
                    guide_x = Some(guide);
                }
            };
            let mut consider_y = |value: f32, guide: BoardGuide| {
                if axis == Some(0) {
                    return;
                }
                let distance = (value - target_y).abs();
                if distance < best_y {
                    best_y = distance;
                    dy = value - bounds.top;
                    guide_y = Some(guide);
                }
            };
            for a in editor
                .document
                .annotations
                .iter()
                .filter(|a| !before.board_selection.contains(&a.id) && a.is_board_card())
            {
                let o = editor.bounds_of(a);
                let center = o.center();
                consider_x(
                    o.left,
                    BoardGuide {
                        kind: BoardGuideKind::Vertical,
                        position: o.left,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::LeftEdges,
                    },
                );
                consider_x(
                    o.right - w,
                    BoardGuide {
                        kind: BoardGuideKind::Vertical,
                        position: o.right,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::RightEdges,
                    },
                );
                consider_x(
                    center.x - w / 2.,
                    BoardGuide {
                        kind: BoardGuideKind::Vertical,
                        position: center.x,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::Centres,
                    },
                );
                consider_x(
                    o.right + gap,
                    BoardGuide {
                        kind: BoardGuideKind::GapHorizontal,
                        position: 0.,
                        from: o.right,
                        to: o.right + gap,
                        other: o,
                        label: BoardGuideLabel::Gap(gap_px),
                    },
                );
                consider_x(
                    o.left - w - gap,
                    BoardGuide {
                        kind: BoardGuideKind::GapHorizontal,
                        position: 0.,
                        from: o.left - gap,
                        to: o.left,
                        other: o,
                        label: BoardGuideLabel::Gap(gap_px),
                    },
                );
                consider_y(
                    o.top,
                    BoardGuide {
                        kind: BoardGuideKind::Horizontal,
                        position: o.top,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::TopEdges,
                    },
                );
                consider_y(
                    o.bottom - h,
                    BoardGuide {
                        kind: BoardGuideKind::Horizontal,
                        position: o.bottom,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::BottomEdges,
                    },
                );
                consider_y(
                    center.y - h / 2.,
                    BoardGuide {
                        kind: BoardGuideKind::Horizontal,
                        position: center.y,
                        from: 0.,
                        to: 0.,
                        other: o,
                        label: BoardGuideLabel::Middles,
                    },
                );
                consider_y(
                    o.bottom + gap,
                    BoardGuide {
                        kind: BoardGuideKind::GapVertical,
                        position: 0.,
                        from: o.bottom,
                        to: o.bottom + gap,
                        other: o,
                        label: BoardGuideLabel::Gap(gap_px),
                    },
                );
                consider_y(
                    o.top - h - gap,
                    BoardGuide {
                        kind: BoardGuideKind::GapVertical,
                        position: 0.,
                        from: o.top - gap,
                        to: o.top,
                        other: o,
                        label: BoardGuideLabel::Gap(gap_px),
                    },
                );
            }
            let page_center = page.center();
            consider_x(
                page.left,
                BoardGuide {
                    kind: BoardGuideKind::Vertical,
                    position: page.left,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            consider_x(
                page.right - w,
                BoardGuide {
                    kind: BoardGuideKind::Vertical,
                    position: page.right,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            consider_x(
                page_center.x - w / 2.,
                BoardGuide {
                    kind: BoardGuideKind::Vertical,
                    position: page_center.x,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            consider_y(
                page.top,
                BoardGuide {
                    kind: BoardGuideKind::Horizontal,
                    position: page.top,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            consider_y(
                page.bottom - h,
                BoardGuide {
                    kind: BoardGuideKind::Horizontal,
                    position: page.bottom,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            consider_y(
                page_center.y - h / 2.,
                BoardGuide {
                    kind: BoardGuideKind::Horizontal,
                    position: page_center.y,
                    from: 0.,
                    to: 0.,
                    other: page,
                    label: BoardGuideLabel::Page,
                },
            );
            delta = [dx, dy];
            self.guides = [guide_x, guide_y];
        }
        let rounded = Point::new(delta[0].round(), delta[1].round());
        self.selection = Some(bounds.offset(rounded.x, rounded.y));
        rounded
    }
}

fn place(cards: &[Rect], width: f32, height: f32, gap: f32, position: BoardPlacement) -> Rect {
    let Some(&reference) = cards.last() else {
        return Rect::from_xywh(0., 0., width, height);
    };
    let row = || {
        cards
            .iter()
            .filter(|r| r.top < reference.top + height && r.bottom > reference.top)
    };
    let (x, y) = match position {
        BoardPlacement::Left => (
            row().map(|r| r.left).fold(reference.left, f32::min) - width - gap,
            reference.top,
        ),
        BoardPlacement::Below => (
            cards.iter().map(|r| r.left).fold(reference.left, f32::min),
            cards
                .iter()
                .map(|r| r.bottom)
                .fold(reference.bottom, f32::max)
                + gap,
        ),
        BoardPlacement::Right => (
            row().map(|r| r.right).fold(reference.right, f32::max) + gap,
            reference.top,
        ),
        BoardPlacement::Over => (
            reference.center().x - width / 2.,
            reference.center().y - height / 2.,
        ),
    };
    Rect::from_xywh(x.round(), y.round(), width, height)
}

fn page(rect: Rect) -> Option<[i32; 4]> {
    let edges = [rect.left, rect.top, rect.right, rect.bottom];
    if edges
        .iter()
        .any(|n| !n.is_finite() || n.abs() > MAX_BOARD_PIXELS as f32)
    {
        return None;
    }
    let [l, t, r, b] = [
        (rect.left + 0.01).floor() as i32,
        (rect.top + 0.01).floor() as i32,
        (rect.right - 0.01).ceil() as i32,
        (rect.bottom - 0.01).ceil() as i32,
    ];
    let (w, h) = (r - l, b - t);
    (w > 0 && h > 0 && w as u64 * h as u64 <= MAX_BOARD_PIXELS).then_some([l, t, w, h])
}

fn make_card(image: Arc<RgbaImage>, rect: Rect, path: Option<String>) -> Annotation {
    let mut card = Annotation::new(
        EditorTool::Image,
        Kind::Image {
            image: SharedImage(image),
            path,
        },
        Point::new(rect.left, rect.top),
    );
    card.end = Point::new(rect.right, rect.bottom);
    card.stroke_width = 0.;
    card.stroke_color = Rgba8::TRANSPARENT;
    card
}

impl Editor {
    pub fn board_selected_ids(&self) -> &[Uuid] {
        if self.document.board.is_some() && self.board_selection.last().copied() == self.selected {
            &self.board_selection
        } else {
            self.selected.as_slice()
        }
    }

    pub(super) fn set_board_selection(&mut self, ids: Vec<Uuid>) {
        self.selected = ids.last().copied();
        self.board_selection = ids;
        self.coalesce = None;
    }

    fn board_members(&self, id: Uuid) -> Vec<Uuid> {
        let Some(group) = self.document.find(id).and_then(|a| a.board_group) else {
            return vec![id];
        };
        self.document
            .annotations
            .iter()
            .filter(|a| a.board_group == Some(group))
            .map(|a| a.id)
            .collect()
    }

    pub(super) fn board_select(&mut self, id: Uuid, toggle: bool) -> bool {
        let selected = self.board_selected_ids();
        if toggle {
            let mut new = selected.to_vec();
            let members = self.board_members(id);
            if selected.contains(&id) {
                new.retain(|id| !members.contains(id));
                self.set_board_selection(new);
                return false;
            }
            for id in members {
                if !new.contains(&id) {
                    new.push(id);
                }
            }
            self.set_board_selection(new);
        } else if !selected.contains(&id) {
            self.set_board_selection(self.board_members(id));
        }
        true
    }

    pub fn board_select_all(&mut self) -> Changes {
        if self.document.board.is_none() || self.tool != EditorTool::Select {
            return Changes::NONE;
        }
        self.set_board_selection(self.document.annotations.iter().map(|a| a.id).collect());
        Changes::SELECTION
    }

    pub fn board_selection_bounds(&self) -> Option<Rect> {
        let ids = self.board_selected_ids();
        if ids.len() < 2 {
            return None;
        }
        ids.iter()
            .filter_map(|&id| self.document.find(id))
            .map(|a| self.bounds_of(a))
            .reduce(|a, b| a.union(&b))
    }

    pub fn board_marquee(&self) -> Option<Rect> {
        match self.interaction {
            Interaction::BoardMarquee { rect, .. } => Some(rect),
            _ => None,
        }
    }

    pub(super) fn update_board_marquee(&mut self, rect: Rect, initial: &[Uuid]) {
        let mut selected = initial.to_vec();
        for a in &self.document.annotations {
            if matches!(a.kind, Kind::Spotlight { .. }) {
                continue;
            }
            let r = self.bounds_of(a);
            if r.left <= rect.right
                && r.right >= rect.left
                && r.top <= rect.bottom
                && r.bottom >= rect.top
            {
                for id in self.board_members(a.id) {
                    if !selected.contains(&id) {
                        selected.push(id);
                    }
                }
            }
        }
        self.set_board_selection(selected);
    }

    pub fn board_selection_is_grouped(&self) -> bool {
        let ids = self.board_selected_ids();
        ids.len() > 1
            && self
                .selected()
                .and_then(|a| a.board_group)
                .is_some_and(|group| {
                    ids.iter().all(|&id| {
                        self.document
                            .find(id)
                            .is_some_and(|a| a.board_group == Some(group))
                    })
                })
    }

    pub fn toggle_board_group(&mut self) -> Changes {
        if self.board_selected_ids().len() < 2 {
            return Changes::NONE;
        }
        let ids = self.board_selected_ids().to_vec();
        let before = self.snapshot();
        let group = (!self.board_selection_is_grouped()).then(Uuid::new_v4);
        for a in self
            .document
            .annotations
            .iter_mut()
            .filter(|a| ids.contains(&a.id))
        {
            a.board_group = group;
        }
        self.push_undo(before);
        Changes::CONTENT
    }

    pub(super) fn scale_board_selection(
        &mut self,
        bounds: Rect,
        handle: Handle,
        delta: Point,
        before: &Snapshot,
    ) -> Option<BoardResizeReadout> {
        let (x, y) = handle.direction();
        if x == 0 || y == 0 || bounds.width() <= 0. || bounds.height() <= 0. {
            return None;
        }
        let (w, h) = (bounds.width(), bounds.height());
        let anchor = Point::new(
            if x < 0 { bounds.right } else { bounds.left },
            if y < 0 { bounds.bottom } else { bounds.top },
        );
        let scale = ((w + delta.x * x as f32).abs() / w)
            .max((h + delta.y * y as f32).abs() / h)
            .max(0.05);
        for a in self
            .document
            .annotations
            .iter_mut()
            .filter(|a| before.board_selection.contains(&a.id))
        {
            if let Some(original) = before.annotations.iter().find(|old| old.id == a.id) {
                *a = original.clone();
                a.transform_points(|p| {
                    Point::new(
                        anchor.x + (p.x - anchor.x) * scale,
                        anchor.y + (p.y - anchor.y) * scale,
                    )
                });
            }
        }
        let next = Rect::from_xywh(
            if x < 0 { anchor.x - w * scale } else { anchor.x },
            if y < 0 { anchor.y - h * scale } else { anchor.y },
            w * scale,
            h * scale,
        );
        Some(BoardResizeReadout::Selection {
            bounds: next,
            percent: (scale * 100.).round() as u32,
        })
    }

    pub(super) fn round_board_cards(&mut self, ids: &[Uuid]) {
        for a in self
            .document
            .annotations
            .iter_mut()
            .filter(|a| a.is_board_card() && ids.contains(&a.id))
        {
            let r = a.rect();
            let left = r.left.round();
            let top = r.top.round();
            let width = r.width().round().max(1.);
            let height = r.height().round().max(1.);
            a.start = Point::new(left, top);
            a.end = Point::new(left + width, top + height);
        }
    }

    pub(super) fn resize_board_card(
        &self,
        card: &Annotation,
        handle: Handle,
        delta: Point,
        zoom: f32,
        alt: bool,
    ) -> Option<(Rect, BoardResizeReadout)> {
        let (hx, hy) = handle.direction();
        if self.document.board.is_none() || !card.is_board_card() || (hx, hy) == (0, 0) {
            return None;
        }
        let [_, _, width, height] = card.picture_source()?;
        let (w, h) = (width as f32, height as f32);
        let r = card.rect();
        let local = delta.rotate_around(Point::default(), -card.rotation);
        let scale_x = if hx != 0 {
            (r.width() + local.x * hx as f32).abs() / w
        } else {
            0.
        };
        let scale_y = if hy != 0 {
            (r.height() + local.y * hy as f32).abs() / h
        } else {
            0.
        };
        let raw = scale_x.max(scale_y);
        let mut scale = raw;
        let mut snap = None;
        if !alt {
            let mut allowed = 8. / zoom.max(0.01);
            let mut consider = |s: f32, kind: BoardResizeSnap| {
                let distance = (raw - s).abs() * w.max(h);
                if distance < allowed {
                    allowed = distance;
                    scale = s;
                    snap = Some(kind);
                }
            };
            consider(1., BoardResizeSnap::ActualSize);
            for other in self
                .document
                .annotations
                .iter()
                .filter(|a| a.id != card.id && a.is_board_card())
            {
                let o = self.bounds_of(other);
                consider(o.height() / h, BoardResizeSnap::SameHeight);
                consider(o.width() / w, BoardResizeSnap::SameWidth);
            }
        }
        scale = scale.max(16. / w.min(h));
        let (width, height) = ((w * scale).round().max(1.), (h * scale).round().max(1.));
        let center = r.center();
        let new_center = Point::new(
            center.x + hx as f32 * (width - r.width()) / 2.,
            center.y + hy as f32 * (height - r.height()) / 2.,
        )
        .rotate_around(center, card.rotation);
        let next = Rect::from_xywh(
            new_center.x - width / 2.,
            new_center.y - height / 2.,
            width,
            height,
        );
        let bounds = if card.rotation == 0. {
            next
        } else {
            let c = next.center();
            [
                next.top_left(),
                Point::new(next.right, next.top),
                next.bottom_right(),
                Point::new(next.left, next.bottom),
            ]
            .into_iter()
            .map(|p| p.rotate_around(c, card.rotation))
            .fold(
                Rect::new(f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
                |acc, p| acc.union(&Rect::from_points(p, p)),
            )
        };
        let readout = BoardResizeReadout::Card {
            bounds,
            percent: (width / w * 100.).round() as u32,
            width: width as u32,
            height: height as u32,
            snap,
        };
        Some((next, readout))
    }

    pub(super) fn remove_board_cards(&mut self) {
        if self.document.board.take().is_none() {
            return;
        }
        self.document.annotations.retain(|a| !a.is_board_card());
        self.board_selection.clear();
        if self
            .selected
            .is_some_and(|id| self.document.find(id).is_none())
        {
            self.selected = None;
        }
    }

    fn card_boxes(&self, except: Option<Uuid>) -> impl Iterator<Item = Rect> + '_ {
        self.document
            .annotations
            .iter()
            .filter(move |a| a.is_board_card() && Some(a.id) != except)
            .map(|a| self.bounds_of(a))
    }

    fn board_content(&self, except: Option<Uuid>) -> Option<Rect> {
        self.document
            .annotations
            .iter()
            .filter(|a| !a.is_effect() && Some(a.id) != except)
            .map(|a| self.bounds_of(a))
            .filter(|r| r.width() > 0. || r.height() > 0.)
            .reduce(|a, b| a.union(&b))
    }

    fn set_page(&mut self, color: Rgba8, [left, top, width, height]: [i32; 4]) {
        if (self.document.width(), self.document.height()) != (width as u32, height as u32)
            || self.document.board.is_none()
        {
            self.document.image = Arc::new(RgbaImage::from_pixel(
                width as u32,
                height as u32,
                Rgba([color.r, color.g, color.b, color.a]),
            ));
        }
        self.document.board = Some(color);
        if left != 0 || top != 0 {
            for a in &mut self.document.annotations {
                a.move_by(-left as f32, -top as f32);
            }
        }
    }

    /// Auto-places the incoming picture to the right. Entering the board and
    /// placing the picture are one undo step, including the page dimensions.
    pub fn insert_board_picture(
        &mut self,
        image: RgbaImage,
        path: Option<String>,
        color: Rgba8,
        gap: f32,
    ) -> Changes {
        if image.width() == 0 || image.height() == 0 {
            return Changes::NONE;
        }
        let frame = self.document.image_rect();
        let entering = self.document.board.is_none();
        let cards: Vec<_> = entering
            .then_some(frame)
            .into_iter()
            .chain(self.card_boxes(None))
            .collect();
        let rect = place(
            &cards,
            image.width() as f32,
            image.height() as f32,
            gap,
            BoardPlacement::Right,
        );
        let content = self
            .board_content(None)
            .map_or(frame, |b| b.union(&frame))
            .union(&rect);
        let Some(p) = page(content) else {
            return Changes::NONE;
        };
        self.cancel_interaction();
        let before = self.snapshot();
        if entering {
            let original = make_card(self.document.image.clone(), frame, None);
            self.document.annotations.insert(0, original);
        }
        let card = make_card(Arc::new(image), rect, path);
        self.selected = Some(card.id);
        let at = self
            .document
            .annotations
            .iter()
            .rposition(Annotation::is_board_card)
            .map_or(0, |i| i + 1);
        self.document.annotations.insert(at, card);
        self.set_page(self.document.board.unwrap_or(color), p);
        self.tool = EditorTool::Select;
        self.pending_crop = None;
        self.push_undo(before);
        Changes::ALL
    }

    pub fn place_board_picture(
        &mut self,
        id: Uuid,
        placement: BoardPlacement,
        gap: f32,
    ) -> Changes {
        let Some(color) = self.document.board else {
            return Changes::NONE;
        };
        let Some(a) = self.document.find(id).filter(|a| a.is_board_card()) else {
            return Changes::NONE;
        };
        let cards: Vec<_> = self.card_boxes(Some(id)).collect();
        if cards.is_empty() {
            return Changes::NONE;
        }
        let bounds = a.rect();
        let placed = place(&cards, bounds.width(), bounds.height(), gap, placement);
        let proposed = self
            .board_content(Some(id))
            .map_or(placed, |r| r.union(&placed));
        let Some(p) = page(proposed) else {
            return Changes::NONE;
        };
        let before = self.snapshot();
        if let Some(card) = self.document.find_mut(id) {
            card.move_by(placed.left - bounds.left, placed.top - bounds.top);
        }
        self.set_page(color, p);
        self.selected = Some(id);
        self.push_undo(before);
        Changes::ALL
    }

    pub fn fit_board(&mut self) -> Changes {
        self.fit_board_shifted().0
    }

    pub fn fit_board_shifted(&mut self) -> (Changes, i32, i32) {
        let Some(color) = self.document.board else {
            return (Changes::NONE, 0, 0);
        };
        let Some(p) = self.board_content(None).and_then(page) else {
            return (Changes::NONE, 0, 0);
        };
        if p == [
            0,
            0,
            self.document.width() as i32,
            self.document.height() as i32,
        ] {
            return (Changes::NONE, 0, 0);
        }
        let before = self.snapshot();
        self.set_page(color, p);
        self.push_undo(before);
        (Changes::ALL, p[0], p[1])
    }

    pub fn board_spill(&self) -> usize {
        let page = self.document.image_rect();
        self.document
            .annotations
            .iter()
            .filter(|a| {
                let b = self.bounds_of(a);
                !a.is_effect()
                    && (b.left < page.left - 0.5
                        || b.top < page.top - 0.5
                        || b.right > page.right + 0.5
                        || b.bottom > page.bottom + 0.5)
            })
            .count()
    }

    pub fn layout_board(&mut self, layout: BoardLayout, gap: f32) -> Changes {
        let Some(color) = self.document.board else {
            return Changes::NONE;
        };
        if layout == BoardLayout::AlignTops {
            return self.align_board_tops();
        }
        let annotations = &self.document.annotations;
        let ids = self.board_selected_ids();
        let cards = || {
            annotations
                .iter()
                .filter(|a| a.is_board_card() && a.rect().height() > 0. && a.rect().width() > 0.)
        };
        let mut arranged: Vec<_> = cards().filter(|a| ids.contains(&a.id)).collect();
        if arranged.len() < 2 {
            arranged = cards().collect();
        }
        if arranged.len() < 2 {
            return Changes::NONE;
        }
        let row_band = arranged
            .iter()
            .map(|a| a.rect().height())
            .fold(f32::INFINITY, f32::min)
            / 2.;
        arranged.sort_by(|a, b| {
            let (a, b) = (a.rect(), b.rect());
            (a.top / row_band)
                .round()
                .total_cmp(&(b.top / row_band).round())
                .then(a.left.total_cmp(&b.left))
        });
        let origin = arranged
            .iter()
            .map(|a| a.rect())
            .reduce(|a, b| a.union(&b))
            .unwrap();
        let height = arranged[0].rect().height();
        let scaled_width = |r: Rect| (r.width() * height / r.height()).round().max(1.);
        let first_column = arranged
            .iter()
            .step_by(2)
            .map(|a| scaled_width(a.rect()))
            .fold(0., f32::max);
        let mut next = annotations.clone();
        for (i, card) in arranged.into_iter().enumerate() {
            let r = card.rect();
            let x = origin.left + (i % 2) as f32 * (first_column + gap);
            let y = origin.top + (i / 2) as f32 * (height + gap);
            let width = scaled_width(r);
            let grouped = card
                .board_group
                .filter(|group| cards().filter(|a| a.board_group == Some(*group)).count() == 1);
            for a in &mut next {
                if a.id == card.id {
                    a.start = Point::new(x, y);
                    a.end = Point::new(x + width, y + height);
                } else if grouped.is_some() && a.board_group == grouped {
                    let scale = width / r.width();
                    a.transform_points(|p| {
                        Point::new(x + (p.x - r.left) * scale, y + (p.y - r.top) * scale)
                    });
                }
            }
        }
        let content = next
            .iter()
            .filter(|a| !a.is_effect())
            .map(|a| self.bounds_of(a))
            .reduce(|a, b| a.union(&b));
        let Some(p) = content.and_then(page) else {
            return Changes::NONE;
        };
        let before = self.snapshot();
        self.document.annotations = next;
        self.set_page(color, p);
        self.push_undo(before);
        Changes::ALL
    }

    fn align_board_tops(&mut self) -> Changes {
        use std::collections::HashMap;
        let ids = self.board_selected_ids().to_vec();
        let mut tops: HashMap<Uuid, f32> = HashMap::new();
        for a in self
            .document
            .annotations
            .iter()
            .filter(|a| ids.contains(&a.id))
        {
            let top = self.bounds_of(a).top;
            tops.entry(a.board_group.unwrap_or(a.id))
                .and_modify(|current| *current = current.min(top))
                .or_insert(top);
        }
        if tops.len() < 2 {
            return Changes::NONE;
        }
        let top = tops.values().copied().fold(f32::INFINITY, f32::min);
        let before = self.snapshot();
        for a in self
            .document
            .annotations
            .iter_mut()
            .filter(|a| ids.contains(&a.id))
        {
            a.move_by(0., top - tops[&a.board_group.unwrap_or(a.id)]);
        }
        self.push_undo(before);
        Changes::CONTENT
    }

    /// Source pixels remain shared by the card, the clipboard and the undo stack.
    pub fn crop_board_picture(&mut self, id: Uuid, crop: Option<[u32; 4]>) -> Changes {
        self.crop_board_picture_in_rect(id, crop, None)
    }

    /// Crops a board card to `crop` (or the whole source when `None`), optionally placing the
    /// cropped card at an explicit canvas `rect` (used when the picture was slid under the crop frame).
    pub fn crop_board_picture_in_rect(
        &mut self,
        id: Uuid,
        crop: Option<[u32; 4]>,
        target_rect: Option<Rect>,
    ) -> Changes {
        if self.document.board.is_none() {
            return Changes::NONE;
        }
        let Some(card) = self.document.find(id).filter(|a| a.is_board_card()) else {
            return Changes::NONE;
        };
        let Kind::Image { image, .. } = &card.kind else {
            return Changes::NONE;
        };
        let old = card.picture_source().unwrap();
        let source = [0, 0, image.width(), image.height()];
        let new = crop.unwrap_or(source);
        if new[2] == 0
            || new[3] == 0
            || new[0].saturating_add(new[2]) > source[2]
            || new[1].saturating_add(new[3]) > source[3]
        {
            return Changes::NONE;
        }
        let rect = card.rect();
        let scale = (rect.width() / old[2] as f32, rect.height() / old[3] as f32);
        let next_rect = target_rect.unwrap_or_else(|| {
            let left = rect.left + (new[0] as f32 - old[0] as f32) * scale.0;
            let top = rect.top + (new[1] as f32 - old[1] as f32) * scale.1;
            Rect::from_xywh(left, top, new[2] as f32 * scale.0, new[3] as f32 * scale.1)
        });
        if new == old
            && (next_rect.left - rect.left).abs() < 0.01
            && (next_rect.top - rect.top).abs() < 0.01
            && (next_rect.right - rect.right).abs() < 0.01
            && (next_rect.bottom - rect.bottom).abs() < 0.01
        {
            return Changes::NONE;
        }
        let before = self.snapshot();
        let card = self.document.find_mut(id).unwrap();
        card.start = next_rect.top_left();
        card.end = next_rect.bottom_right();
        card.picture_crop = (new != source).then_some(new);
        self.push_undo(before);
        Changes::CONTENT
    }
}
