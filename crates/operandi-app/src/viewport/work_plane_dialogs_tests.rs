//! Rotate, Offset and Edit Work Plane (WP-35..39).
use super::work_plane_dialogs::WorkPlaneChange::{self, Edit, Offset, Rotate};
use crate::form::Value;
use crate::tests::{box_app, draw};
use crate::window_layout::option_popovers::OptionPopover::WorkPlane;
use crate::*;
use operandi_core::workplane_edit::edit_values;

const SIZE: Vec2 = vec2(1400., 1000.);
/// WP-38b, the tilted plane the rules were measured from.
const TILTED: &str = "operandi.workPlane.edit 1.5 0.7 -2.2 25 40 -15";

fn key(a: &mut Operandi, ctx: &Context, key: Key) {
    for pressed in [true, false] {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(a, ctx, SIZE, vec![event]);
    }
}

/// Opens the dialog by its command and lets it settle.
fn open(a: &mut Operandi, ctx: &Context, change: WorkPlaneChange) {
    a.execute(change.command());
    assert!(a.work_plane_dialog.is_some(), "{}", a.status);
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

/// Types into the focused field, over its selected text.
fn type_in(a: &mut Operandi, ctx: &Context, text: &str) {
    draw(a, ctx, SIZE, vec![Event::Text(text.into())]);
}

/// WP-37, UIC-85: one Return takes the field's number and is OK.
fn accept(a: &mut Operandi, ctx: &Context) {
    key(a, ctx, Key::Enter);
    draw(a, ctx, SIZE, vec![]);
    assert!(a.work_plane_dialog.is_none(), "{}", a.status);
}

fn near(a: &Operandi, center: [f64; 3], degrees: [f64; 3]) {
    let (c, d) = edit_values(&a.editor.scene.workplane);
    assert!(c.abs_diff_eq(center.into(), 1e-3), "center {c}");
    assert!(d.abs_diff_eq(degrees.into(), 1e-3), "rotation {d}");
}

/// WP-38, WP-38a: the measured turns and moves, through the dialogs. Each
/// OK is one undo step (WP-37a) and leaves the plane fixed (WP-39).
#[test]
fn ok_turns_and_moves_the_plane_as_measured() {
    let center = [1.5, 0.7, -2.2];
    let rotation = [25., 40., -15.];
    let ctx = Context::default();
    for (change, axis, amount, center, rotation) in [
        (Rotate, 0, "90", center, [-43.969, 54.041, 48.268]),
        (Rotate, 0, "30", center, [1.081, 35.638, 3.751]),
        (Rotate, 1, "90", center, [25., -50., -15.]),
        (Rotate, 1, "30", center, [25., 10., -15.]),
        (Rotate, 2, "90", center, [-35.631, 31.330, -85.475]),
        (Rotate, 2, "30", center, [4.285, 45.876, -37.588]),
        (Offset, 0, "0.5", [1.905, 0.732, -2.491], rotation),
        (Offset, 1, "0.5", [1.617, 1.138, -1.989], rotation),
        (Offset, 2, "0.5", [1.769, 0.460, -1.853], rotation),
    ] {
        let mut a = box_app();
        a.execute(TILTED);
        let steps = a.editor.history.undo.len();
        open(&mut a, &ctx, change);
        let dialog = a.work_plane_dialog.as_mut().unwrap();
        dialog.form.values.set("axis", Value::Choice(axis));
        type_in(&mut a, &ctx, amount);
        near(&a, [1.5, 0.7, -2.2], [25., 40., -15.]);
        accept(&mut a, &ctx);
        near(&a, center, rotation);
        assert!(a.editor.scene.workplane.fixed);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
    }
}

/// WP-36, WP-36a/b: Y and 0 every time, with the number ready to type
/// over. WP-37: typing changes nothing before OK.
#[test]
fn rotate_starts_on_y_and_zero_every_time() {
    let mut a = box_app();
    let ctx = Context::default();
    a.execute(TILTED);
    for degrees in ["30", "0"] {
        let before = a.editor.scene.workplane.clone();
        open(&mut a, &ctx, Rotate);
        let values = &a.work_plane_dialog.as_ref().unwrap().form.values;
        assert_eq!((values.choice("axis"), values.number("angle")), (1, 0.));
        type_in(&mut a, &ctx, degrees);
        assert_eq!(a.editor.scene.workplane, before);
        accept(&mut a, &ctx);
    }
    near(&a, [1.5, 0.7, -2.2], [25., 10., -15.]);
}

/// WP-36, WP-39: Edit starts on the plane's numbers; OK with nothing
/// changed leaves an automatic plane automatic, and Escape changes nothing.
#[test]
fn edit_starts_on_the_planes_numbers() {
    let mut a = box_app();
    let ctx = Context::default();
    let steps = a.editor.history.undo.len();
    open(&mut a, &ctx, Edit);
    accept(&mut a, &ctx);
    assert!(!a.editor.scene.workplane.fixed);
    assert_eq!(a.editor.history.undo.len(), steps);

    // Nothing typed keeps every digit of a turned plane.
    a.execute(TILTED);
    a.execute("operandi.workPlane.rotate x 31.23456789");
    a.execute("operandi.workPlane.offset z 0.123456789");
    let turned = a.editor.scene.workplane.clone();
    open(&mut a, &ctx, Edit);
    accept(&mut a, &ctx);
    assert_eq!(a.editor.scene.workplane, turned);

    a.execute(TILTED);
    let before = a.editor.scene.workplane.clone();
    open(&mut a, &ctx, Edit);
    let shown = &a.work_plane_dialog.as_ref().unwrap().form.values;
    assert!((shown.number("cz") + 2.2).abs() < 1e-9);
    assert!((shown.number("ry") - 40.).abs() < 1e-9);
    type_in(&mut a, &ctx, "3");
    key(&mut a, &ctx, Key::Escape);
    assert!(a.work_plane_dialog.is_none());
    assert_eq!(a.editor.scene.workplane, before);

    open(&mut a, &ctx, Edit);
    type_in(&mut a, &ctx, "3");
    accept(&mut a, &ctx);
    near(&a, [3., 0.7, -2.2], [25., 40., -15.]);
}

/// WP-35a: an unpinned panel hides behind the dialog and comes back after
/// OK or Cancel, clicked or typed; a pinned one stays.
#[test]
fn the_panel_hides_behind_the_dialog_unless_pinned() {
    let shown = |ctx: &Context| {
        let id = egui::Id::new(WorkPlane.id());
        ctx.memory(|m| {
            m.areas()
                .is_visible(&egui::LayerId::new(egui::Order::Foreground, id))
        })
    };
    for (pinned, by_click) in [(false, false), (false, true), (true, false)] {
        let mut a = box_app();
        let ctx = Context::default();
        draw(&mut a, &ctx, SIZE, vec![]);
        a.open_option_popover(WorkPlane, Some(pos2(500., 60.)));
        let state = a.option_popovers.state(WorkPlane).unwrap();
        let state = crate::snapping::PopoverState { pinned, ..state };
        a.option_popovers.set_state(WorkPlane, Some(state));
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(shown(&ctx));
        open(&mut a, &ctx, Offset);
        assert_eq!(shown(&ctx), pinned);
        if by_click {
            // Outside the dialog: Cancel.
            let at = pos2(60., 900.);
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                let event = Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                draw(&mut a, &ctx, SIZE, vec![event]);
            }
        } else {
            key(&mut a, &ctx, Key::Escape);
        }
        assert!(a.work_plane_dialog.is_none());
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(shown(&ctx), "pinned {pinned}, click {by_click}");
    }
}
