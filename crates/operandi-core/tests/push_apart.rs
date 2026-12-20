//! Push Apart items between a generator and an Instancer (RP2-Q07,
//! provisional). Acceptance criteria:
//!
//! 1. Add Item > Push Apart makes an empty Push Apart (one undo step,
//!    script key "operator.pushApart"); until an Instancer reads it, its
//!    input's points pass through unchanged.
//! 2. Push Apart mode: no two copies overlap afterwards (Remove Leftovers
//!    on), points from a Surface Generator stay on its surface, and more
//!    copies are kept than Remove Overlaps keeps.
//! 3. Remove Overlaps mode moves no point, only drops; the same settings
//!    always give the same points.
//! 4. Footprint keeps more tall copies than Sphere; Detailed keeps more
//!    long thin copies than Sphere.
//! 5. Moving the source mesh's item moves the solved copies as one (stable
//!    in animation).
//! 6. Settings save, reopen, undo and redo; bad settings, itself or a loop
//!    as Input are refused.
//! 7. Freezing the Instancer keeps the Push Apart and its generator.
use glam::{DMat4, DVec3};
use operandi_core::duplication::generator::Generator;
use operandi_core::duplication::point_set;
use operandi_core::duplication::push_apart::{self, Mode, PushApart, Shape};
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;
use std::collections::BTreeMap;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A 4 x 2 m quad on the ground.
fn ground() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(0., 0., 2.),
            DVec3::new(4., 0., 2.),
            DVec3::new(4., 0., 0.),
        ],
        faces: vec![face(&[0, 1, 2, 3])].into(),
        ..Default::default()
    }
}

struct Ids {
    proto: u64,
    ground: u64,
    generator: u64,
    push: u64,
    rep: u64,
}

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A 0.2 m box prototype, the ground, a Surface Generator on it at 0.1 m,
/// a Push Apart reading the generator and an Instancer reading that.
fn scene() -> (Editor, Ids) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    e.dispatch(Command::NewMesh).unwrap();
    let ground_id = e.scene.active().unwrap().id;
    e.scene.item_mut(ground_id).unwrap().mesh = ground().into();
    let generator = add(&mut e, item_list::AddItemKind::SurfaceGenerator);
    e.dispatch(Command::SetGenerator {
        item: generator,
        settings: Box::new(Generator {
            source: ground_id,
            ..Default::default()
        }),
    })
    .unwrap();
    let push = add(&mut e, item_list::AddItemKind::PushApart);
    set_push(
        &mut e,
        push,
        PushApart {
            input: generator,
            ..Default::default()
        },
    )
    .unwrap();
    let rep = add(&mut e, item_list::AddItemKind::Replicator);
    set_rep(
        &mut e,
        rep,
        Replicator {
            point_source: push,
            prototype: proto,
            ..Default::default()
        },
    );
    e.history.undo.clear();
    (
        e,
        Ids {
            proto,
            ground: ground_id,
            generator,
            push,
            rep,
        },
    )
}

fn push_settings(e: &Editor, id: u64) -> PushApart {
    e.scene
        .item(id)
        .unwrap()
        .push_apart
        .as_deref()
        .unwrap()
        .clone()
}

fn set_push(e: &mut Editor, id: u64, s: PushApart) -> Result<()> {
    e.dispatch(Command::SetPushApart {
        item: id,
        settings: Box::new(s),
    })
}

fn set_rep(e: &mut Editor, rep: u64, s: Replicator) {
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
    .unwrap();
}

fn edit_push(e: &mut Editor, ids: &Ids, f: impl FnOnce(&mut PushApart)) {
    let mut s = push_settings(e, ids.push);
    f(&mut s);
    set_push(e, ids.push, s).unwrap();
}

fn by_id(e: &Editor, rep: u64) -> BTreeMap<u64, DMat4> {
    replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.world))
        .collect()
}

/// The generator's own points by id (what comes into the Push Apart).
fn input_points(e: &Editor, ids: &Ids) -> BTreeMap<u64, DVec3> {
    let set = point_set::of_item(&e.scene, ids.generator, usize::MAX).unwrap();
    set.ids
        .iter()
        .zip(&set.positions)
        .map(|(id, p)| (*id, set.world.transform_point3(*p)))
        .collect()
}

/// The closest two copies' distance (their box centres).
fn closest(copies: &BTreeMap<u64, DMat4>) -> f64 {
    let p: Vec<DVec3> = copies.values().map(|m| m.w_axis.truncate()).collect();
    let mut best = f64::INFINITY;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            best = best.min(p[i].distance(p[j]));
        }
    }
    best
}

/// The bounding sphere radius of the 0.2 m box.
fn radius() -> f64 {
    DVec3::splat(0.1).length()
}

#[test]
fn add_item_makes_a_push_apart_that_passes_points_until_read() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    let id = add(&mut e, item_list::AddItemKind::PushApart);
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, "Push Apart");
    assert!(!item.is_mesh());
    assert_eq!(item.push_apart.as_deref(), Some(&PushApart::default()));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).is_some());
    assert_eq!(
        item_list::AddItemKind::from_key("operator.pushApart"),
        Some(item_list::AddItemKind::PushApart)
    );

    // No Instancer reads it: points pass as they come.
    let (mut e, ids) = scene();
    let mut s = Replicator {
        point_source: ids.generator,
        prototype: ids.proto,
        ..Default::default()
    };
    set_rep(&mut e, ids.rep, s.clone());
    let passed = point_set::of_item(&e.scene, ids.push, usize::MAX).unwrap();
    let raw = point_set::of_item(&e.scene, ids.generator, usize::MAX).unwrap();
    assert_eq!(passed, raw);
    s.point_source = ids.push;
    set_rep(&mut e, ids.rep, s);
    assert!(
        point_set::of_item(&e.scene, ids.push, usize::MAX)
            .unwrap()
            .len()
            < raw.len()
    );
}

#[test]
fn pushed_copies_dont_overlap_and_stay_on_the_surface() {
    let (mut e, ids) = scene();
    let raw = input_points(&e, &ids);
    let pushed = by_id(&e, ids.rep);
    assert!(!pushed.is_empty());
    assert!(pushed.len() < raw.len());
    assert!(
        closest(&pushed) >= 2. * radius() - 1e-9,
        "closest {} vs {}",
        closest(&pushed),
        2. * radius()
    );
    let mut moved = 0;
    for (id, m) in &pushed {
        let p = m.w_axis.truncate();
        assert!(p.y.abs() < 1e-9, "on the ground plane: {p}");
        if raw[id].distance(p) > 1e-9 {
            moved += 1;
        }
    }
    assert!(moved > 0, "Push Apart moves points");
    assert!(replicator::has_stable_ids(&e.scene, ids.rep));

    // Remove Overlaps keeps fewer and moves none.
    edit_push(&mut e, &ids, |s| s.mode = Mode::RemoveOverlaps);
    let removed = by_id(&e, ids.rep);
    assert!(
        removed.len() < pushed.len(),
        "{} vs {}",
        removed.len(),
        pushed.len()
    );
    assert!(closest(&removed) >= 2. * radius() - 1e-9);
    for (id, m) in &removed {
        assert!(raw[id].distance(m.w_axis.truncate()) < 1e-9);
    }
}

#[test]
fn the_same_settings_give_the_same_points() {
    let (mut e, ids) = scene();
    let first = by_id(&e, ids.rep);
    // Another solve (a different Padding) and back: nothing remembered
    // changes the answer.
    edit_push(&mut e, &ids, |s| s.padding = 0.05);
    let padded = by_id(&e, ids.rep);
    assert!(padded.len() < first.len());
    assert!(closest(&padded) >= 2. * radius() + 0.05 - 1e-9);
    edit_push(&mut e, &ids, |s| s.padding = 0.);
    assert_eq!(by_id(&e, ids.rep), first);
    // A fresh scene solves to the same points.
    let (e2, ids2) = scene();
    assert_eq!(by_id(&e2, ids2.rep), first);
}

#[test]
fn footprint_and_detailed_fit_tall_and_thin_copies_closer() {
    let (mut e, ids) = scene();
    edit_push(&mut e, &ids, |s| s.mode = Mode::RemoveOverlaps);
    // A tall post: 0.1 x 1 x 0.1 m.
    e.scene.item_mut(ids.proto).unwrap().mesh =
        Mesh::box_mesh(DVec3::new(0., 0.5, 0.), DVec3::new(0.1, 1., 0.1), 0)
            .unwrap()
            .into();
    let sphere = by_id(&e, ids.rep).len();
    edit_push(&mut e, &ids, |s| s.shape = Shape::Footprint);
    let footprint = by_id(&e, ids.rep).len();
    assert!(footprint > 4 * sphere, "{footprint} vs {sphere}");

    // A long thin rod along X: 1 x 0.05 x 0.05 m.
    e.scene.item_mut(ids.proto).unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::new(1., 0.05, 0.05), 0)
            .unwrap()
            .into();
    edit_push(&mut e, &ids, |s| s.shape = Shape::Sphere);
    let sphere = by_id(&e, ids.rep).len();
    edit_push(&mut e, &ids, |s| s.shape = Shape::Detailed);
    let detailed = by_id(&e, ids.rep).len();
    assert!(detailed > sphere, "{detailed} vs {sphere}");
}

#[test]
fn moving_the_source_moves_the_solved_copies_as_one() {
    let (mut e, ids) = scene();
    let before = by_id(&e, ids.rep);
    e.scene.item_mut(ids.ground).unwrap().transform.translation = DVec3::new(3., 1., -2.);
    e.scene.item_mut(ids.ground).unwrap().transform.rotation = DVec3::new(0., 0.4, 0.);
    let world = e.scene.world_matrix(ids.ground).unwrap();
    let after = by_id(&e, ids.rep);
    assert_eq!(
        after.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
    for (id, m) in &after {
        let back = world.inverse() * *m;
        assert!(
            back.abs_diff_eq(before[id], 1e-9),
            "copy {id} moved with the ground: {back:?} vs {:?}",
            before[id]
        );
    }
}

#[test]
fn settings_save_reopen_undo_and_redo() {
    let (mut e, ids) = scene();
    edit_push(&mut e, &ids, |s| {
        s.shape = Shape::Detailed;
        s.mode = Mode::RemoveOverlaps;
        s.padding = 0.02;
        s.iterations = 7;
        s.remove_leftovers = false;
    });
    let saved = push_settings(&e, ids.push);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    // Its generator carries Max Points (#1168, version 120).
    assert_eq!(doc["version"], 120);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        push_settings(&e, ids.push),
        PushApart {
            input: ids.generator,
            ..Default::default()
        }
    );
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(push_settings(&e, ids.push), saved);
}

#[test]
fn bad_settings_and_loops_are_refused() {
    let (mut e, ids) = scene();
    let before = push_settings(&e, ids.push);
    for bad in [-1., f64::NAN, f64::INFINITY] {
        let mut s = before.clone();
        s.padding = bad;
        assert!(set_push(&mut e, ids.push, s).is_err(), "padding {bad}");
    }
    for bad in [0, push_apart::MAX_ITERATIONS + 1] {
        let mut s = before.clone();
        s.iterations = bad;
        assert!(set_push(&mut e, ids.push, s).is_err(), "iterations {bad}");
    }
    for input in [ids.push, ids.rep, 987_654] {
        let mut s = before.clone();
        s.input = input;
        assert!(set_push(&mut e, ids.push, s).is_err(), "input {input}");
    }
    // A second Push Apart reading the first can't feed the first.
    let second = add(&mut e, item_list::AddItemKind::PushApart);
    set_push(
        &mut e,
        second,
        PushApart {
            input: ids.push,
            ..Default::default()
        },
    )
    .unwrap();
    let mut s = before.clone();
    s.input = second;
    assert!(set_push(&mut e, ids.push, s).is_err(), "a loop");
    assert!(
        set_push(&mut e, ids.rep, before.clone()).is_err(),
        "not a Push Apart"
    );
    assert_eq!(push_settings(&e, ids.push), before);
}

#[test]
fn freezing_the_instancer_keeps_the_push_apart_and_generator() {
    let (mut e, ids) = scene();
    e.dispatch(Command::SelectItem(Some(ids.rep))).unwrap();
    e.dispatch(Command::FreezeReplicator).unwrap();
    assert!(e.scene.item(ids.rep).is_none(), "the frozen one is gone");
    assert!(
        e.scene
            .item(ids.push)
            .is_some_and(|i| i.push_apart.is_some())
    );
    assert!(
        e.scene
            .item(ids.generator)
            .is_some_and(|i| i.generator.is_some())
    );
}

#[test]
fn removing_points_preserves_replica_member_map_choices() {
    let (mut e, ids) = scene();
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    let mesh = e.scene.item(ids.proto).unwrap().mesh.clone();
    e.scene.item_mut(second).unwrap().mesh = mesh;
    let cloud = &mut e.scene.item_mut(ids.ground).unwrap().mesh;
    cloud.vertices = vec![DVec3::ZERO, DVec3::ZERO, DVec3::X * 2.];
    cloud.faces.clear();
    cloud.attributes.typed_maps.insert(
        replicator::MEMBER_MAP.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: [(0, vec![0.]), (1, vec![0.]), (2, vec![1.])].into(),
            corners: Vec::new(),
        },
    );
    edit_push(&mut e, &ids, |settings| {
        settings.input = ids.ground;
        settings.mode = Mode::RemoveOverlaps;
    });
    set_rep(
        &mut e,
        ids.rep,
        Replicator {
            point_source: ids.push,
            prototype: ids.proto,
            variants: [ids.proto, second]
                .map(|item| replicator::Variant {
                    item,
                    ..Default::default()
                })
                .into(),
            pick: replicator::VariantPick::PointMap,
            ..Default::default()
        },
    );
    let copies: Vec<_> = replicator::copies(&e.scene, ids.rep, false)
        .into_iter()
        .map(|copy| (copy.id, copy.source))
        .collect();
    assert_eq!(copies, [(0, ids.proto), (2, second)]);
}
