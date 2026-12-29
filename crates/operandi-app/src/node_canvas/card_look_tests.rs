//! The card look (`PaintStyle::card`; Sylvain, 2026-12-21, mockup
//! style): node cards with a left stripe and a left-aligned title, the
//! step badge, frames with a title chip, and the dot grid. Off by
//! default, so the material board and the Node Material graph keep their
//! look.
use super::dots::Fan;
use super::geometry_tests::node;
use super::model::{Badge, BoxIcon, BoxLook, CanvasBox, CanvasModel, Display};
use super::node_look_tests::{ICON, painted, rects_in, text_at};
use super::paint_chip::{CHIP_ROOM, ChipPart, chip_part_rect, chip_rect};
use super::style::{CanvasStyle, CardLook};
use eframe::egui::epaint::Shape;
use eframe::egui::{Color32, Rect, pos2, vec2};

const HEADER: Color32 = Color32::from_rgb(0x34, 0x36, 0x3c);
const STRIPE: Color32 = Color32::from_rgb(120, 190, 230);
const CHIP: Color32 = Color32::from_rgb(1, 2, 3);
const MARK: Color32 = Color32::from_rgb(0xf2, 0xa3, 0x3a);
const GRID: Color32 = Color32::from_rgb(9, 9, 9);

fn card_style() -> CanvasStyle {
    let mut s = CanvasStyle::default();
    s.paint.card = Some(CardLook {
        shadow: Color32::from_black_alpha(89),
        grid: Some(GRID),
        chip: CHIP,
        bank_fill: Color32::from_black_alpha(46),
        bank_line: Color32::from_gray(60),
        mark: MARK,
    });
    s
}

fn card(id: &str, rect: [f32; 4], display: Display, title: &str) -> CanvasBox {
    CanvasBox {
        display,
        title: title.into(),
        header_h: 24.,
        look: BoxLook {
            fill: Color32::from_gray(46),
            header: Some(HEADER),
            outline: Color32::from_gray(80),
            text: Color32::WHITE,
            strip: Some(STRIPE),
            ..BoxLook::default()
        },
        ..node(id, rect, vec![])
    }
}

fn one(b: CanvasBox) -> CanvasModel {
    CanvasModel {
        boxes: vec![b],
        ..CanvasModel::default()
    }
}

#[test]
fn the_card_look_is_off_by_default_and_on_every_node_graph_level() {
    assert!(CanvasStyle::default().paint.card.is_none());
    // Plan 3.5 (NG-90b): the material board and the Node Material graph
    // take it too.
    assert!(
        crate::nodes::node_board_canvas::board_style()
            .paint
            .card
            .is_some()
    );
    assert!(
        crate::nodes::node_graph_canvas::graph_style()
            .paint
            .card
            .is_some()
    );
    // Off, the family strip stays a thin band along the top (NG-92).
    let m = one(card("a", [100., 100., 150., 60.], Display::Expanded, "A"));
    let shapes = painted(&m, &CanvasStyle::default(), &Fan::None, 1.);
    let strips = rects_in(&shapes, STRIPE);
    assert_eq!(strips.len(), 1);
    assert_eq!(strips[0].1.height(), 3.);
    assert!(
        !shapes
            .iter()
            .any(|s| matches!(s, Shape::Mesh(m) if m.texture_id != ICON))
    );
}

#[test]
fn a_card_has_its_header_band_and_its_title_after_the_icon_on_the_left() {
    let mut b = card("a", [100., 100., 150., 60.], Display::Expanded, "Name");
    b.icon = Some(BoxIcon {
        texture: ICON,
        tint: Color32::WHITE,
    });
    let shapes = painted(&one(b), &card_style(), &Fan::None, 1.);
    let bands = rects_in(&shapes, HEADER);
    assert_eq!(
        bands[0].1,
        Rect::from_min_size(pos2(100., 100.), vec2(150., 24.))
    );
    // The stripe is the header's shape cut to its left 4 points.
    assert_eq!(rects_in(&shapes, STRIPE)[0].1, bands[0].1);
    // Padding 8, icon 16 with 5 of room each side, gap 6 (mockup `.hd`).
    let t = text_at(&shapes, "Name").unwrap();
    assert!((t.left() - 140.).abs() < 0.5, "{t:?}");
    assert!((t.center().y - 112.).abs() < 1., "{t:?}");
}

#[test]
fn a_compact_card_is_all_header_with_its_title_left_aligned() {
    let b = card("a", [100., 100., 200., 28.], Display::Compact, "Short");
    let shapes = painted(&one(b), &card_style(), &Fan::None, 1.);
    assert_eq!(
        rects_in(&shapes, HEADER)[0].1,
        Rect::from_min_size(pos2(100., 100.), vec2(200., 28.))
    );
    let t = text_at(&shapes, "Short").unwrap();
    assert!((t.left() - 108.).abs() < 0.5, "not centred: {t:?}");
}

#[test]
fn the_title_stops_before_the_room_a_level_keeps_for_its_mark() {
    let mut b = card(
        "a",
        [100., 100., 120., 28.],
        Display::Compact,
        "A rather long mesh name",
    );
    b.look.end_room = 50.;
    let shapes = painted(&one(b), &card_style(), &Fan::None, 1.);
    let t = text_at(&shapes, "A rather long mesh name").unwrap();
    assert!(t.right() <= 220. - 8. - 50. + 0.5, "cut with …: {t:?}");
}

#[test]
fn a_step_badge_sits_inside_at_the_right_end_centred_on_the_header() {
    let mut b = card(
        "a",
        [100., 100., 150., 60.],
        Display::Expanded,
        "A long step name",
    );
    b.look.badge = Some(Badge::Number(3));
    let shapes = painted(&one(b), &card_style(), &Fan::None, 1.);
    let pill = rects_in(&shapes, MARK)[0].1;
    // Sylvain, 2026-12-21: inside the node, 8 in from its right edge,
    // centred on its header (24 high here); 18 high, at least as wide.
    assert_eq!(pill.height(), 18.);
    assert!(pill.width() >= 18.);
    assert_eq!(pill.right(), 250. - 8.);
    assert_eq!(pill.center().y, 112.);
    assert!(pill.contains(text_at(&shapes, "3").unwrap().center()));
    // The title stops before it.
    let title = text_at(&shapes, "A long step name").unwrap();
    assert!(title.right() < pill.left(), "{title:?} {pill:?}");
    assert_eq!(Badge::Dash.text(), "–");
}

#[test]
fn a_frame_has_a_dashed_border_and_its_title_in_a_chip() {
    let mut f = card("f", [100., 100., 400., 200.], Display::Frame, "Mesh Stack");
    f.look.lead = Some('▾');
    f.look.chip_open = true;
    f.look.header = None;
    f.header_h = 0.;
    let shapes = painted(&one(f.clone()), &card_style(), &Fan::None, 1.);
    // Sylvain, 2026-12-21: one pill above the frame's top-left corner,
    // outside it, holding ▾, the title and the go-in mark.
    let chip = chip_rect(&f, f.page_rect(), 1.).unwrap();
    assert_eq!(chip.min, pos2(100., 100. - CHIP_ROOM));
    assert!(chip.bottom() < 100.);
    assert!(chip.width() < 200.);
    let title = text_at(&shapes, "Mesh Stack").unwrap();
    let lead = text_at(&shapes, "▾").unwrap();
    assert!(chip.contains(title.center()) && chip.contains(lead.center()));
    assert!(lead.right() < title.left());
    let at = |part| chip_part_rect(&f, f.page_rect(), 1., part).unwrap();
    assert!(at(ChipPart::Lead).contains(lead.center()));
    assert!(at(ChipPart::Open).left() > title.center().x);
    assert!(rects_in(&shapes, HEADER).is_empty(), "no title band");
    // Dashed: line pieces, no solid outline.
    // (The go-in mark in the chip is drawn with strokes of its own.)
    let solid =
        |s: &Shape| matches!(s, Shape::Rect(r) if r.stroke.width > 0. && !chip.intersects(r.rect));
    assert!(!shapes.iter().any(solid));
    assert!(
        shapes
            .iter()
            .filter(|s| matches!(s, Shape::LineSegment { .. } | Shape::Path(_)))
            .count()
            > 4
    );
    // Selected: a solid border with its ring.
    f.selected = true;
    let shapes = painted(&one(f), &card_style(), &Fan::None, 1.);
    assert_eq!(shapes.iter().filter(|s| solid(s)).count(), 2);
}

#[test]
fn a_frame_edited_in_place_is_tinted_with_a_fainter_border() {
    let mut f = card("f", [100., 100., 400., 200.], Display::Frame, "S");
    f.look.header = None;
    f.look.editing = true;
    let style = card_style();
    let accent = style.paint.accent;
    let shapes = painted(&one(f), &style, &Fan::None, 1.);
    assert_eq!(rects_in(&shapes, accent.gamma_multiply(0.04)).len(), 1);
    let faint = accent.gamma_multiply(0.6);
    let dashes = shapes.iter().filter(|s| match s {
        Shape::LineSegment { stroke, .. } => stroke.color == faint,
        Shape::Path(p) => p.stroke.color == eframe::egui::epaint::ColorMode::Solid(faint),
        _ => false,
    });
    assert!(dashes.count() > 4);
    assert!(
        !shapes
            .iter()
            .any(|s| matches!(s, Shape::Rect(r) if r.stroke.color == accent))
    );
}

#[test]
fn a_frame_on_a_page_flowing_down_has_its_chip_left_of_it_as_a_column() {
    let mut f = card("f", [100., 100., 200., 400.], Display::Frame, "Mesh Stack");
    f.look.lead = Some('▾');
    f.look.chip_open = true;
    f.look.chip_left = true;
    f.header_h = 0.;
    let chip = chip_rect(&f, f.page_rect(), 1.).unwrap();
    assert_eq!(chip.min, pos2(100. - CHIP_ROOM, 100.));
    assert!(chip.right() < 100. && chip.height() > chip.width());
    let at = |part| chip_part_rect(&f, f.page_rect(), 1., part).unwrap();
    assert!(at(ChipPart::Lead).center().y < at(ChipPart::Title).center().y);
    assert!(at(ChipPart::Title).center().y < at(ChipPart::Open).center().y);
    // The title reads upward, turned a quarter.
    let shapes = painted(&one(f), &card_style(), &Fan::None, 1.);
    let turned = |s: &Shape| matches!(s, Shape::Text(t) if t.angle != 0.);
    assert_eq!(shapes.iter().filter(|s| turned(s)).count(), 1);
}

#[test]
fn a_frame_without_title_or_marks_has_no_chip() {
    let mut f = card("f", [0., 0., 100., 100.], Display::Frame, "");
    f.look.lead = None;
    assert!(chip_rect(&f, f.page_rect(), 1.).is_none());
}

#[test]
fn the_dot_grid_is_one_mesh_in_the_grid_colour() {
    let shapes = painted(&CanvasModel::default(), &card_style(), &Fan::None, 1.);
    let grids: Vec<_> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Mesh(m) if m.vertices.first().is_some_and(|v| v.color == GRID) => Some(m),
            _ => None,
        })
        .collect();
    assert_eq!(grids.len(), 1);
    // 800 × 600 points, a dot every 20: about 41 × 31 dots, 4 corners each.
    assert!(
        grids[0].vertices.len() >= 40 * 30 * 4,
        "{}",
        grids[0].vertices.len()
    );
}

#[test]
fn the_rig_and_its_stack_levels_paint_with_the_card_look() {
    let ctx = eframe::egui::Context::default();
    let mut card = None;
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            card = crate::rigging::schematic_canvas::rig_style(ui).paint.card;
        });
    });
    let card = card.expect("the rig's style has the card look");
    assert_eq!(card.mark, crate::node_canvas::schematic_look::MARK);
    assert!(card.grid.is_some(), "the rig page has the dot grid");
}
