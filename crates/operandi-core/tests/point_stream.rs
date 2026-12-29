//! The point stream (Particles & Replicator concept steps 1 to 3): named
//! attributes, the Instance Set, the Array Generator, Freeze Points, Point
//! Transform / Point Shade and the Operators stack. The layouts and the
//! operators follow the reference's measured behaviour (RP2-Q15, Q16).
//! Acceptance criteria:
//!
//! 1. A cloud's own vertex maps come into the stream as attributes; a
//!    `visible` value under 0.5 drops the copy; the Instance Set carries
//!    each copy's `color`. A scene without them makes the same copies as
//!    before.
//! 2. Array Generator: Grid (Z fastest), Circle (one step short of End)
//!    and Line (bent by Step Rotation, scale added per step) lay out the
//!    measured points in the generator's own space; its transform moves
//!    them; Random Ids are unique; Max Points cuts the list; counts are
//!    whole and never negative.
//! 3. Point Transform moves along each point's own axes and turns about Z,
//!    Y, X by the negated angles, by Strength; off, points pass through.
//!    Point Shade writes `color` by Mode (Off changes nothing) from its
//!    gradient read by index, random number or attribute.
//! 4. Operators stack: Add puts an operator between an Instancer and its
//!    source; Move swaps neighbours; Remove reconnects; each is one undo
//!    step.
//! 5. Freeze Points makes a hidden points mesh with the attributes as
//!    maps; the copies stay where they were.
//! 6. Settings save (at the point_stream feature's version) and reopen;
//!    bad settings are refused.
use glam::{DMat4, DVec3};
use operandi_core::duplication::array_generator::{ArrayLayout, ArrayShape, MAX_COUNT};
use operandi_core::duplication::generator::{Generator, GeneratorKind};
use operandi_core::duplication::instance_set::instance_set;
use operandi_core::duplication::point_op::{
    self, OpKind, PointOp, ShadeBy, ShadeMode, ShadeOp, TransformOp,
};
use operandi_core::duplication::point_set::{self, attr};
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;
use std::collections::BTreeMap;

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A 0.2 m box prototype.
fn proto(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    id
}

fn set_generator(e: &mut Editor, id: u64, f: impl FnOnce(&mut Generator)) -> Result<()> {
    let mut g = e
        .scene
        .item(id)
        .unwrap()
        .generator
        .as_deref()
        .unwrap()
        .clone();
    f(&mut g);
    e.dispatch(Command::SetGenerator {
        item: id,
        settings: Box::new(g),
    })
}

fn set_op(e: &mut Editor, id: u64, f: impl FnOnce(&mut PointOp)) -> Result<()> {
    let mut o = e
        .scene
        .item(id)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    f(&mut o);
    e.dispatch(Command::SetPointOp {
        item: id,
        settings: Box::new(o),
    })
}

fn instancer(e: &mut Editor, source: u64, proto: u64) -> u64 {
    let rep = add(e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: source,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    rep
}

/// A Grid Array Generator (3 × 1 × 2 over 2 × 0 × 1 m, from the origin)
/// read by an Instancer of a box.
fn grid_scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let p = proto(&mut e);
    let g = add(&mut e, item_list::AddItemKind::ArrayGenerator);
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.count = [3, 1, 2];
        a.size = DVec3::new(2., 0., 1.);
        a.centered = false;
    })
    .unwrap();
    let rep = instancer(&mut e, g, p);
    e.history.undo.clear();
    (e, p, g, rep)
}

fn positions(e: &Editor, id: u64) -> BTreeMap<u64, DVec3> {
    let set = point_set::of_item(&e.scene, id, usize::MAX).unwrap();
    set.ids
        .iter()
        .zip(&set.positions)
        .map(|(i, p)| (*i, set.world.transform_point3(*p)))
        .collect()
}

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

#[test]
fn grid_circle_and_line_lay_out_points_in_the_generators_space() {
    let (mut e, _, g, rep) = grid_scene();
    let at = positions(&e, g);
    assert_eq!(at.len(), 6);
    // Z fills fastest, then Y, then X.
    assert!(close(at[&0], DVec3::ZERO));
    assert!(close(at[&1], DVec3::new(0., 0., 1.)));
    assert!(close(at[&2], DVec3::new(1., 0., 0.)));
    assert!(close(at[&5], DVec3::new(2., 0., 1.)));
    assert_eq!(replicator::copies(&e.scene, rep, false).len(), 6);
    // The generator's own transform moves its points.
    e.scene.item_mut(g).unwrap().transform.translation = DVec3::new(0., 3., 0.);
    assert!(close(positions(&e, g)[&0], DVec3::new(0., 3., 0.)));
    e.scene.item_mut(g).unwrap().transform.translation = DVec3::ZERO;
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Circle;
        a.count[0] = 4;
        a.radius = 1.;
        a.centered = true;
    })
    .unwrap();
    let at = positions(&e, g);
    assert_eq!(at.len(), 4, "a full turn doesn't repeat its start");
    assert!(close(at[&0], DVec3::X));
    assert!(close(at[&1], DVec3::new(0., 0., -1.)));
    // A part circle stops one step before End Angle too; Offset turns
    // every point; not centred, the ring moves by its radius along X.
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.end_angle = 180.;
        a.offset = 45.;
        a.centered = false;
    })
    .unwrap();
    let at = positions(&e, g);
    let on = |deg: f64| {
        let r = deg.to_radians();
        DVec3::new(1. + r.cos(), 0., -r.sin())
    };
    assert!(close(at[&0], on(45.)));
    assert!(close(at[&3], on(45. + 135.)));
    // Align turns +X outward and +Z against the way round.
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    let turned = set.orientations[0] * DVec3::X;
    assert!(close(turned, on(45.) - DVec3::X));
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Line;
        a.count[0] = 3;
        a.size = DVec3::new(0., 4., 0.);
        a.step_scale = DVec3::new(150., 100., 50.);
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    assert!(
        close(set.positions[2], DVec3::new(0., 8., 0.)),
        "Length is per step"
    );
    assert!(
        close(set.scales[2], DVec3::new(2., 1., 0.)),
        "1 + i · (Scale − 1) per axis"
    );
}

/// The reference's measured Line: Length (1, 0.5, 0.25), Step Rotation
/// (10, 20, 30)°, 4 points, not centred.
#[test]
fn a_bent_line_matches_the_measured_points() {
    let (mut e, _, g, _) = grid_scene();
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Line;
        a.count[0] = 4;
        a.size = DVec3::new(1., 0.5, 0.25);
        a.step_rotation = DVec3::new(10., 20., 30.);
        a.centered = false;
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    let measured = [
        (DVec3::ZERO, DVec3::new(0.9397, 0., 0.3420)),
        (
            DVec3::new(0.9605, -0.0226, 0.6240),
            DVec3::new(0.6216, -0.4033, 0.6715),
        ),
        (
            DVec3::new(1.4918, -0.4064, 1.5636),
            DVec3::new(0.0510, -0.5335, 0.8443),
        ),
        (
            DVec3::new(1.3917, -0.8322, 2.6225),
            DVec3::new(-0.5225, -0.3335, 0.7847),
        ),
    ];
    for (i, (at, x_axis)) in measured.iter().enumerate() {
        assert!((set.positions[i] - *at).length() < 1e-4, "point {i}");
        assert!(
            (set.orientations[i] * DVec3::X - *x_axis).length() < 1e-4,
            "point {i}'s X axis"
        );
    }
    // Start At begins the same chain later and still gives Count points;
    // centred, the average sits at the origin (the table is rounded to
    // 4 places, so a difference of two rows is good to about 2e-4).
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.start_at = 1;
        a.centered = true;
    })
    .unwrap();
    let later = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    assert_eq!(later.len(), 4);
    let mean = later.positions.iter().sum::<DVec3>() / 4.;
    assert!(mean.length() < 1e-9);
    assert!(
        (later.positions[1] - later.positions[0] - (measured[2].0 - measured[1].0)).length() < 5e-4
    );
}

#[test]
fn random_ids_are_unique_and_max_points_cuts_the_list() {
    let (mut e, _, g, _) = grid_scene();
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.count = [10, 10, 10];
        a.random_ids = true;
        g.max_points = 0;
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    let unique: std::collections::BTreeSet<u64> = set.ids.iter().copied().collect();
    assert_eq!(unique.len(), 1000);
    set_generator(&mut e, g, |g| g.max_points = 100).unwrap();
    assert_eq!(
        point_set::of_item(&e.scene, g, usize::MAX).unwrap().len(),
        100
    );
    // An Array Generator takes no source; a count of 0 makes no points,
    // a fraction is cut down and a negative count reads 0.
    assert!(set_generator(&mut e, g, |g| g.source = g.source.max(1)).is_err());
    set_generator(&mut e, g, |g| g.array.as_mut().unwrap().count[0] = 0).unwrap();
    assert!(
        point_set::of_item(&e.scene, g, usize::MAX)
            .unwrap()
            .is_empty()
    );
    let read: ArrayLayout = serde_json::from_str(r#"{"count": [-2, 3.7, 1]}"#).unwrap();
    assert_eq!(read.count, [0, 3, 1]);
}

#[test]
fn cloud_maps_become_attributes_visible_drops_copies_and_color_reaches_the_set() {
    let mut e = Editor::default();
    let p = proto(&mut e);
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let mut mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)],
        ..Default::default()
    };
    let map = |dimension: u8, values: Vec<Vec<f64>>| TypedMap {
        kind: if dimension == 1 { "weight1" } else { "vector3" }.into(),
        dimension,
        zero_default: false,
        points: values
            .into_iter()
            .enumerate()
            .map(|(v, x)| (v as u32, x))
            .collect(),
        corners: Vec::new(),
    };
    mesh.attributes.typed_maps.insert(
        attr::VISIBLE.into(),
        map(1, vec![vec![1.], vec![0.], vec![1.]]),
    );
    mesh.attributes.typed_maps.insert(
        attr::COLOR.into(),
        map(
            3,
            vec![vec![1., 0., 0.], vec![0., 1., 0.], vec![0., 0., 1.]],
        ),
    );
    e.scene.item_mut(cloud).unwrap().mesh = mesh.into();
    let rep = instancer(&mut e, cloud, p);
    let set = point_set::of_item(&e.scene, cloud, usize::MAX).unwrap();
    assert_eq!(set.number(attr::VISIBLE, 1), Some(0.));
    let copies: Vec<u64> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(copies, [0, 2], "the hidden point makes no copy");
    let shown = instance_set(&e.scene, rep, false);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown.color(1), Some(DVec3::Z));
    assert_eq!(shown.randoms.len(), 2);
    assert!(shown.attributes.contains_key(attr::COLOR));
}

#[test]
fn point_transform_follows_strength_and_enable_and_shade_writes_color() {
    let (mut e, _, g, rep) = grid_scene();
    let before = positions(&e, g);
    let op = e
        .dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(OpKind::Transform(TransformOp::default())),
        })
        .map(|_| point_op::operator_chain(&e.scene, rep).0[0])
        .unwrap();
    set_op(&mut e, op, |o| {
        o.strength = 50.;
        if let OpKind::Transform(t) = &mut o.kind {
            t.position = DVec3::new(0., 2., 0.);
            t.scale = DVec3::splat(300.);
        }
    })
    .unwrap();
    let after = positions(&e, op);
    for (id, p) in &before {
        assert!(close(after[id], *p + DVec3::new(0., 1., 0.)));
    }
    let set = point_set::of_item(&e.scene, op, usize::MAX).unwrap();
    assert!(
        close(set.scales[0], DVec3::splat(2.)),
        "halfway from 100 % to 300 %"
    );
    // Copies follow the operator.
    let copy = replicator::copies(&e.scene, rep, false)[0];
    assert!(close(
        copy.world.w_axis.truncate(),
        before[&copy.id] + DVec3::Y
    ));
    set_op(&mut e, op, |o| o.enabled = false).unwrap();
    assert_eq!(positions(&e, op), before);
    // A Point Shade by random writes a colour between its two ends.
    let shade = add(&mut e, item_list::AddItemKind::PointShade);
    set_op(&mut e, shade, |o| {
        o.input = op;
        o.kind = OpKind::Shade(ShadeOp {
            mode: ShadeMode::Normal,
            by: ShadeBy::Random,
            start: DVec3::ZERO,
            end: DVec3::ONE,
            ..Default::default()
        });
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, shade, usize::MAX).unwrap();
    let c = set.vector(attr::COLOR, 0).unwrap();
    assert!(c.x == c.y && c.y == c.z && (0.0..=1.).contains(&c.x));
    // The kind can't change.
    assert!(
        set_op(&mut e, shade, |o| o.kind =
            OpKind::Transform(TransformOp::default()))
        .is_err()
    );
}

#[test]
fn point_transform_moves_along_each_points_axes_and_turns_z_y_x() {
    let (mut e, _, g, _) = grid_scene();
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Line;
        a.count[0] = 2;
        a.size = DVec3::X;
        a.step_rotation = DVec3::new(0., 90., 0.);
        a.step_scale = DVec3::splat(300.);
        a.centered = false;
    })
    .unwrap();
    let before = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    let op = add(&mut e, item_list::AddItemKind::PointTransform);
    set_op(&mut e, op, |o| {
        o.input = g;
        if let OpKind::Transform(t) = &mut o.kind {
            t.position = DVec3::X;
        }
    })
    .unwrap();
    let moved = point_set::of_item(&e.scene, op, usize::MAX).unwrap();
    for i in 0..2 {
        let along = before.orientations[i] * (before.scales[i] * DVec3::X);
        assert!(
            close(moved.positions[i], before.positions[i] + along),
            "point {i} moves along its own X times its scale"
        );
    }
    // Rotation Y 90 turns about Y by −90°: +X goes to +Z.
    set_op(&mut e, op, |o| {
        if let OpKind::Transform(t) = &mut o.kind {
            t.position = DVec3::ZERO;
            t.rotation = DVec3::new(0., 90., 0.);
        }
    })
    .unwrap();
    let turned = point_set::of_item(&e.scene, op, usize::MAX).unwrap();
    let own = before.orientations[0].inverse() * turned.orientations[0];
    assert!(close(own * DVec3::X, DVec3::Z));
    // Strength above 100 % carries on.
    set_op(&mut e, op, |o| o.strength = 200.).unwrap();
    let twice = point_set::of_item(&e.scene, op, usize::MAX).unwrap();
    let own = before.orientations[0].inverse() * twice.orientations[0];
    assert!(close(own * DVec3::X, -DVec3::X));
}

#[test]
fn point_shade_blends_by_mode_and_reads_the_points_place_by_default() {
    let (mut e, _, g, _) = grid_scene();
    let normal = add(&mut e, item_list::AddItemKind::PointShade);
    set_op(&mut e, normal, |o| o.input = g).unwrap();
    let set = point_set::of_item(&e.scene, normal, usize::MAX).unwrap();
    assert!(
        set.vector(attr::COLOR, 0).is_none(),
        "a new Point Shade is Off and changes nothing"
    );
    let shade = |mode: ShadeMode| ShadeOp {
        mode,
        start: DVec3::ZERO,
        end: DVec3::ONE,
        ..Default::default()
    };
    set_op(&mut e, normal, |o| {
        o.kind = OpKind::Shade(shade(ShadeMode::Normal))
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, normal, usize::MAX).unwrap();
    for i in 0..6 {
        let c = set.vector(attr::COLOR, i).unwrap();
        assert!(close(c, DVec3::splat(i as f64 / 5.)), "index / (count − 1)");
    }
    let add_op = add(&mut e, item_list::AddItemKind::PointShade);
    set_op(&mut e, add_op, |o| {
        o.input = normal;
        o.strength = 50.;
        o.kind = OpKind::Shade(shade(ShadeMode::Add));
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, add_op, usize::MAX).unwrap();
    assert!(
        close(set.vector(attr::COLOR, 5).unwrap(), DVec3::splat(1.5)),
        "s + g·a, not clamped"
    );
    for (mode, want) in [
        (ShadeMode::Subtract, 0.5),
        (ShadeMode::Multiply, 0.5),
        (ShadeMode::Normal, 1.),
    ] {
        set_op(&mut e, add_op, |o| o.kind = OpKind::Shade(shade(mode))).unwrap();
        let set = point_set::of_item(&e.scene, add_op, usize::MAX).unwrap();
        let c = set.vector(attr::COLOR, 5).unwrap();
        assert!(close(c, DVec3::splat(want)), "{mode:?}: {c}");
    }
}

#[test]
fn the_operators_stack_adds_moves_and_removes_in_one_step_each() {
    let (mut e, _, g, rep) = grid_scene();
    let chain = |e: &Editor| point_op::operator_chain(&e.scene, rep);
    let add_op = |e: &mut Editor, kind: OpKind| {
        e.dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(kind),
        })
        .unwrap();
        chain(e).0[0]
    };
    let a = add_op(&mut e, OpKind::Transform(TransformOp::default()));
    let b = add_op(&mut e, OpKind::Shade(ShadeOp::default()));
    assert_eq!(chain(&e), (vec![b, a], Some(g)));
    assert_eq!(e.history.undo.len(), 2);
    e.dispatch(Command::MovePointOp {
        instancer: rep,
        item: a,
        to: point_op::StackMove::Up,
    })
    .unwrap();
    assert_eq!(chain(&e), (vec![a, b], Some(g)));
    e.dispatch(Command::RemovePointOp { item: a }).unwrap();
    assert_eq!(chain(&e), (vec![b], Some(g)));
    assert!(e.scene.item(a).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e), (vec![a, b], Some(g)));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e), (vec![b, a], Some(g)));
}

#[test]
fn freeze_points_keeps_the_copies_and_writes_attributes_as_maps() {
    let (mut e, _, g, rep) = grid_scene();
    let shade = e
        .dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(OpKind::Shade(ShadeOp {
                mode: ShadeMode::Normal,
                ..Default::default()
            })),
        })
        .map(|_| point_op::operator_chain(&e.scene, rep).0[0])
        .unwrap();
    let before: Vec<DMat4> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.world)
        .collect();
    e.dispatch(Command::FreezePoints { item: shade }).unwrap();
    let frozen = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .point_source;
    assert_ne!(frozen, shade);
    let item = e.scene.item(frozen).unwrap();
    assert!(item.is_mesh() && !item.visible);
    assert!(item.mesh.attributes.typed_maps.contains_key(attr::COLOR));
    let after: Vec<DMat4> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.world)
        .collect();
    assert_eq!(before.len(), after.len());
    assert!(
        before
            .iter()
            .zip(&after)
            .all(|(a, b)| a.abs_diff_eq(*b, 1e-9))
    );
    // The generator and the operator stay.
    assert!(e.scene.item(g).is_some() && e.scene.item(shade).is_some());
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(frozen).is_none());
}

#[test]
fn settings_save_at_the_point_stream_version_and_reopen() {
    let (mut e, _, g, rep) = grid_scene();
    e.dispatch(Command::AddInstancerOperator {
        item: rep,
        kind: Box::new(OpKind::Transform(TransformOp::default())),
    })
    .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        doc["version"],
        operandi_core::scene_features::version_of("point_stream").unwrap()
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let kind = back.item(g).unwrap().generator.as_ref().unwrap().kind;
    assert_eq!(kind, GeneratorKind::Array);
    assert_eq!(
        back.item(g).unwrap().generator.as_ref().unwrap().array,
        e.scene.item(g).unwrap().generator.as_ref().unwrap().array
    );
    // Bad settings are refused.
    let op = point_op::operator_chain(&e.scene, rep).0[0];
    assert!(set_op(&mut e, op, |o| o.strength = f64::NAN).is_err());
    assert!(set_op(&mut e, op, |o| o.input = op).is_err());
    assert!(
        ArrayLayout {
            count: [MAX_COUNT + 1, 1, 1],
            ..Default::default()
        }
        .validate()
        .is_err()
    );
}
