//! Drags in the view that change the picked Mesh Stack operation's numbers
//! (GitHub #26, #2914; MSH-01..26): no tool on, by button and direction.
use crate::tests::draw;
use crate::*;
use operandi_core::haul::{self, feel};

const SIZE: Vec2 = vec2(1440., 900.);

fn press(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Secondary,
    }
}

fn right_drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![press(from, true)]);
    for k in 1..=8 {
        let at = from + (to - from) * (k as f32 / 8.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, vec![press(to, false)]);
}

fn app(ctx: &Context, op_type: &str) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate(op_type.into()));
    for _ in 0..2 {
        draw(&mut a, ctx, SIZE, vec![]);
    }
    a
}

fn value(a: &Operandi, key: &str) -> Option<u64> {
    a.selected_primitive_op()?.1.get(key)?.as_u64()
}

/// Off the handles: a corner of the view, away from the shape's centre.
fn away(a: &Operandi) -> Pos2 {
    a.viewport_rect.center() + vec2(300., 220.)
}

/// Value `key` of the picked op, a deformer's from its effector, in the
/// unit its row shows.
fn shown(a: &Operandi, key: &str) -> f64 {
    let op = a.picked_mesh_op().expect("an op is picked");
    a.op_haul_field(op, key).expect(key).value
}

fn drag_with(a: &mut Operandi, ctx: &Context, button: PointerButton, from: Pos2, by: Vec2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![press(from, true)]);
    for k in 1..=8 {
        let at = from + by * (k as f32 / 8.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, vec![press(from + by, false)]);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    drag_with(a, ctx, PointerButton::Primary, at, Vec2::ZERO);
}

fn tap(a: &mut Operandi, ctx: &Context, key: Key) {
    for pressed in [true, false] {
        draw(
            a,
            ctx,
            SIZE,
            vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
    }
}

/// MSH-10, 12, 18: every assignment in the table changes exactly its own
/// numbers in the view, in one undo step.
#[test]
fn every_assignment_changes_its_numbers_and_only_those() {
    let ctx = Context::default();
    let px = feel::WHOLE_STEP_PX;
    let mut greyed = Vec::new();
    // Picking another DForm ring shows that one's numbers: it has its own
    // test (bend_box_step_tests.rs).
    let own_test = operandi_core::meshop_bend_box::BEND_BOX_ID;
    for row in (haul::meshop_table().iter()).filter(|row| row.tool != own_test) {
        for slot in haul::overrides::SLOTS {
            if row.pair(slot.button).get(slot.axis).is_empty() {
                continue;
            }
            let mut a = app(&ctx, &row.tool);
            let what = format!("{} {slot:?}", row.tool);
            let op = a.picked_mesh_op().expect(&what);
            // Less the ones another row stands in for (Spiral's Spacing).
            let keys = a.op_haul_targets(op, slot);
            let (button, by) = (
                match slot.button {
                    haul::Button::Left => PointerButton::Primary,
                    haul::Button::Middle => PointerButton::Middle,
                    haul::Button::Right => PointerButton::Secondary,
                },
                match slot.axis {
                    haul::Axis::Sideways => vec2(2. * px + 3., 3.),
                    haul::Axis::Up => vec2(3., -(2. * px + 3.)),
                },
            );
            if a.op_haul_field(op, &keys[0]).unwrap().greyed.is_some() {
                greyed.push(format!("{what}: {}", keys[0]));
                continue;
            }
            let all: Vec<String> = haul::overrides::SLOTS
                .iter()
                .flat_map(|s| row.pair(s.button).get(s.axis).to_vec())
                .collect();
            let before: Vec<f64> = all.iter().map(|k| shown(&a, k)).collect();
            let history = a.editor.history.undo.len();
            let from = away(&a);
            drag_with(&mut a, &ctx, button, from, by);
            for (key, was) in all.iter().zip(&before) {
                let now = shown(&a, key);
                if keys.contains(key) {
                    assert!(now > *was, "{what}: {key} {was} to {now}, {}", a.status);
                } else {
                    assert_eq!(now, *was, "{what}: {key}, {}", a.status);
                }
            }
            assert_eq!(a.editor.history.undo.len(), history + 1, "{what}: one step");
            a.run(Command::Undo);
            for (key, was) in all.iter().zip(&before) {
                assert_eq!(shown(&a, key), *was, "{what}: undo {key}");
            }
        }
    }
    // Bend's Radius counts only without Use Length.
    assert_eq!(greyed.len(), 1, "{greyed:?}");
    assert!(greyed[0].starts_with("deform.bend.item") && greyed[0].ends_with("radius"));
}

/// MSH-13, 14: a direction with nothing on it changes nothing.
#[test]
fn a_direction_without_a_number_changes_nothing() {
    let ctx = Context::default();
    let mut a = app(&ctx, "prim.cube.item");
    let from = away(&a);
    let before = a.editor.scene.items[0].mesh_stack.clone();
    drag_with(&mut a, &ctx, PointerButton::Primary, from, vec2(10., -90.));
    assert_eq!(a.editor.scene.items[0].mesh_stack, before, "{}", a.status);
    assert!(a.value_strip_keys().is_empty());
}

/// MSH-15: the strip shows the numbers the drag changes, a deformer's too.
#[test]
fn the_value_strip_shows_the_dragged_numbers() {
    let ctx = Context::default();
    let mut a = app(&ctx, "prim.cube.item");
    let from = away(&a);
    drag_with(&mut a, &ctx, PointerButton::Primary, from, vec2(60., 0.));
    assert_eq!(a.value_strip_labels(), ["Size X", "Size Y", "Size Z"]);
    let mut a = app(&ctx, "deform.bend.item");
    let from = away(&a);
    drag_with(&mut a, &ctx, PointerButton::Primary, from, vec2(60., 0.));
    assert_eq!(a.value_strip_keys(), ["angle"], "{}", a.status);
}

/// MSH-17, 20: a click selects nothing until Q or Esc, which keep the op;
/// then a press on empty space only lets go of the op.
#[test]
fn clicks_select_nothing_until_q_or_escape() {
    let ctx = Context::default();
    // With assignments and without.
    for op in ["prim.cube.item", "subdivide.tool.item"] {
        for key in [Key::Q, Key::Escape] {
            let mut a = app(&ctx, op);
            let row = a.editor.meshop_row;
            assert!(row.is_some_and(|r| r.op.is_some()));
            let picked = a.editor.scene.selected_items();
            let empty = away(&a);
            click(&mut a, &ctx, empty);
            assert_eq!(a.editor.scene.selected_items(), picked, "{op}");
            assert_eq!(a.editor.meshop_row, row, "{op}");
            tap(&mut a, &ctx, key);
            assert_eq!(a.editor.meshop_row, row, "{op}: {key:?} keeps it");
            assert_eq!(a.editor.scene.selected_items(), picked);
            assert!(a.picked_mesh_op().is_some() && a.dragged_mesh_op().is_none());
            let stack = a.editor.scene.items[0].mesh_stack.clone();
            drag_with(&mut a, &ctx, PointerButton::Primary, empty, vec2(60., 0.));
            assert_eq!(a.editor.scene.items[0].mesh_stack, stack);
            assert_eq!(a.editor.meshop_row, None, "{op}: only the op goes");
            assert_eq!(a.editor.scene.selected_items(), picked);
            // Picked again, it takes drags again.
            a.run(Command::MeshOpSelect(row));
            draw(&mut a, &ctx, SIZE, vec![]);
            assert!(a.dragged_mesh_op().is_some());
        }
    }
}

/// MSH-16: a handle wins over the assignments.
#[test]
fn a_handle_still_wins() {
    let ctx = Context::default();
    let mut a = app(&ctx, "prim.cube.item");
    let r = a.viewport_rect;
    let handles = a.meshop_handles(r);
    let (p, _) = handles
        .iter()
        .find(|h| h.1 == crate::viewport::meshop_handles::OpHandle::Size(1))
        .unwrap();
    let at = a.camera.project(*p, r).unwrap().0;
    drag_with(&mut a, &ctx, PointerButton::Primary, at, vec2(0., -40.));
    assert!(shown(&a, "sizeY") > 1.);
    assert_eq!((shown(&a, "sizeX"), shown(&a, "sizeZ")), (1., 1.));
}

/// UIC-326: a number's own assignment replaces the table's, and gives an
/// operation without any a drag.
#[test]
fn a_numbers_own_assignment_wins() {
    let ctx = Context::default();
    let mut a = app(&ctx, "prim.teapot.item");
    let op = a.picked_mesh_op().unwrap();
    let from = away(&a);
    drag_with(&mut a, &ctx, PointerButton::Primary, from, vec2(60., 0.));
    assert_eq!(shown(&a, "size"), 1.);
    a.execute(&format!(
        "operandi.channel.haulAssign channels:{}:op{}.size button:left axis:sideways",
        op.item, op.op
    ));
    drag_with(&mut a, &ctx, PointerButton::Primary, from, vec2(60., 0.));
    assert!(shown(&a, "size") > 1., "{}", a.status);
}

/// MSH-11: the row of a number with an assignment shows it.
#[test]
fn rows_show_the_starting_assignment() {
    use crate::anim::channels_list_haul::CellMark;
    let ctx = Context::default();
    let mark = |a: &Operandi, item: u64, name: String| {
        let key = operandi_core::animation::ChannelKey::new(item, &name);
        a.row_haul(&[key], false).unwrap().mark
    };
    let slot = |button, axis| CellMark::One(haul::Slot { button, axis });
    let a = app(&ctx, "poly.bevel.item");
    let op = a.picked_mesh_op().unwrap();
    assert_eq!(
        mark(&a, op.item, format!("op{}.shift", op.op)),
        slot(haul::Button::Left, haul::Axis::Up)
    );
    assert_eq!(
        mark(&a, op.item, format!("op{}.srand", op.op)),
        CellMark::Empty
    );
    let a = app(&ctx, "deform.bend.item");
    let fx = a.picked_step_effector().unwrap();
    assert_eq!(
        mark(&a, fx, "effector.length".into()),
        slot(haul::Button::Middle, haul::Axis::Sideways)
    );
}

#[test]
fn counts_stop_at_the_ops_own_minimum() {
    let ctx = Context::default();
    let mut a = app(&ctx, "prim.cylinder.item");
    let from = away(&a);
    // Far to the left: Sides goes down, never below what the op takes.
    right_drag(&mut a, &ctx, from, from - vec2(600., 0.));
    let sides = value(&a, "sides").unwrap();
    assert!((1..24).contains(&sides), "{sides}: {}", a.status);
    assert!(a.editor.scene.items[0].mesh_stack.is_some());
}

#[test]
fn a_live_tool_or_another_op_keeps_right_drag() {
    let ctx = Context::default();
    // A tool on: the op's row doesn't claim the drag.
    let mut a = app(&ctx, "prim.cylinder.item");
    a.activate(Tool::Box);
    let before = a.editor.scene.items[0].mesh_stack.clone();
    let from = away(&a);
    right_drag(&mut a, &ctx, from, from + vec2(60., 0.));
    assert_eq!(a.editor.scene.items[0].mesh_stack, before);
    // An op with no assignments (Triangulate) leaves right-drag to the view.
    let b = app(&ctx, "pmodel.triangulate.item");
    assert!(b.haul_owner(haul::Button::Right).is_none());
}
