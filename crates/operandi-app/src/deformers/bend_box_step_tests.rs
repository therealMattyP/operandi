//! The DForm step picked in the Mesh Stack has the tool's handles.
use super::deform_tab_tests::{deform_tab, drag, screen};
use crate::viewport::bend_box_home::{BendHome, ShownBend};
use crate::viewport::bend_box_view::BoxPart;
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_bend_box::BEND_BOX_ID;

/// The front view with a DForm step picked on a 2 m box.
fn picked(ctx: &Context) -> Operandi {
    let mut a = deform_tab(ctx);
    a.run(Command::MeshOpCreate(BEND_BOX_ID.into()));
    assert!(a.shown_bend().is_some(), "{}", a.status);
    a
}
fn bend(a: &Operandi) -> ShownBend {
    a.shown_bend().unwrap()
}
fn op(a: &Operandi) -> OpRef {
    match bend(a).home {
        BendHome::Step { op, .. } => op,
        BendHome::Tool => panic!("no step"),
    }
}
fn undo_steps(a: &Operandi) -> usize {
    a.editor.history.undo.len()
}

#[test]
fn the_ball_and_the_rings_change_the_step_in_one_undo_step() {
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let r = a.viewport_rect;
    let steps = undo_steps(&a);
    let ball = screen(&a, a.bend_box_ball(&bend(&a), r).unwrap());
    assert_eq!(a.bend_box_hit(ball, r), Some(BoxPart::Strength));
    drag(&mut a, &ctx, ball, vec2(60., 0.));
    assert!(bend(&a).options.strength > 5., "{}", a.status);
    assert_eq!(undo_steps(&a), steps + 1);
    // The step stays picked, and one Undo takes the whole drag back.
    a.run(Command::Undo);
    assert_eq!(bend(&a).options.strength, 0.);
    // A ring's green square.
    let square = a.bend_size_square(&bend(&a), 1, r).unwrap();
    let from = screen(&a, square);
    let out = (from - screen(&a, bend(&a).ring_middle(1))).normalized();
    drag(&mut a, &ctx, from, out * 40.);
    assert!(bend(&a).options.rings.list[1].size > 1.1);
}

#[test]
fn the_handles_sit_on_a_moved_and_sized_mesh() {
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let item = op(&a).item;
    let was = bend(&a).in_view(bend(&a).options.area.end(true));
    let i = a.editor.scene.item_mut(item).unwrap();
    i.transform.translation += DVec3::X * 0.5;
    i.transform.scale *= 0.5;
    let now = bend(&a);
    let top = now.in_view(now.options.area.end(true));
    assert!((top.x - was.x - 0.5).abs() < 1e-9 && (now.scale() - 0.5).abs() < 1e-9);
    // The end ring's red square follows the pointer in the view.
    let r = a.viewport_rect;
    let from = screen(&a, now.ring_middle(1));
    assert_eq!(a.bend_box_hit(from, r), Some(BoxPart::Middle(1)));
    let to = from - vec2(0., 50.);
    drag(&mut a, &ctx, from, to - from);
    let middle = screen(&a, bend(&a).ring_middle(1));
    assert!(middle.distance(to) < 1.5, "{middle:?} {to:?}");
}

#[test]
fn ctrl_steps_a_ring_of_the_step_by_five_percent() {
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let mut b = bend(&a);
    b.options.add_ring(0.32).unwrap();
    assert!(a.set_bend(b.home, b.options));
    // On a sized mesh too: the steps are the box's, not the scene's.
    let item = op(&a).item;
    a.editor.scene.item_mut(item).unwrap().transform.scale *= 0.5;
    let b = bend(&a);
    let length = screen(&a, b.ring_middle(2)) - screen(&a, b.ring_middle(0));
    super::bend_box_tests::ctrl_drag_middle(&mut a, 1, length * 0.24);
    let slid = bend(&a).options.rings.list[1].at;
    assert!((slid - 0.55).abs() < 1e-9, "{slid}");
}

#[test]
fn off_the_handles_the_steps_own_drags_work() {
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let empty = a.viewport_rect.min + vec2(30., 60.);
    assert_eq!(a.bend_box_hit(empty, a.viewport_rect), None);
    drag(&mut a, &ctx, empty, vec2(80., 0.));
    assert!(bend(&a).options.strength.abs() > 1., "{}", a.status);
    // No handles without a picked step.
    a.run(Command::MeshOpSelect(None));
    assert!(a.shown_bend().is_none());
}

#[test]
fn a_ring_row_hauls_and_keys_its_own_ring() {
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let op = op(&a);
    let mut o = bend(&a).options;
    o.rings.add(0.5).unwrap();
    assert!(a.set_bend(bend(&a).home, o));
    let f = a.op_haul_field(op, "ringTurn").unwrap();
    assert!(f.greyed.is_none() && f.value == 0.);
    a.op_haul_set(op, 7, &[("ringTurn".into(), 90.)]).unwrap();
    assert!((bend(&a).options.rings.picked().turn - 90.).abs() < 1e-9);
    a.op_haul_set(op, 9, &[("ringBend".into(), 250.)]).unwrap();
    assert!((bend(&a).options.rings.picked().bend - 2.5).abs() < 1e-9);
    // An end ring has no turn; its row says so.
    a.op_haul_set(op, 8, &[("ringCurrent".into(), 0.)]).unwrap();
    assert!(a.op_haul_field(op, "ringTurn").unwrap().greyed.is_some());
    assert!(a.op_row_light(op.item, op.op, "ringTwist").is_some());
}

/// Middle and right drags do the rings as with the tool, one undo step each.
#[test]
fn the_middle_and_right_buttons_do_the_rings() {
    use crate::tools::haul_tests::haul;
    let ctx = Context::default();
    let mut a = picked(&ctx);
    let mut o = bend(&a).options;
    o.set_ring_count(3).unwrap();
    assert!(a.set_bend(bend(&a).home, o));
    let empty = a.viewport_rect.min + vec2(30., 60.);
    let mut go = |button, by: Vec2| {
        let steps = undo_steps(&a);
        haul(&mut a, &ctx, button, empty, empty + by, Modifiers::NONE);
        assert_eq!(undo_steps(&a), steps + 1, "{}", a.status);
        bend(&a).options.rings
    };
    let (middle, right) = (PointerButton::Middle, PointerButton::Secondary);
    let rings = go(middle, vec2(-300., 0.));
    assert_eq!(rings.current, 0);
    let rings = go(middle, vec2(0., -40.));
    assert!(rings.list[0].falloff > 0.1 && rings.list[0].bend == 1.);
    let rings = go(middle, vec2(30., 0.));
    assert_eq!(rings.current, 1);
    let rings = go(middle, vec2(0., -40.));
    assert!(rings.list[1].bend > 1.1 && rings.list[1].falloff == 0.);
    let rings = go(right, vec2(60., 0.));
    assert!(rings.list[1].twist > 1.);
    let rings = go(right, vec2(0., -40.));
    assert!(rings.list[1].size > 1.1);
}
