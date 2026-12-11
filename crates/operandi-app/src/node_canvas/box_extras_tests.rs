//! A level's per-box extras (`show_with_box_extras`): drawn right after
//! their own box, so a box drawn later covers them (the Node View board's
//! value cells since step 3; the rig Schematic's detail lines and port
//! labels in step 4, decision D-B in docs/ONE_SCHEMATIC_HANDOFF.md).
use super::canvas::{BoxFrame, CanvasInput, show, show_with_box_extras};
use super::geometry_tests::node;
use super::gesture::CanvasState;
use super::gesture_tests::accepts;
use super::model::{BoxLook, CanvasModel};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::epaint::{ClippedShape, Shape};
use eframe::egui::{
    self, Align2, CentralPanel, Color32, Context, FontId, Frame, Pos2, Rect, Ui, pos2, vec2,
};

fn panel() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// Three boxes: `low` under `high` where they overlap, `apart` alone,
/// each with its own fill so its place in paint order can be found.
fn overlapping() -> CanvasModel {
    let mut m = CanvasModel {
        boxes: vec![
            node("low", [0., 0., 200., 100.], vec![]),
            node("high", [100., 50., 200., 100.], vec![]),
            node("apart", [500., 400., 100., 60.], vec![]),
        ],
        ..CanvasModel::default()
    };
    for (b, red) in m.boxes.iter_mut().zip([10, 20, 30]) {
        b.look = BoxLook {
            fill: Color32::from_rgb(red, 0, 0),
            ..BoxLook::default()
        };
    }
    m
}

type Extras<'a> = dyn FnMut(&mut Ui, BoxFrame) + 'a;

/// One frame of the canvas with `view`; `extras` is `None` for plain
/// `show`. The shapes, flattened, in paint order.
fn frame(model: &CanvasModel, view: &mut CanvasView, extras: Option<&mut Extras>) -> Vec<Shape> {
    let ctx = Context::default();
    let style = CanvasStyle::default();
    let mut state = CanvasState::default();
    let raw = egui::RawInput {
        screen_rect: Some(panel()),
        ..Default::default()
    };
    let mut extras = extras;
    let out = ctx.run(raw, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let input = CanvasInput {
                model,
                style: &style,
                nav: &SimpleNav,
                accepts: &accepts,
            };
            match extras.as_mut() {
                Some(f) => {
                    show_with_box_extras(ui, &mut state, view, &input, None, &mut **f);
                }
                None => {
                    show(ui, &mut state, view, &input);
                }
            }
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

/// Where in paint order the box filled with `fill` is.
fn fill_at(shapes: &[Shape], fill: Color32) -> usize {
    shapes
        .iter()
        .position(|s| matches!(s, Shape::Rect(r) if r.fill == fill))
        .expect("the box's fill")
}

/// Where in paint order the text `text` is.
fn text_at(shapes: &[Shape], text: &str) -> usize {
    shapes
        .iter()
        .position(|s| matches!(s, Shape::Text(t) if t.galley.text() == text))
        .expect(text)
}

/// A level that writes each box's id at its centre, with the painter the
/// canvas hands it.
fn label_each(_: &mut Ui, at: BoxFrame) {
    at.painter.text(
        at.rect.center(),
        Align2::CENTER_CENTER,
        format!("extra {}", at.canvas_box.id.0),
        FontId::proportional(12.),
        Color32::WHITE,
    );
}

#[test]
fn each_boxs_extras_are_drawn_between_it_and_the_next_box() {
    let m = overlapping();
    let shapes = frame(&m, &mut CanvasView::default(), Some(&mut label_each));
    let fills: Vec<usize> = m
        .boxes
        .iter()
        .map(|b| fill_at(&shapes, b.look.fill))
        .collect();
    let texts: Vec<usize> = ["low", "high", "apart"]
        .iter()
        .map(|id| text_at(&shapes, &format!("extra {id}")))
        .collect();
    assert!(
        fills[0] < texts[0] && texts[0] < fills[1],
        "{fills:?} {texts:?}"
    );
    assert!(
        fills[1] < texts[1] && texts[1] < fills[2],
        "{fills:?} {texts:?}"
    );
    assert!(fills[2] < texts[2], "{fills:?} {texts:?}");
}

#[test]
fn an_empty_hook_draws_exactly_what_show_draws() {
    let m = overlapping();
    let plain = frame(&m, &mut CanvasView::default(), None);
    let hooked = frame(&m, &mut CanvasView::default(), Some(&mut |_, _| {}));
    assert_eq!(plain, hooked);
}

#[test]
fn hidden_boxes_get_no_extras() {
    let mut m = overlapping();
    m.boxes[1].hidden = true;
    let mut seen = vec![];
    frame(
        &m,
        &mut CanvasView::default(),
        Some(&mut |_: &mut Ui, at: BoxFrame| seen.push(at.canvas_box.id.0.clone())),
    );
    assert_eq!(seen, ["low", "apart"]);
}

#[test]
fn the_hook_sees_each_box_on_screen_the_panel_and_the_zoom() {
    let m = overlapping();
    let mut view = CanvasView {
        zoom: 2.,
        ..CanvasView::default()
    };
    let mut seen = vec![];
    frame(
        &m,
        &mut view,
        Some(&mut |_: &mut Ui, at: BoxFrame| {
            seen.push((at.rect, at.panel, at.transform.zoom));
        }),
    );
    assert_eq!(seen.len(), 3);
    let t = view.transform(panel(), CanvasStyle::default().anchor);
    let high = Rect::from_min_max(t.to_screen(pos2(100., 50.)), t.to_screen(pos2(300., 150.)));
    assert_eq!(seen[1].0, high);
    assert!(seen.iter().all(|(_, p, z)| *p == panel() && *z == 2.));
}
