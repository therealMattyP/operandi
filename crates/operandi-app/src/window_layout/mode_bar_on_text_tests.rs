//! UIC-01 / UIC-23 on the mode bar (Jason, 2026-12-21): a lit button
//! carries the on-accent text colour (black by default), an unlit one the
//! normal text colour; Falloff and Drop Action light up while set, Preview while its window is open. The
//! Symmetry button toggles on a click and shows "Options" with Option held,
//! like Mesh Constraint.
use crate::tests::{draw, draw_held, pointer};
use crate::*;
use operandi_core::{DropAction, LinearFalloff};

// Wide enough that Preview, the last centred part, isn't in the » menu
// (the Mac's fonts make the row wider than the cloud's).
const SIZE: Vec2 = vec2(2600., 900.);

/// The colour of the first drawn text that starts with `needle`: its own
/// colour, or the widget's fallback where the text left it open.
fn text_colour(output: &FullOutput, needle: &str) -> Option<Color32> {
    fn find(s: &egui::Shape, needle: &str) -> Option<Color32> {
        match s {
            egui::Shape::Text(t) if t.galley.text().starts_with(needle) => {
                let own = t.galley.job.sections.first()?.format.color;
                Some(
                    t.override_text_color
                        .unwrap_or(if own == Color32::PLACEHOLDER {
                            t.fallback_color
                        } else {
                            own
                        }),
                )
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, needle)),
            _ => None,
        }
    }
    output.shapes.iter().find_map(|s| find(&s.shape, needle))
}

fn launched() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let a = crate::layouts_tests::launch(&root, &ctx);
    (a, ctx)
}

fn settle(a: &mut Operandi, ctx: &Context) -> FullOutput {
    draw(a, ctx, SIZE, vec![]);
    draw(a, ctx, SIZE, vec![])
}

#[test]
fn lit_mode_bar_buttons_take_the_on_accent_text_colour() {
    let (mut a, ctx) = launched();
    let off = settle(&mut a, &ctx);
    assert_eq!(text_colour(&off, "Falloff"), Some(theme::text()));
    assert_eq!(text_colour(&off, "Drop Action"), Some(theme::text()));
    assert_eq!(text_colour(&off, "Preview"), Some(theme::text()));

    a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff::default(),
    ))));
    a.drop_action.action = DropAction::Parent;
    a.preview.open = true;
    let on = settle(&mut a, &ctx);
    assert_eq!(text_colour(&on, "Linear"), Some(theme::on_orange()));
    assert_eq!(text_colour(&on, "Drop Action"), Some(theme::on_orange()));
    assert_eq!(text_colour(&on, "Preview"), Some(theme::on_orange()));
}

/// The centre of the first drawn text that starts with `needle`.
fn text_at(output: &FullOutput, needle: &str) -> Option<Pos2> {
    fn find(s: &egui::Shape, needle: &str) -> Option<Pos2> {
        match s {
            egui::Shape::Text(t) if t.galley.text().starts_with(needle) => {
                Some(t.visual_bounding_rect().center())
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, needle)),
            _ => None,
        }
    }
    output.shapes.iter().find_map(|s| find(&s.shape, needle))
}

fn click_held(a: &mut Operandi, ctx: &Context, at: Pos2, mods: Modifiers) -> FullOutput {
    draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], mods);
    draw_held(a, ctx, SIZE, vec![pointer(at, true, mods)], mods);
    draw_held(a, ctx, SIZE, vec![pointer(at, false, mods)], mods);
    draw_held(a, ctx, SIZE, vec![], mods)
}

#[test]
fn symmetry_click_toggles_and_option_click_opens_the_options() {
    let (mut a, ctx) = launched();
    let out = settle(&mut a, &ctx);
    let button = text_at(&out, "Symmetry: Off").expect("Symmetry button");

    // A plain click turns it on (X the first time) and back off, no menu.
    let out = click_held(&mut a, &ctx, button, Modifiers::NONE);
    assert_eq!(a.editor.symmetry.axis, Some(0));
    assert!(text_at(&out, "Toggle Symmetry").is_none());
    assert_eq!(text_colour(&out, "Symmetry: X"), Some(theme::on_orange()));
    click_held(&mut a, &ctx, button, Modifiers::NONE);
    assert_eq!(a.editor.symmetry.axis, None);

    // Option held: the button reads "Options"; a click opens the options
    // and leaves Symmetry as it was.
    let out = draw_held(&mut a, &ctx, SIZE, vec![], Modifiers::ALT);
    assert!(text_at(&out, "Symmetry: Off").is_none());
    let options = text_at(&out, "Options").expect("Options label");
    let out = click_held(&mut a, &ctx, options, Modifiers::ALT);
    assert_eq!(a.editor.symmetry.axis, None);
    assert!(text_at(&out, "Toggle Symmetry").is_some(), "options open");
}
