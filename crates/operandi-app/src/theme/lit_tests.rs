//! UIC-23: lit buttons are the accent thinned over the button colour, with
//! a solid accent rim and a label that can be read at any transparency.
use super::super::presets::Preset;
use super::super::{install, refresh, set_overrides};
use super::*;

/// The shapes one drawn frame of `add` leaves, flattened.
fn drawn(ctx: &Context, mut add: impl FnMut(&mut Ui)) -> Vec<Shape> {
    fn flatten(shape: Shape, out: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(all) => all.into_iter().for_each(|s| flatten(s, out)),
            s => out.push(s),
        }
    }
    let output = ctx.run(RawInput::default(), |ctx| {
        refresh(ctx);
        CentralPanel::default().show(ctx, |ui| add(ui));
    });
    let mut out = vec![];
    for s in output.shapes {
        flatten(s.shape, &mut out);
    }
    out
}
fn has_rect(shapes: &[Shape], fits: impl Fn(&epaint::RectShape) -> bool) -> bool {
    shapes
        .iter()
        .any(|s| matches!(s, Shape::Rect(r) if fits(r)))
}

#[test]
fn a_quarter_see_through_by_default_and_solid_at_zero() {
    assert_eq!(transparency(), 25);
    assert_ne!(fill(), orange());
    assert_eq!(fill().a(), 255, "opaque over any panel");
    set_transparency(0);
    assert_eq!((fill(), ink()), (orange(), on_orange()));
    assert_eq!(toolbox_fill(), chrome::active());
    set_transparency(255);
    assert_eq!(transparency(), MAX_TRANSPARENCY);
    assert_ne!(fill(), control(), "still tells on from off");
}

#[test]
fn labels_stay_readable_in_every_built_in_scheme_at_any_transparency() {
    for preset in Preset::ALL {
        set_overrides(&preset.colors().collect());
        for percent in 1..=MAX_TRANSPARENCY {
            set_transparency(percent);
            for (ink, fill) in [(ink(), fill()), (toolbox_ink(), toolbox_fill())] {
                let c = contrast(ink, fill);
                assert!(c >= READABLE, "{} at {percent}%: {c:.2}", preset.name());
            }
            assert_eq!(rim().color, orange());
            assert_eq!(toolbox_rim().color, chrome::active());
        }
    }
    set_overrides(&Default::default());
}

#[test]
fn a_lit_button_has_the_fill_and_the_solid_rim_and_an_unlit_one_neither() {
    let ctx = Context::default();
    install(&ctx);
    for percent in [0, 25, 90] {
        // The style follows a change on the next frame, with no restart.
        set_transparency(percent);
        for on in [true, false] {
            let shapes = drawn(&ctx, |ui| {
                ui.add(button(Button::new("Snap"), on));
            });
            let lit = has_rect(&shapes, |r| r.fill == fill() && r.stroke == rim());
            assert_eq!(lit, on, "{percent}%");
            let ink_drawn = shapes
                .iter()
                .any(|s| matches!(s, Shape::Text(t) if t.fallback_color == ink()));
            assert_eq!(ink_drawn, on, "{percent}%");
        }
    }
}

#[test]
fn lit_neighbours_that_touch_each_keep_a_whole_rim() {
    let ctx = Context::default();
    install(&ctx);
    let cells = [0., 22.].map(|x| Rect::from_min_size(pos2(x, 0.), vec2(22., 22.)));
    let shapes = drawn(&ctx, |ui| {
        for cell in cells {
            ui.painter().rect_filled(cell, 2., fill());
            paint_rim(ui, cell, 2.);
        }
    });
    for cell in cells {
        assert!(has_rect(&shapes, |r| r.rect == cell
            && r.stroke == rim()
            && r.stroke_kind == StrokeKind::Inside));
    }
}
