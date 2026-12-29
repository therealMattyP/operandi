//! The canvas's node look from the node graph spec's Draft 28 (Sylvain,
//! 2026-12-20): the icon before a node's name (NG-90a), port name pills
//! that keep their screen size and never overlap (NG-94), and the IN /
//! OUT "+" buttons placed by the flow at a screen-constant distance, on
//! black pills drawn above every node (NG-115).
use super::dots::{
    Edge, Fan, Orientation, PLUS_GAP, PLUS_HALF, PLUS_IN, PLUS_OUT, PLUS_REACH, button_spot,
    fan_ports,
};
use super::geometry::ScreenGeometry;
use super::geometry_tests::{node, port, wire};
use super::gesture::CanvasState;
use super::model::{BoxIcon, BoxId, CanvasBox, CanvasModel, Display, Port, Side};
use super::paint::{Overlay, paint};
use super::paint_fan::{PILL_H, spread};
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::epaint::{ClippedShape, Shape};
use eframe::egui::{
    self, CentralPanel, Color32, Context, Frame, Pos2, Rect, TextureId, pos2, vec2,
};

pub(super) const PANEL: Rect = Rect::from_min_max(Pos2::ZERO, pos2(800., 600.));
/// The black the rig gives its pills (NG-94, NG-115).
const BLACK: Color32 = Color32::BLACK;
pub(super) const ICON: TextureId = TextureId::User(77);

/// The style the rig paints with, as far as these tests care: a port fan,
/// black pills, and the flow `o`.
fn style(o: Orientation) -> CanvasStyle {
    let mut s = CanvasStyle {
        port_fan: true,
        orientation: o,
        ..CanvasStyle::default()
    };
    s.paint.pill_fill = BLACK;
    s
}

pub(super) fn view(zoom: f32) -> super::view::Transform {
    CanvasView {
        zoom,
        ..CanvasView::default()
    }
    .transform(PANEL, CanvasStyle::default().anchor)
}

/// `model` drawn with `fan` up at `zoom`: the shapes in paint order.
pub(super) fn painted(
    model: &CanvasModel,
    style: &CanvasStyle,
    fan: &Fan,
    zoom: f32,
) -> Vec<Shape> {
    let ctx = Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(PANEL),
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let t = view(zoom);
            let fan = fan_ports(model, fan, &|_, _| true);
            let geo = ScreenGeometry::new(model, style, &t).with_fan(fan);
            paint(
                &ui.painter_at(PANEL),
                &geo,
                style,
                &Overlay::None,
                &mut |_, _| {},
            );
        });
    });
    let mut shapes = vec![];
    for ClippedShape { shape, .. } in out.shapes {
        flatten(shape, &mut shapes);
    }
    shapes
}

fn flatten(shape: Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(v) => v.into_iter().for_each(|s| flatten(s, out)),
        Shape::Noop => {}
        s => out.push(s),
    }
}

/// Every filled rect in `colour`, in paint order, with its index.
pub(super) fn rects_in(shapes: &[Shape], colour: Color32) -> Vec<(usize, Rect)> {
    shapes
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            Shape::Rect(r) if r.fill == colour => Some((i, r.rect)),
            _ => None,
        })
        .collect()
}

pub(super) fn text_at(shapes: &[Shape], text: &str) -> Option<Rect> {
    shapes.iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == text => {
            Some(Rect::from_min_size(t.pos, t.galley.size()))
        }
        _ => None,
    })
}

fn image_rect(shapes: &[Shape]) -> Option<Rect> {
    shapes.iter().find_map(|s| match s {
        Shape::Mesh(m) if m.texture_id == ICON => Some(Rect::from_points(
            &m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>(),
        )),
        _ => None,
    })
}

/// A box with an IN and an OUT "+" button and nothing else.
fn with_buttons(id: &str, rect: [f32; 4], display: Display) -> CanvasBox {
    let button = |name: &str, side| Port {
        name: name.into(),
        side,
        label: Some(if side == Side::Input { "IN" } else { "OUT" }.into()),
        button: true,
        ..Port::default()
    };
    CanvasBox {
        display,
        look: fill_look(),
        ..node(
            id,
            rect,
            vec![button("+", Side::Input), button("+", Side::Output)],
        )
    }
}

fn fill_look() -> super::model::BoxLook {
    super::model::BoxLook {
        fill: Color32::from_gray(60),
        text: Color32::WHITE,
        ..Default::default()
    }
}

fn button_dots(geo: &ScreenGeometry, id: &str) -> Vec<(Side, Pos2, Edge)> {
    geo.dots()
        .iter()
        .filter(|d| d.button && d.port.node.0 == id)
        .map(|d| (d.port.side, d.pos, d.edge))
        .collect()
}

// -- NG-90a --------------------------------------------------------------

#[test]
fn ng90a_an_expanded_node_shows_its_icon_before_its_name_at_the_names_height() {
    for zoom in [1., 2.] {
        let mut b = node("a", [100., 100., 150., 60.], vec![]);
        b.title = "Sphere".into();
        b.header_h = 22.;
        b.look = fill_look();
        let plain = painted(
            &CanvasModel {
                boxes: vec![b.clone()],
                ..Default::default()
            },
            &style(Orientation::Horizontal),
            &Fan::None,
            zoom,
        );
        let before = text_at(&plain, "Sphere").expect("the name");
        assert!(image_rect(&plain).is_none(), "no icon, none drawn");
        b.icon = Some(BoxIcon {
            texture: ICON,
            tint: Color32::WHITE,
        });
        let shown = painted(
            &CanvasModel {
                boxes: vec![b],
                ..Default::default()
            },
            &style(Orientation::Horizontal),
            &Fan::None,
            zoom,
        );
        let icon = image_rect(&shown).expect("the icon");
        let after = text_at(&shown, "Sphere").expect("the name");
        assert!((icon.width() - 16. * zoom).abs() < 0.01, "{icon:?}");
        assert!(
            (icon.left() - before.left()).abs() < 0.01,
            "where the name began"
        );
        assert!((after.left() - (icon.right() + 4. * zoom)).abs() < 0.01);
        assert!(
            (icon.center().y - after.center().y).abs() < 0.5,
            "on its line"
        );
    }
}

#[test]
fn ng90a_a_compact_node_centres_its_icon_and_name_together() {
    let mut b = node("a", [100., 100., 160., 30.], vec![]);
    b.display = Display::Compact;
    b.title = "Box".into();
    b.look = fill_look();
    b.icon = Some(BoxIcon {
        texture: ICON,
        tint: Color32::from_white_alpha(100),
    });
    let model = CanvasModel {
        boxes: vec![b],
        ..Default::default()
    };
    let shapes = painted(&model, &style(Orientation::Horizontal), &Fan::None, 1.);
    let icon = image_rect(&shapes).expect("the icon");
    let name = text_at(&shapes, "Box").expect("the name");
    let middle = (icon.left() + name.right()) / 2.;
    let r = view(1.).rect_to_screen(Rect::from_min_size(pos2(100., 100.), vec2(160., 30.)));
    assert!((middle - r.center().x).abs() < 0.5, "{middle} vs {r:?}");
    assert!(icon.right() < name.left());
    // The level's tint (a disabled node's fade) is kept, not the box's
    // selection colour.
    let tint = shapes.iter().find_map(|s| match s {
        Shape::Mesh(m) if m.texture_id == ICON => Some(m.vertices[0].color),
        _ => None,
    });
    assert_eq!(tint, Some(Color32::from_white_alpha(100)));
}

// -- NG-115 --------------------------------------------------------------

#[test]
fn ng115_buttons_sit_under_the_node_flowing_right_in_screen_points_at_any_zoom() {
    let r = Rect::from_min_size(pos2(100., 100.), vec2(150., 60.));
    let (in_at, in_edge) = button_spot(r, Orientation::Horizontal, true, 0);
    let (out_at, _) = button_spot(r, Orientation::Horizontal, false, 0);
    assert_eq!(in_edge, Edge::Bottom);
    // The pill's edge PLUS_OUT under the node, PLUS_IN in from its corner.
    assert_eq!(in_at.y - PLUS_HALF, r.bottom() + PLUS_OUT);
    assert_eq!(in_at.x - PLUS_HALF, r.left() + PLUS_IN);
    assert_eq!(out_at.x + PLUS_HALF, r.right() - PLUS_IN);
    // Compact or expanded alike, and the same distance at any zoom.
    for display in [Display::Compact, Display::Expanded] {
        for zoom in [0.25, 1., 3.] {
            let model = CanvasModel {
                boxes: vec![with_buttons("a", [0., 0., 150., 60.], display)],
                ..Default::default()
            };
            let st = style(Orientation::Horizontal);
            let fan = fan_ports(&model, &Fan::Box(BoxId::new("a")), &|_, _| true);
            let geo = ScreenGeometry::new(&model, &st, &view(zoom)).with_fan(fan);
            let box_r = geo.rect(&BoxId::new("a")).unwrap();
            let dots = button_dots(&geo, "a");
            assert_eq!(dots.len(), 2, "{display:?} at {zoom}");
            for (side, at, edge) in dots {
                assert_eq!(edge, Edge::Bottom);
                assert!((at.y - box_r.bottom() - PLUS_OUT - PLUS_HALF).abs() < 1e-3);
                let inset = if side == Side::Input {
                    at.x - box_r.left()
                } else {
                    box_r.right() - at.x
                };
                assert!((inset - PLUS_IN - PLUS_HALF).abs() < 1e-3, "{side:?}");
            }
        }
    }
}

#[test]
fn ng115_flowing_down_they_sit_on_the_right_centred_on_a_short_node() {
    let tall = Rect::from_min_size(pos2(0., 0.), vec2(150., 120.));
    let (a, edge) = button_spot(tall, Orientation::Vertical, true, 0);
    let (b, _) = button_spot(tall, Orientation::Vertical, false, 0);
    assert_eq!(edge, Edge::Right);
    assert_eq!(a.x - PLUS_HALF, tall.right() + PLUS_OUT);
    assert_eq!(a.y - PLUS_HALF, tall.top() + PLUS_IN);
    assert_eq!(b.y + PLUS_HALF, tall.bottom() - PLUS_IN);
    // A compact node too short for both: centred on its middle, IN above
    // OUT, their pills PLUS_GAP apart even past its top and bottom.
    let short = Rect::from_min_size(pos2(0., 0.), vec2(150., 14.));
    let (a, _) = button_spot(short, Orientation::Vertical, true, 0);
    let (b, _) = button_spot(short, Orientation::Vertical, false, 0);
    assert!(a.y < b.y);
    assert!(((a.y + b.y) / 2. - short.center().y).abs() < 1e-3);
    assert!((b.y - a.y - (2. * PLUS_HALF + PLUS_GAP)).abs() < 1e-3);
}

#[test]
fn ng115_hovering_an_expanded_node_shows_its_buttons_and_they_stay_reachable_zoomed_out() {
    let model = CanvasModel {
        boxes: vec![with_buttons("a", [0., 0., 150., 60.], Display::Expanded)],
        ..Default::default()
    };
    let st = style(Orientation::Horizontal);
    let geo = ScreenGeometry::new(&model, &st, &view(0.1));
    let r = geo.rect(&BoxId::new("a")).unwrap();
    let mut state = CanvasState::default();
    assert_eq!(
        state.next_fan(&geo, Some(r.center())),
        Fan::Box(BoxId::new("a"))
    );
    // Over the button, under the box: its fan stays up although the box's
    // own reach (56 units) is under 6 points on screen at this zoom.
    let (at, _) = button_spot(r, Orientation::Horizontal, true, 0);
    assert!(at.y - r.bottom() < PLUS_REACH);
    assert_eq!(state.next_fan(&geo, Some(at)), Fan::Box(BoxId::new("a")));
}

#[test]
fn ng115_the_buttons_pills_are_black_and_drawn_above_a_neighbouring_node() {
    // "b" sits right under "a", where a's buttons go.
    let mut below = node("b", [0., 64., 150., 60.], vec![]);
    below.look = fill_look();
    let model = CanvasModel {
        boxes: vec![
            with_buttons("a", [0., 0., 150., 60.], Display::Expanded),
            below,
        ],
        ..Default::default()
    };
    let shapes = painted(
        &model,
        &style(Orientation::Horizontal),
        &Fan::Box(BoxId::new("a")),
        1.,
    );
    let fills = rects_in(&shapes, Color32::from_gray(60));
    let last_box = fills.iter().map(|(i, _)| *i).max().unwrap();
    let pills = rects_in(&shapes, BLACK);
    assert_eq!(pills.len(), 2, "one pill per button: {pills:?}");
    for (i, pill) in pills {
        assert!(i > last_box, "above every node");
        assert!((pill.height() - 2. * PLUS_HALF).abs() < 1e-3);
    }
    let word = text_at(&shapes, "IN").expect("IN");
    assert!(text_at(&shapes, "OUT").is_some());
    assert!(word.min.y > 60., "under the node");
}

#[test]
fn ng115_a_frames_buttons_follow_the_flow_too() {
    let mut frame = node("f", [0., 0., 300., 200.], vec![]);
    frame.display = Display::Frame;
    frame.header_h = 20.;
    for (name, side) in [("in:+", Side::Output), ("out:+", Side::Input)] {
        frame.ports.push(Port {
            name: name.into(),
            side,
            label: Some("+".into()),
            button: true,
            ..Port::default()
        });
    }
    let model = CanvasModel {
        boxes: vec![frame],
        ..Default::default()
    };
    let st = style(Orientation::Vertical);
    let geo = ScreenGeometry::new(&model, &st, &view(0.5));
    let r = geo.rect(&BoxId::new("f")).unwrap();
    for d in geo.dots().iter().filter(|d| d.button) {
        assert_eq!(d.edge, Edge::Right, "{:?}", d.port);
        assert!((d.pos.x - r.right() - PLUS_OUT - PLUS_HALF).abs() < 1e-3);
    }
}

// -- NG-94 ---------------------------------------------------------------

#[test]
fn ng94_pills_that_fit_stay_and_pills_that_crowd_spread_from_their_middle() {
    let mut roomy = vec![(0., 18.), (30., 18.), (60., 18.)];
    spread(&mut roomy, 2.);
    assert_eq!(roomy, vec![(0., 18.), (30., 18.), (60., 18.)]);
    // Zoomed out: three dots 5 points apart spread to 20 apart, about the
    // same middle, in the same order.
    let mut tight = vec![(100., 18.), (105., 18.), (110., 18.)];
    spread(&mut tight, 2.);
    assert_eq!(tight, vec![(85., 18.), (105., 18.), (125., 18.)]);
    // Along a top edge: the mean of two widths plus 6.
    let mut wide = vec![(0., 40.), (10., 60.)];
    spread(&mut wide, 6.);
    assert_eq!(wide[1].0 - wide[0].0, 56.);
}

/// A compact box with four wired outputs on its right edge.
fn busy() -> CanvasModel {
    let names = ["position", "rotation", "scale", "world"];
    let mut src = node(
        "src",
        [0., 0., 120., 100.],
        names
            .iter()
            .map(|n| port(n, Side::Output, 0.))
            .collect::<Vec<_>>(),
    );
    src.display = Display::Compact;
    src.look = fill_look();
    let mut dst = node(
        "dst",
        [400., 0., 120., 100.],
        names.iter().map(|n| port(n, Side::Input, 0.)).collect(),
    );
    dst.display = Display::Compact;
    dst.look = fill_look();
    CanvasModel {
        wires: names
            .iter()
            .map(|n| wire(n, ("src", n), ("dst", n)))
            .collect(),
        boxes: vec![src, dst],
        ..Default::default()
    }
}

#[test]
fn ng94_port_names_sit_in_black_pills_the_same_size_at_any_zoom_and_never_overlap() {
    let model = busy();
    for zoom in [1., 0.3, 0.12] {
        let shapes = painted(
            &model,
            &style(Orientation::Horizontal),
            &Fan::Box(BoxId::new("src")),
            zoom,
        );
        let pills: Vec<Rect> = rects_in(&shapes, BLACK).into_iter().map(|p| p.1).collect();
        assert_eq!(pills.len(), 4, "one per port at {zoom}");
        for p in &pills {
            assert!((p.height() - PILL_H).abs() < 1e-3, "screen size at {zoom}");
        }
        for (i, a) in pills.iter().enumerate() {
            for b in &pills[i + 1..] {
                assert!(!a.intersects(*b), "{a:?} overlaps {b:?} at {zoom}");
            }
        }
        // Outputs: pills after their dots, away from the box.
        let r = view(zoom).rect_to_screen(Rect::from_min_size(Pos2::ZERO, vec2(120., 100.)));
        assert!(pills.iter().all(|p| p.left() > r.right()));
    }
}

#[test]
fn ng94_names_on_the_top_edge_spread_by_their_widths() {
    let mut model = busy();
    // Flowing down, the outputs face the bottom edge.
    model.boxes[1].rect = [0., 400., 120., 100.];
    for zoom in [1., 0.2] {
        let shapes = painted(
            &model,
            &style(Orientation::Vertical),
            &Fan::Box(BoxId::new("src")),
            zoom,
        );
        let mut pills: Vec<Rect> = rects_in(&shapes, BLACK).into_iter().map(|p| p.1).collect();
        pills.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(pills.len(), 4);
        for w in pills.windows(2) {
            assert!(w[1].left() - w[0].right() >= 6. - 1e-3, "{w:?} at {zoom}");
        }
    }
}

#[test]
fn ng94_a_pills_text_is_the_styles_pill_text() {
    let mut st = style(Orientation::Horizontal);
    st.paint.pill_text = Color32::from_rgb(9, 8, 7);
    let shapes = painted(&busy(), &st, &Fan::Box(BoxId::new("src")), 1.);
    let colour = shapes.iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == "position" => {
            Some(t.galley.job.sections[0].format.color)
        }
        _ => None,
    });
    assert_eq!(colour, Some(Color32::from_rgb(9, 8, 7)));
}
