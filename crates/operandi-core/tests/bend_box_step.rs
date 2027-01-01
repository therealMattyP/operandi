//! DForm as a Mesh Stack step (`deform.bendBox.item`, Jason 2026-12-30):
//! the tool's bend, its box fitted to the mesh, and rings whose rows show
//! the current one.
use crate::mesh_stack_tools::{add, add_falloff, ok, with_base};
use glam::DVec3;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_bend_box::{BEND_BOX_ID, changes_to, options_of, ring_channel};
use operandi_core::*;
use serde_json::{Map, Value, json};

/// A 1 x 4 x 1 m post standing on the ground, with points along it.
fn post() -> Mesh {
    let mut m = operandi_core::cube_geometry(DVec3::Y * 2., DVec3::new(1., 4., 1.)).unwrap();
    for i in 0..=8 {
        for (x, z) in [(-0.5, -0.5), (0.5, 0.5)] {
            m.vertices.push(DVec3::new(x, i as f64 / 2., z));
        }
    }
    m
}
fn values(e: &Editor, op: OpRef) -> Value {
    let ops = &e
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops;
    ops.iter().find(|o| o.id == op.op).unwrap().kind.values()
}
fn set(e: &mut Editor, op: OpRef, v: Value) -> Result<()> {
    let values = v.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values })
}
fn close(a: &Mesh, b: impl Iterator<Item = DVec3>) -> bool {
    a.vertices.iter().zip(b).all(|(p, q)| p.distance(q) < 1e-9)
}

#[test]
fn a_new_step_fits_the_mesh_and_changes_nothing() {
    let (mut e, item) = with_base(post());
    let op = add(&mut e, item, BEND_BOX_ID, json!({}));
    let o = options_of(&values(&e, op)).unwrap();
    assert_eq!(
        (o.area.center, o.area.size),
        (DVec3::Y * 2., DVec3::new(1., 4., 1.))
    );
    assert_eq!(o.area.axis, 1);
    assert_eq!(ok(&e, item).vertices, post().vertices);
    // On top of another step the box goes round that one's result.
    let (mut e, item) = with_base(post());
    add(&mut e, item, "deform.twist.item", json!({}));
    e.dispatch(Command::Undo).unwrap();
    add(&mut e, item, BEND_BOX_ID, json!({ "strength": 1.5 }));
    ok(&e, item);
    let second = add(&mut e, item, BEND_BOX_ID, json!({}));
    let o = options_of(&values(&e, second)).unwrap();
    assert!((o.area.length() - 4.).abs() > 0.1, "{:?}", o.area);
    // A mesh with nothing in it: the step waits with its own box.
    let (mut e, item) = with_base(Mesh::default());
    add(&mut e, item, BEND_BOX_ID, json!({}));
}

#[test]
fn the_step_bends_as_the_tool_does() {
    let (mut e, item) = with_base(post());
    let op = add(&mut e, item, BEND_BOX_ID, json!({}));
    let mut o = options_of(&values(&e, op)).unwrap();
    o.strength = 120.;
    o.direction = 30.;
    o.rings.add(0.5).unwrap();
    o.rings.picked_mut().turn = 180.;
    o.rings.picked_mut().size = 1.5;
    o.rings.picked_mut().bend = 0.4;
    o.rings.list[0].falloff = 0.4;
    o.origin = BendOrigin::Top;
    e.dispatch(Command::MeshOpSet {
        op,
        values: changes_to(&o),
    })
    .unwrap();
    let back = options_of(&values(&e, op)).unwrap();
    assert!((back.strength - 120.).abs() < 1e-9 && back.rings == o.rings);
    assert!(close(
        &ok(&e, item),
        post().vertices.iter().map(|&p| o.place(p))
    ));
    // Saved and opened again it is the same step.
    let saved = persistence::encode(&e.scene).unwrap();
    let opened = persistence::decode(&saved).unwrap();
    assert_eq!(
        opened.item(item).unwrap().mesh_stack,
        e.scene.item(item).unwrap().mesh_stack
    );
    // One undo step, and back again.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(ok(&e, item).vertices, post().vertices);
    e.dispatch(Command::Redo).unwrap();
    assert!(close(
        &ok(&e, item),
        post().vertices.iter().map(|&p| o.place(p))
    ));
}

#[test]
fn a_falloff_weighs_the_bend() {
    let (mut e, item) = with_base(post());
    let op = add(&mut e, item, BEND_BOX_ID, json!({ "strength": 1. }));
    let whole = ok(&e, item);
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::Y * 4.,
            end: DVec3::ZERO,
            ..Default::default()
        }),
    );
    let part = ok(&e, item);
    let base = post();
    let moved = |m: &Mesh, i: usize| m.vertices[i].distance(base.vertices[i]);
    let middle = base.vertices.iter().position(|p| p.y == 2.).unwrap();
    assert!(moved(&part, middle) > 0. && moved(&part, middle) < moved(&whole, middle));
}

#[test]
fn the_ring_rows_follow_the_current_ring() {
    let (mut e, item) = with_base(post());
    let op = add(&mut e, item, BEND_BOX_ID, json!({}));
    let row = |e: &Editor, key: &str| values(e, op)[key].as_f64().unwrap();
    set(
        &mut e,
        op,
        json!({ "ringCount": 3, "ringCurrent": 1, "ringTurn": 1.0, "ringSize": 2.0 }),
    )
    .unwrap();
    assert_eq!((row(&e, "ringPosition"), row(&e, "ringSize")), (0.5, 2.));
    // Another ring shows its own values, and the first keeps what it had.
    set(&mut e, op, json!({ "ringCurrent": 2 })).unwrap();
    assert_eq!((row(&e, "ringPosition"), row(&e, "ringSize")), (1., 1.));
    set(&mut e, op, json!({ "ringTwist": 0.5 })).unwrap();
    set(&mut e, op, json!({ "ringCurrent": 1 })).unwrap();
    assert!((row(&e, "ringTurn") - 1.).abs() < 1e-12);
    assert_eq!(row(&e, "ringTwist"), 0.);
    // Rings added by count carry on the bend they land in, from the top too.
    set(
        &mut e,
        op,
        json!({ "origin": 1, "ringCurrent": 2, "ringBend": 0.3 }),
    )
    .unwrap();
    set(&mut e, op, json!({ "ringCount": 4 })).unwrap();
    let o = options_of(&values(&e, op)).unwrap();
    let bends: Vec<f64> = o.rings.list.iter().map(|r| r.bend).collect();
    assert_eq!(bends.last(), Some(&0.3));
    assert_eq!(bends.iter().filter(|&&b| b == 1.).count() + 1, 4);
    set(&mut e, op, json!({ "origin": 0, "ringCount": 3 })).unwrap();
    // Out of reach: it stops at the last one.
    set(&mut e, op, json!({ "ringCurrent": 50 })).unwrap();
    assert_eq!(row(&e, "ringCurrent"), 2.);
    // Refused values change nothing.
    let before = values(&e, op);
    for bad in [
        json!({ "ringSize": "wide" }),
        json!({ "boxSizeY": 0.0 }),
        json!({ "mode": 9 }),
        json!({ "ringBlend": 7 }),
        json!({ "rings": { "list": [], "current": 0 } }),
    ] {
        assert!(set(&mut e, op, bad.clone()).is_err(), "{bad}");
        assert_eq!(values(&e, op), before);
    }
}

#[test]
fn keys_stay_with_their_ring() {
    let (mut e, item) = with_base(post());
    let op = add(&mut e, item, BEND_BOX_ID, json!({}));
    set(&mut e, op, json!({ "ringCount": 3, "ringCurrent": 1 })).unwrap();
    let channel = |e: &Editor| {
        let name = ring_channel(BEND_BOX_ID, &values(e, op), "ringTurn");
        ChannelKey::new(item, &format!("op{}.{name}", op.op))
    };
    let middle = channel(&e);
    assert!(animation::keyable(&e.scene, item, &middle.channel));
    // The rows themselves are only a window on the rings.
    let row = format!("op{}.ringTurn", op.op);
    assert!(!animation::keyable(&e.scene, item, &row));
    let names = animation::keyable_channels(&e.scene, item);
    assert!(names.contains(&middle.channel) && !names.contains(&row));
    // A ring below it moves it up one place; the channel is still its own.
    let mut o = options_of(&values(&e, op)).unwrap();
    o.rings.add(0.25).unwrap();
    e.dispatch(Command::MeshOpSet {
        op,
        values: changes_to(&o),
    })
    .unwrap();
    meshop_channels::write(&mut e.scene, item, &middle.channel, 0.5)
        .unwrap()
        .unwrap();
    let o = options_of(&values(&e, op)).unwrap();
    assert_eq!((o.rings.current, o.rings.list[1].turn), (1, 0.));
    assert!((o.rings.list[2].turn - 0.5_f64.to_degrees()).abs() < 1e-12);
    assert_eq!(
        meshop_channels::read(&e.scene, item, &middle.channel),
        Some(Some(0.5))
    );
    assert_eq!(
        meshop_channels::unit(&e.scene, item, &middle.channel),
        Some(meshop_channels::OpUnit::Angle)
    );
    // Gone with its ring, and no later one takes its place.
    let mut rings = o.rings.clone();
    rings.current = 2;
    rings.remove().unwrap();
    rings.add(0.7).unwrap();
    let only: Map<String, Value> = [("rings".to_owned(), serde_json::to_value(rings).unwrap())]
        .into_iter()
        .collect();
    e.dispatch(Command::MeshOpSet { op, values: only }).unwrap();
    assert_eq!(
        meshop_channels::read(&e.scene, item, &middle.channel),
        Some(None)
    );
}
