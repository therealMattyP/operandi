//! Zero on an item's transform (#1074, ITS-41). Acceptance criteria:
//!
//! 1. The value goes into a "<Kind> Zero" entry directly above the item's
//!    own row, which reads 0 (100% for scale); nothing moves.
//! 2. With a pivot, the entries sit inside the pivot's rows (measured) and
//!    the pivot keeps its values.
//! 3. A leaning item doesn't move either.
//! 4. One undo step for the selection; undo and redo agree.
//! 5. Locked items are skipped; with only locked items it is refused.
//! 6. A second Zero adds to the first one's entry; a part at its default
//!    gets none; names are used once in the scene (measured).
//! 7. A keyed part loses its keys and stays where it is at the current time,
//!    with every Auto Key setting (measured; ours with Auto Key off).
//! 8. The item can still be placed, and its pivot turned, afterwards.
use glam::{DMat4, DVec3};
use operandi_core::animation::AutoKey;
use operandi_core::rig::PivotRow as P;
use operandi_core::transform_stack::StackKind::{Position, Rotation, Scale};
use operandi_core::transform_stack::{StackKind, StackSlot};
use operandi_core::*;

const EXACT: f64 = 1e-9;

fn line(e: &mut Editor, text: &str) {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .unwrap_or_else(|why| panic!("{text}: {why}"));
}

/// A selected item off its default in every part, in Items mode.
fn posed() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    item.transform.translation = DVec3::new(1., 2., 3.);
    item.transform.rotation = DVec3::new(0.3, -0.7, 1.1);
    item.transform.scale = DVec3::new(2., 0.5, 1.5);
    let id = item.id;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    (e, id)
}

fn world(e: &Editor, id: u64) -> DMat4 {
    e.scene.world_matrix(id).unwrap()
}

/// The rows, an added one as its kind.
#[derive(Debug, PartialEq)]
enum Row {
    Own(StackKind),
    Zero(StackKind),
    Pivot(P),
}

fn rows(e: &Editor, id: u64) -> Vec<Row> {
    let stack = e.scene.item(id).unwrap().transform_stack.as_ref().unwrap();
    let row = |slot: &StackSlot| match slot {
        StackSlot::Primary(kind) => Row::Own(*kind),
        StackSlot::Pivot(row) => Row::Pivot(*row),
        StackSlot::Extra(entry) => {
            assert_eq!(entry.name, format!("{} Zero", entry.kind.label()));
            Row::Zero(entry.kind)
        }
    };
    stack.slots.iter().map(row).collect()
}

fn turn_pivot(e: &mut Editor, x: f64, y: f64) {
    e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
    line(
        e,
        &format!("operandi.transform.setRotation mode:world x:{x} y:{y} z:0"),
    );
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
}

#[test]
fn zero_moves_the_value_into_an_entry_above_and_nothing_moves() {
    use Row::{Own, Zero};
    let (mut e, id) = posed();
    let (before, start) = (world(&e, id), e.scene.clone());
    line(&mut e, "operandi.transform.zero rotation");
    assert_eq!(
        rows(&e, id),
        [Own(Position), Zero(Rotation), Own(Rotation), Own(Scale)]
    );
    assert_eq!(e.scene.item(id).unwrap().transform.rotation, DVec3::ZERO);
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
    assert_eq!(e.history.undo.last().unwrap().label, "Zero Rotation");
    line(&mut e, "operandi.transform.zero");
    assert_eq!(
        rows(&e, id),
        [
            Zero(Position),
            Own(Position),
            Zero(Rotation),
            Own(Rotation),
            Zero(Scale),
            Own(Scale)
        ]
    );
    let t = &e.scene.item(id).unwrap().transform;
    assert_eq!((t.translation, t.scale), (DVec3::ZERO, DVec3::ONE));
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
    let done = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, start);
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, done);
}

#[test]
fn with_a_pivot_the_entries_go_inside_its_rows() {
    use Row::{Own, Pivot, Zero};
    let (mut e, id) = posed();
    e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
    line(
        &mut e,
        "operandi.transform.setPosition mode:world x:2 y:2 z:3",
    );
    turn_pivot(&mut e, 0.5, 0.);
    let (before, pivot) = (world(&e, id), e.scene.pivot_of(id));
    line(&mut e, "operandi.transform.zero");
    assert_eq!(
        rows(&e, id),
        [
            Pivot(P::PositionCompensation),
            Pivot(P::Position),
            Zero(Position),
            Own(Position),
            Pivot(P::RotationCompensation),
            Pivot(P::Rotation),
            Zero(Rotation),
            Own(Rotation),
            Pivot(P::RotationInverse),
            Zero(Scale),
            Own(Scale),
            Pivot(P::PositionInverse),
        ]
    );
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
    assert_eq!(e.scene.pivot_of(id), pivot);
    // The pivot still turns without moving the item.
    turn_pivot(&mut e, 0.2, 0.9);
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
}

fn entries(e: &Editor, id: u64) -> Vec<(String, DVec3)> {
    let stack = e.scene.item(id).unwrap().transform_stack.as_ref();
    let slots = stack.map(|s| s.slots.clone()).unwrap_or_default();
    let entry = |slot| match slot {
        StackSlot::Extra(x) => Some((x.name, x.value)),
        _ => None,
    };
    slots.into_iter().filter_map(entry).collect()
}

#[test]
fn a_second_zero_adds_to_the_first() {
    let radians = |v: DVec3| v.map(f64::to_radians);
    let (mut e, id) = posed();
    let set = |e: &mut Editor, turn: DVec3| {
        let t = &mut e.scene.item_mut(id).unwrap().transform;
        t.set_rotation_order(RotationOrder::Zxy);
        t.rotation = radians(turn);
        t.translation = DVec3::X;
        t.scale = DVec3::splat(2.);
    };
    set(&mut e, DVec3::new(30., 20., 0.));
    line(&mut e, "operandi.transform.zero");
    set(&mut e, DVec3::new(15., 40., 10.));
    let before = world(&e, id);
    line(&mut e, "operandi.transform.zero");
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
    let entries = entries(&e, id);
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert!(entries[0].1.abs_diff_eq(DVec3::X * 2., EXACT));
    let turn = entries[1].1.map(f64::to_degrees);
    let measured = DVec3::new(36.45, 70.52, 33.55);
    assert!(turn.abs_diff_eq(measured, 0.01), "{turn}");
    assert!(entries[2].1.abs_diff_eq(DVec3::splat(4.), EXACT));
}

#[test]
fn a_part_at_its_default_gets_no_entry_and_names_are_used_once() {
    let (mut e, first) = posed();
    e.scene.item_mut(first).unwrap().transform = Transform {
        translation: DVec3::X,
        ..Default::default()
    };
    line(&mut e, "operandi.transform.zero");
    assert_eq!(entries(&e, first), [("Position Zero".into(), DVec3::X)]);
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    let steps = e.history.undo.len();
    line(&mut e, "operandi.transform.zero");
    assert_eq!(e.history.undo.len(), steps, "nothing to zero, no step");
    e.scene.item_mut(second).unwrap().transform.translation = DVec3::Y;
    line(&mut e, "operandi.transform.zero translation");
    assert_eq!(
        entries(&e, second),
        [("Position Zero (2)".into(), DVec3::Y)]
    );
}

#[test]
fn a_keyed_part_loses_its_keys_and_holds_its_place() {
    for auto_key in [AutoKey::Off, AutoKey::Animated, AutoKey::All] {
        let (mut e, id) = posed();
        e.scene.animation.settings.auto_key = auto_key;
        for (channel, from, to) in [("pos.X", 1., 5.), ("rot.Y", 0.2, 0.6), ("scl.Z", 3., 1.)] {
            for (frame, value) in [(0, from), (24, to)] {
                line(
                    &mut e,
                    &format!("operandi.key.add channel:{id}:{channel} frame:{frame} value:{value}"),
                );
            }
        }
        line(&mut e, "operandi.time.set frame:12");
        let before = world(&e, id);
        assert!((before.w_axis.x - 3.).abs() < EXACT);
        line(&mut e, "operandi.transform.zero");
        assert!(e.scene.animation.channels.is_empty(), "{auto_key:?}");
        assert!(world(&e, id).abs_diff_eq(before, EXACT));
        line(&mut e, "operandi.time.set frame:0");
        assert!(world(&e, id).abs_diff_eq(before, EXACT));
        e.dispatch(Command::Undo).unwrap();
    }
}

#[test]
fn a_leaning_item_stays_put() {
    let (mut e, id) = posed();
    e.scene.item_mut(id).unwrap().transform.shear = DVec3::new(0.4, -0.2, 0.1);
    let before = world(&e, id);
    line(&mut e, "operandi.transform.zero scale");
    assert_eq!(e.scene.item(id).unwrap().transform.scale, DVec3::ONE);
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
    // And again.
    e.scene.item_mut(id).unwrap().transform.scale = DVec3::new(1., 3., 0.5);
    let before = world(&e, id);
    line(&mut e, "operandi.transform.zero scale");
    assert_eq!(entries(&e, id).len(), 1);
    assert!(world(&e, id).abs_diff_eq(before, EXACT));
}

#[test]
fn locked_items_are_skipped_or_refused() {
    let (mut e, id) = posed();
    e.scene.item_mut(id).unwrap().common.assembly.lock = item_common::Choice::Yes;
    let before = e.scene.clone();
    let refused = command_line::run_line(&mut e, "operandi.transform.zero").unwrap();
    assert!(refused.unwrap_err().contains("locked"));
    assert_eq!(e.scene, before);
}

#[test]
fn an_item_with_zero_entries_can_still_be_placed() {
    let (mut e, id) = posed();
    line(&mut e, "operandi.transform.zero");
    line(
        &mut e,
        "operandi.transform.setPosition mode:world x:4 y:5 z:6",
    );
    line(
        &mut e,
        "operandi.transform.setRotation mode:world x:0 y:0 z:0",
    );
    let (scale, turn, at) = world(&e, id).to_scale_rotation_translation();
    assert!(at.abs_diff_eq(DVec3::new(4., 5., 6.), EXACT), "{at}");
    assert!(turn.is_near_identity(), "{turn}");
    assert!(scale.abs_diff_eq(DVec3::new(2., 0.5, 1.5), EXACT));
}
