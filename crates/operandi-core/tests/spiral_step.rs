//! Spiral as a Mesh Stack step (`curve.spiral.item`, Jason 2027-01-01): the
//! curve its settings make, rows that show the current ring, keys that stay
//! with their ring, and a wire from Strand Tubes above it.
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_spiral::{COLLIDES, SPIRAL_ID, changes_to, options_of};
use operandi_core::spiral::SpiralOptions;
use operandi_core::step_rings::ring_channel;
use operandi_core::*;
use serde_json::{Value, json};

fn values(e: &Editor, op: OpRef) -> Value {
    let item = e.scene.item(op.item).unwrap();
    let ops = &item.mesh_stack.as_ref().unwrap().ops;
    ops.iter().find(|o| o.id == op.op).unwrap().kind.values()
}
fn options(e: &Editor, op: OpRef) -> SpiralOptions {
    options_of(&values(e, op)).unwrap()
}
fn set(e: &mut Editor, op: OpRef, v: Value) -> Result<()> {
    let values = v.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values })
}
fn started() -> (Editor, u64, OpRef) {
    let (mut e, item) = with_base(Mesh::default());
    let op = add(&mut e, item, SPIRAL_ID, json!({}));
    (e, item, op)
}

#[test]
fn a_new_step_is_an_upright_spring() {
    let (mut e, item, op) = started();
    let mesh = ok(&e, item);
    assert_eq!((mesh.faces.len(), mesh.vertices.len()), (1, 145));
    assert!(mesh.vertices[0].distance(DVec3::new(0.25, 0., 0.)) < 1e-9);
    assert!(mesh.vertices[144].distance(DVec3::new(0.25, 1., 0.)) < 1e-9);
    // The settings the tool gives are the ones that run.
    let mut o = SpiralOptions::between(DVec3::ONE, DVec3::new(2., 5., 1.));
    o.add_after(1, DVec3::new(4., 6., 1.)).unwrap();
    o.insert(0, 0.3).unwrap();
    o.clockwise = true;
    o.start_angle = 40.;
    o.rings[1].bias = -0.5;
    set(&mut e, op, Value::Object(changes_to(&o))).unwrap();
    let back = options(&e, op);
    assert!((back.start_angle - 40.).abs() < 1e-9);
    assert_eq!(back.rings, o.rings);
    assert_eq!(
        ok(&e, item).vertices,
        back.shape().unwrap().points().unwrap()
    );
    // One step back and forth.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(ok(&e, item).vertices, mesh.vertices);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(options(&e, op), back);
}

#[test]
fn rows_show_and_change_the_current_ring() {
    let (mut e, item, op) = started();
    let row = |e: &Editor, key: &str| values(e, op)[key].as_f64().unwrap();
    let before = ok(&e, item);
    // A ring added by count changes nothing and shares the turns.
    set(&mut e, op, json!({ "ringCount": 3 })).unwrap();
    for (p, q) in before.vertices.iter().zip(&ok(&e, item).vertices) {
        assert!(p.distance(*q) < 1e-9);
    }
    assert!((options(&e, op).all_turns() - 12.).abs() < 1e-9);
    set(
        &mut e,
        op,
        json!({ "ringCurrent": 2, "ringTurns": 2.5, "ringRadius": 2.0, "ringX": 0.5, "ringBias": 0.2 }),
    )
    .unwrap();
    let ring = options(&e, op).rings[1];
    assert_eq!(
        (ring.turns, ring.radius, ring.at.x, ring.bias),
        (2.5, 2., 0.5, 0.2)
    );
    set(&mut e, op, json!({ "ringCurrent": 1 })).unwrap();
    assert_eq!((row(&e, "ringRadius"), row(&e, "ringX")), (0.25, 0.));
    // Out of reach: the last one, whose Turns go nowhere.
    set(&mut e, op, json!({ "ringCurrent": 50 })).unwrap();
    assert_eq!(row(&e, "ringCurrent"), 3.);
    let item_ref = e.scene.item(item).unwrap();
    let kind = &item_ref.mesh_stack.as_ref().unwrap().ops[0].kind;
    let def = kind.def().unwrap();
    assert!(def.field_unavailable("ringTurns", &kind.values()).is_some());
    let before = values(&e, op);
    for bad in [
        json!({ "ringRadius": "wide" }),
        json!({ "direction": 2 }),
        json!({ "ringCount": 1 }),
        json!({ "ringCount": 1e12 }),
        json!({ "pointsPerTurn": 1 }),
        json!({ "ringCurrent": 1, "ringTurns": 1e15 }),
        json!({ "rings": [] }),
    ] {
        assert!(set(&mut e, op, bad.clone()).is_err(), "{bad}");
        assert_eq!(values(&e, op), before);
    }
}

#[test]
fn flat_on_and_off_gives_the_spring_back() {
    let (mut e, item, op) = started();
    let spring = ok(&e, item);
    set(&mut e, op, json!({ "flat": true })).unwrap();
    assert!(ok(&e, item).vertices.iter().all(|p| p.y.abs() < 1e-9));
    assert_eq!(options(&e, op).rings[0].radius, 0.);
    set(&mut e, op, json!({ "flat": true })).unwrap();
    set(&mut e, op, json!({ "flat": false })).unwrap();
    assert_eq!(ok(&e, item).vertices, spring.vertices);
}

#[test]
fn keys_stay_with_their_ring() {
    let (mut e, item, op) = started();
    set(&mut e, op, json!({ "ringCurrent": 2 })).unwrap();
    let name = ring_channel(SPIRAL_ID, &values(&e, op), "ringRadius");
    let key = ChannelKey::new(item, &format!("op{}.{name}", op.op));
    assert!(animation::keyable(&e.scene, item, &key.channel));
    let row = format!("op{}.ringRadius", op.op);
    assert!(!animation::keyable(&e.scene, item, &row));
    let names = animation::keyable_channels(&e.scene, item);
    assert!(names.contains(&key.channel) && !names.contains(&row));
    assert!(names.contains(&format!("op{}.easing", op.op)));
    // A ring in between moves it up one place; the channel is still its own.
    set(&mut e, op, json!({ "ringCount": 3, "ringCurrent": 3 })).unwrap();
    assert_eq!(ring_channel(SPIRAL_ID, &values(&e, op), "ringRadius"), name);
}

#[test]
fn it_saves_opens_and_makes_a_wire() {
    let (mut e, item, op) = started();
    set(&mut e, op, json!({ "ringCount": 3, "ringTurns": 3 })).unwrap();
    let curve = ok(&e, item);
    add(&mut e, item, "strand.tubes", json!({}));
    let wire = ok(&e, item);
    assert!(wire.vertices.len() > 3 * curve.vertices.len());
    let text = serde_json::to_string(&e.scene).unwrap();
    let scene: Scene = serde_json::from_str(&text).unwrap();
    let (was, now) = (e.scene.item(item).unwrap(), scene.item(item).unwrap());
    assert_eq!(was.mesh_stack, now.mesh_stack);
}

#[test]
fn coils_in_a_tight_bend_are_mentioned() {
    let (mut e, item, op) = started();
    let mut o = SpiralOptions::between(DVec3::ZERO, DVec3::X);
    o.add_after(1, DVec3::new(1., 1., 0.)).unwrap();
    o.rings[1].radius = 2.;
    set(&mut e, op, Value::Object(changes_to(&o))).unwrap();
    let now = e.mesh_stack.current(&e.scene, e.scene.item(item).unwrap());
    assert!(format!("{:?}", now.unwrap().statuses).contains(COLLIDES));
}

/// Wind By: Spacing in the step's rows (Jason, 2027-01-01).
#[test]
fn a_typed_spacing_decides_the_turns() {
    let (mut e, item, op) = started();
    let row = |e: &Editor, key: &str| values(e, op)[key].as_f64().unwrap();
    let before = ok(&e, item);
    set(&mut e, op, json!({ "ringCurrent": 1, "windBy": 1 })).unwrap();
    for (p, q) in before.vertices.iter().zip(&ok(&e, item).vertices) {
        assert!(p.distance(*q) < 1e-9, "even coils stay where they were");
    }
    set(&mut e, op, json!({ "ringSpacing": 0.05 })).unwrap();
    assert!((row(&e, "ringTurns") - 20.).abs() < 1e-9);
    set(&mut e, op, json!({ "ringCurrent": 2, "ringY": 2 })).unwrap();
    assert!((options(&e, op).rings[0].turns - 40.).abs() < 1e-9);
    set(&mut e, op, json!({ "ringCurrent": 1 })).unwrap();
    let kind = &e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].kind;
    let (def, now) = (kind.def().unwrap(), kind.values());
    for greyed in ["easing", "ringBias"] {
        assert!(def.field_unavailable(greyed, &now).is_some(), "{greyed}");
    }
    assert!(def.field_replaced("ringTurns", &now) && !def.field_replaced("ringSpacing", &now));
    // Back to turns: as many as it had.
    set(&mut e, op, json!({ "windBy": 0 })).unwrap();
    assert!((row(&e, "ringTurns") - 40.).abs() < 1e-9);
    assert!(set(&mut e, op, json!({ "windBy": 2 })).is_err());
    // A step saved before there was a Spacing opens as it was.
    let mut old = values(&e, op);
    let map = old.as_object_mut().unwrap();
    map.remove("windBy");
    map.remove("ringSpacing");
    for ring in map["rings"].as_array_mut().unwrap() {
        ring.as_object_mut().unwrap().remove("spacing");
    }
    assert!((options_of(&old).unwrap().all_turns() - 40.).abs() < 1e-9);
}

/// A flat profile, 0.6 wide (X) and 0.4 deep (Z), in a mesh of its own.
fn with_profile(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    let corners = [(-0.3, -0.2), (-0.3, 0.2), (0.3, 0.2), (0.3, -0.2)];
    let mut quad = Mesh {
        vertices: corners.iter().map(|&(x, z)| DVec3::new(x, 0., z)).collect(),
        ..Default::default()
    };
    quad.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    e.scene.item_mut(id).unwrap().mesh = quad.into();
    id
}
fn final_mesh(e: &Editor, item: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().clone()
}

/// The spiral drives steps in another mesh (Jason, 2027-01-01): a profile
/// swept along it, or copied on it, follows every change.
#[test]
fn what_runs_along_a_spiral_follows_its_changes() {
    for (tool, copies) in [("curve.extrude.item", 0), ("curve.clone.item", 1)] {
        let (mut e, spiral, op) = started();
        let mut o = SpiralOptions::between(DVec3::ZERO, DVec3::new(0., 20., 0.));
        o.rings.iter_mut().for_each(|r| r.radius = 4.);
        set(&mut e, op, Value::Object(changes_to(&o))).unwrap();
        let id = with_profile(&mut e);
        let along = json!({ "curveItem": spiral, "auto": false, "number": 60, "local": false });
        add(&mut e, id, tool, along);
        // How wide and how high the middles of the sections reach.
        let reach = |e: &Editor| {
            let mesh = final_mesh(e, id);
            let all: Vec<DVec3> = mesh.vertices.to_vec();
            let sections = all.as_chunks::<4>().0.iter().skip(copies);
            sections.fold((0_f64, 0_f64), |(r, y), c| {
                let middle = c.iter().sum::<DVec3>() / 4.;
                (r.max(middle.x.hypot(middle.z)), y.max(middle.y))
            })
        };
        let near = |(r, y): (f64, f64), want: (f64, f64)| {
            assert!(
                (r - want.0).abs() < 0.02 && (y - want.1).abs() < 0.02,
                "{tool}: {r} {y}"
            );
        };
        near(reach(&e), (4., 20.));
        for (ring, radius) in [(1, 6.), (2, 6.)] {
            set(
                &mut e,
                op,
                json!({ "ringCurrent": ring, "ringRadius": radius }),
            )
            .unwrap();
        }
        set(&mut e, op, json!({ "ringY": 30 })).unwrap();
        near(reach(&e), (6., 30.));
        let was = final_mesh(&e, id);
        set(
            &mut e,
            op,
            json!({ "ringCurrent": 1, "windBy": 1, "ringSpacing": 7.5 }),
        )
        .unwrap();
        near(reach(&e), (6., 30.));
        assert_ne!(final_mesh(&e, id).vertices, was.vertices, "{tool}");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(final_mesh(&e, id).vertices, was.vertices, "{tool}");
    }
}

/// How a corner of each four-sided section stands to the coil round Y:
/// outward and up, as a direction (degrees), one a section.
fn stands(mesh: &Mesh, first: usize) -> Vec<f64> {
    let sections = mesh.vertices.as_chunks::<4>().0.iter().skip(first);
    let stand = |c: &[DVec3; 4]| {
        let middle = c.iter().sum::<DVec3>() / 4.;
        let out = DVec3::new(middle.x, 0., middle.z).normalize();
        let corner = (c[0] - middle).normalize();
        corner.y.atan2(corner.dot(out)).to_degrees()
    };
    sections.map(stand).collect()
}
/// The most that differs from the first, the short way round.
fn roll(stands: &[f64]) -> f64 {
    let off = |s: &f64| ((s - stands[0] + 540.).rem_euclid(360.) - 180.).abs();
    stands.iter().map(off).fold(0., f64::max)
}

/// A thread's profile stays upright all the way (Jason, 2027-01-02): what
/// runs along a Spiral keeps its outward side outward. Along the same curve
/// drawn by hand it rolls, as it always has.
#[test]
fn a_profile_along_a_spiral_does_not_roll_over() {
    for (tool, copies) in [("curve.extrude.item", 0), ("curve.clone.item", 1)] {
        // Few sections a turn too: 12 turns in 30.
        for number in [30, 240] {
            let (mut e, spiral, op) = started();
            let mut o = SpiralOptions::between(DVec3::ZERO, DVec3::new(0., 15., 0.));
            o.rings.iter_mut().for_each(|r| r.radius = 5.);
            o.points_per_turn = 24;
            set(&mut e, op, Value::Object(changes_to(&o))).unwrap();
            let id = with_profile(&mut e);
            let along =
                json!({ "curveItem": spiral, "auto": false, "number": number, "local": false });
            add(&mut e, id, tool, along);
            let off = roll(&stands(&final_mesh(&e, id), copies));
            assert!(off < 0.3, "{tool}, {number}: {off}");

            // The same curve without what the Spiral says.
            let mut plain = final_mesh(&e, spiral);
            plain.attributes.typed_maps.clear();
            let item = e.scene.item_mut(spiral).unwrap();
            item.mesh = plain.into();
            item.mesh_stack = None;
            e.dispatch(Command::SelectItem(Some(id))).unwrap();
            let off = roll(&stands(&final_mesh(&e, id), copies));
            assert!(off > 5., "{tool}, {number}: {off}");
        }
    }
}

/// The same for the tubes round it.
#[test]
fn a_tube_round_a_spiral_does_not_twist() {
    let (mut e, item, op) = started();
    let mut o = SpiralOptions::between(DVec3::ZERO, DVec3::new(0., 15., 0.));
    o.rings.iter_mut().for_each(|r| r.radius = 5.);
    set(&mut e, op, Value::Object(changes_to(&o))).unwrap();
    add(
        &mut e,
        item,
        "strand.tubes",
        json!({ "sides": 4, "width": 0.2 }),
    );
    let off = roll(&stands(&final_mesh(&e, item), 0));
    assert!(off < 1., "{off}");
}
