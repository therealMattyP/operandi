//! Replicators (G8 Replica family, RP-1..RP-5). Acceptance criteria:
//!
//! 1. Replica Array 3 x 1 x 2 (X offset 2 m): a group, a hidden point
//!    cloud of 5 points and a Replicator; the original unchanged and still
//!    selected.
//! 2. Replica Radial Array 4: 3 points at the pivot, copies turned 90°,
//!    180°, 270° about Y.
//! 3. Random rotation repeats from the Seed, also after save and reopen.
//! 4. One undo removes the whole Replicator.
//! 5. Freeze Replicator: N − 1 instances in the group at the same places,
//!    the Replicator and cloud gone.
//! 6. Nothing to copy is refused with "Select an item to instance".
//! 7. The copies are kept between evaluations of an unchanged scene (the
//!    same item list, stamp and all) and made again after any change to
//!    the items or the time; the selection is always the scene's own.
use glam::{DMat4, DVec3};
use operandi_core::evaluate::Purpose;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

fn editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().name = "proto".into();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.5), 0)
        .unwrap()
        .into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.history.undo.clear();
    e
}

fn run(e: &mut Editor, tool: Tool, set: impl FnOnce(&mut DuplicateParameters)) -> Result<()> {
    e.dispatch(Command::Activate(tool))?;
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.duplicate.copier = Some(operandi_core::duplicate_copier::Copier::Replica);
    set(&mut p.duplicate);
    p.duplicate.placed = true;
    e.session.tweak_held = true;
    let r = e.dispatch(Command::Preview(p));
    e.end_tweak();
    e.dispatch(Command::Drop)?;
    r
}

fn rep_id(e: &Editor) -> u64 {
    e.scene
        .items
        .iter()
        .find(|i| i.replicator.is_some())
        .unwrap()
        .id
}

fn cloud(e: &Editor) -> &Item {
    let rep = e.scene.item(rep_id(e)).unwrap();
    e.scene
        .item(rep.replicator.as_ref().unwrap().point_source)
        .unwrap()
}

/// The copies the evaluated scene shows, as world matrices.
fn shown_copies(e: &Editor, purpose: Purpose) -> Vec<DMat4> {
    let s = e.evaluated(purpose);
    s.items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id).is_some())
        .map(|i| s.world_matrix(i.id).unwrap())
        .collect()
}

#[test]
fn replica_array_makes_a_group_a_hidden_cloud_and_a_replicator() {
    let mut e = editor();
    let proto = e.scene.items[0].clone();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 2];
        d.array.offset = DVec3::new(2., 1., 1.);
    })
    .unwrap();
    assert_eq!(e.scene.items.len(), 4, "the original and three new items");
    let names: Vec<&str> = e.scene.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "proto",
            "proto Instancer",
            "proto (Point Cloud)",
            "proto (Instancer)"
        ]
    );
    let group = &e.scene.items[1];
    assert!(group.is_group_locator() && group.parent.is_none());
    let c = cloud(&e);
    assert!(!c.visible, "the cloud is hidden");
    assert_eq!(c.parent, Some(group.id));
    assert!(c.mesh.faces.is_empty());
    let mut points = c.mesh.vertices.clone();
    points.sort_by(|a, b| (a.z, a.x).partial_cmp(&(b.z, b.x)).unwrap());
    let want = [
        DVec3::new(2., 0., 0.),
        DVec3::new(4., 0., 0.),
        DVec3::new(0., 0., 1.),
        DVec3::new(2., 0., 1.),
        DVec3::new(4., 0., 1.),
    ];
    assert_eq!(points.len(), 5);
    for (p, w) in points.iter().zip(want) {
        assert!(p.abs_diff_eq(w, 1e-9), "{p} vs {w}");
    }
    let rep = e.scene.item(rep_id(&e)).unwrap();
    assert_eq!(rep.parent, Some(group.id));
    assert_eq!(rep.replicator.as_ref().unwrap().prototype, proto.id);
    assert_eq!(e.scene.items[0], proto, "the original is unchanged");
    assert_eq!(e.scene.selection.item, Some(proto.id), "and stays selected");
    // The evaluated scene shows 5 copies; the document has no copy items.
    assert_eq!(shown_copies(&e, Purpose::Final).len(), 5);
}

#[test]
fn replica_radial_array_turns_each_copy() {
    let mut e = editor();
    run(&mut e, Tool::RadialArray, |d| d.radial.circle.count = 4).unwrap();
    let c = cloud(&e);
    assert_eq!(c.mesh.vertices.len(), 3);
    assert!(
        c.mesh.vertices.iter().all(|p| p.length() < 1e-9),
        "all at the pivot"
    );
    let mut angles: Vec<f64> = shown_copies(&e, Purpose::Final)
        .iter()
        .map(|w| {
            let x = w.transform_vector3(DVec3::X);
            // Turn about Y: X goes to (cos, 0, -sin).
            assert!(x.y.abs() < 1e-9);
            (-x.z).atan2(x.x).to_degrees().rem_euclid(360.)
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    for (a, want) in angles.iter().zip([90., 180., 270.]) {
        assert!((a - want).abs() < 1e-6, "{angles:?}");
    }
}

#[test]
fn random_rotation_repeats_after_save_and_reopen() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| d.array.count = [4, 1, 1]).unwrap();
    let id = rep_id(&e);
    let mut settings = (**e.scene.item(id).unwrap().replicator.as_ref().unwrap()).clone();
    settings.random_rotation = DVec3::new(0., 180., 0.);
    settings.seed = 7;
    e.dispatch(Command::SetReplicator {
        item: id,
        settings: Box::new(settings),
    })
    .unwrap();
    let before = shown_copies(&e, Purpose::Final);
    assert!(
        before
            .iter()
            .any(|w| !w.transform_vector3(DVec3::X).abs_diff_eq(DVec3::X, 1e-6)),
        "the copies turn"
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("\"version\": 58"));
    let back = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(back.scene, e.scene);
    let after = shown_copies(&back, Purpose::Final);
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert!(a.abs_diff_eq(*b, 1e-12));
    }
}

#[test]
fn one_undo_removes_the_whole_replicator() {
    let mut e = editor();
    let start = e.scene.items.clone();
    run(&mut e, Tool::Array, |d| d.array.count = [3, 1, 1]).unwrap();
    let after = e.scene.clone();
    assert_eq!(e.scene.items.len(), 4);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, start);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
}

#[test]
fn freeze_replicator_makes_instances_in_the_group() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 2];
        d.array.offset = DVec3::new(2., 1., 1.);
    })
    .unwrap();
    let shown = shown_copies(&e, Purpose::Final);
    let proto = e.scene.items[0].id;
    let group = e.scene.items[1].id;
    e.scene.select_item(Some(rep_id(&e)));
    e.dispatch(Command::FreezeReplicator).unwrap();
    assert!(e.scene.items.iter().all(|i| i.replicator.is_none()));
    let instances: Vec<&Item> = e
        .scene
        .items
        .iter()
        .filter(|i| i.instance_of == Some(proto))
        .collect();
    assert_eq!(instances.len(), 5, "N − 1 instances for N = 6 copies");
    assert!(instances.iter().all(|i| i.parent == Some(group)));
    assert_eq!(e.scene.items.len(), 2 + 5, "original, group and instances");
    for (inst, want) in instances.iter().zip(&shown) {
        let w = e.scene.world_matrix(inst.id).unwrap();
        assert!(w.abs_diff_eq(*want, 1e-9));
    }
    assert_eq!(e.scene.selection.item, Some(group));
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.items.iter().any(|i| i.replicator.is_some()));
}

#[test]
fn a_replica_tool_with_nothing_to_copy_is_refused() {
    let mut e = Editor::default();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let r = e.dispatch(Command::Activate(Tool::Array));
    if r.is_ok() {
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.duplicate.copier = Some(operandi_core::duplicate_copier::Copier::Replica);
        p.duplicate.placed = true;
        let err = e.dispatch(Command::Preview(p)).unwrap_err();
        assert!(err.contains("Select an item to instance"), "{err}");
    }
    assert!(e.scene.items.iter().all(|i| i.replicator.is_none()));
}

#[test]
fn density_shares_and_settings_validate() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| d.array.count = [10, 1, 10]).unwrap();
    let id = rep_id(&e);
    let mut s: Replicator = (**e.scene.item(id).unwrap().replicator.as_ref().unwrap()).clone();
    s.density = 50.;
    s.display_density = 10.;
    e.dispatch(Command::SetReplicator {
        item: id,
        settings: Box::new(s.clone()),
    })
    .unwrap();
    let render = shown_copies(&e, Purpose::Final).len();
    let display = shown_copies(&e, Purpose::Display { base_edit: None }).len();
    assert!((30..70).contains(&render), "{render} of 99 render");
    assert!(display < 25, "{display} of 99 drawn");
    s.density = 150.;
    assert!(
        e.dispatch(Command::SetReplicator {
            item: id,
            settings: Box::new(s),
        })
        .is_err()
    );
}

/// RP-7 Mesh Paint Replica: one stroke makes one Replicator with a point
/// per dab, its prototype the background mesh (later strokes:
/// mesh_paint_instancer.rs).
#[test]
fn mesh_paint_replica_makes_one_replicator() {
    use operandi_core::mesh_paint::*;
    let mut e = Editor::default();
    e.dispatch(Command::InsertUnit {
        tool: Tool::Box,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    e.dispatch(Command::InsertShapeUnit(
        UnitShape::Plane,
        UnitDestination::NewMesh,
    ))
    .unwrap();
    let cube = e.scene.items[1].id;
    let steps = e.history.undo.len();
    let stroke = |points: Vec<PaintPoint>| {
        Command::MeshPaint(Box::new(MeshPaintStroke {
            settings: MeshPaintSettings {
                replicas: true,
                mode: PaintMode::Drop,
                ..Default::default()
            },
            points,
            seed: 7,
            view_up: DVec3::Y,
            brush_world: 0.5,
        }))
    };
    let at = |x: f64| PaintPoint::at(DVec3::new(x, 0., 0.), DVec3::Y);
    e.dispatch(stroke(vec![at(0.1), at(0.2), at(0.3)])).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Mesh Paint Instancer");
    let reps: Vec<&Item> = e
        .scene
        .items
        .iter()
        .filter(|i| i.replicator.is_some())
        .collect();
    assert_eq!(reps.len(), 1);
    assert_eq!(reps[0].replicator.as_ref().unwrap().prototype, cube);
    let copies = shown_copies(&e, Purpose::Final);
    assert!(
        !copies.is_empty() && copies.len() <= 3,
        "{} copies",
        copies.len()
    );
    assert_eq!(cloud(&e).mesh.vertices.len(), copies.len());
    // The first copy sits on its dab, as Mesh Paint Instance places it.
    assert!(
        copies
            .iter()
            .any(|w| (w.transform_point3(DVec3::ZERO).y).abs() < 1e-9)
    );
}

/// Hidden-limits A4: a Replicator past its copy limit says how many points
/// get no copy instead of dropping them silently.
#[test]
fn copies_left_out_counts_the_points_past_the_limit() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| d.array.count = [3, 1, 2]).unwrap();
    let rep = rep_id(&e);
    assert_eq!(replicator::copies_left_out(&e.scene, rep), 0);
    assert_eq!(
        replicator::copies_left_out(&e.scene, 999),
        0,
        "not an Instancer"
    );
}

/// Opt-in (about 400 MB): a cloud three points over the limit.
/// `cargo test --locked --workspace -- replicator::copies_left_out_past --ignored`
#[test]
#[ignore]
fn copies_left_out_past_the_real_limit() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| d.array.count = [3, 1, 2]).unwrap();
    let rep = rep_id(&e);
    let cloud_id = cloud(&e).id;
    let item = e.scene.items.iter_mut().find(|i| i.id == cloud_id).unwrap();
    item.mesh.vertices = vec![DVec3::ZERO; replicator::MAX_COPIES + 3];
    assert_eq!(replicator::copies_left_out(&e.scene, rep), 3);
}

/// Bridges (operandi.scene.snapshot) get a Replicator's copies as one
/// scatter per source mesh, not as one mesh each.
#[test]
fn the_scene_snapshot_gives_a_replicator_as_a_scatter() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 2];
        d.array.offset = DVec3::new(2., 1., 1.);
    })
    .unwrap();
    let text = query_editor_line(&e, "operandi.scene.snapshot");
    let s: serde_json::Value = serde_json::from_str(&text).unwrap();
    let scatters = s["scatters"].as_array().unwrap();
    assert_eq!(scatters.len(), 1);
    let proto = e.scene.items[0].id;
    assert_eq!(scatters[0]["source"], serde_json::json!(proto));
    assert_eq!(scatters[0]["matrices"].as_array().unwrap().len(), 5);
    let meshes = s["meshes"].as_array().unwrap();
    assert!(
        meshes
            .iter()
            .all(|m| replicator::copy_replicator(m["id"].as_u64().unwrap()).is_none()),
        "no copy is listed as a mesh"
    );
}

fn query_editor_line(e: &Editor, name: &str) -> String {
    operandi_core::scene_snapshot::answer(e, name, &serde_json::Map::new())
        .expect("a query")
        .expect("answered")
}

/// Issue #134: Add Item > Instancer makes an empty Replicator, alone
/// selected, one undo step; it shows nothing until Point Source and
/// Prototype are picked, and save/reopen keeps it.
#[test]
fn add_item_makes_an_empty_instancer() {
    let mut e = editor();
    let proto = e.scene.items[0].id;
    e.dispatch(Command::AddItem(item_list::AddItemKind::Replicator))
        .unwrap();
    assert_eq!(e.scene.items.len(), 2);
    let rep = rep_id(&e);
    let item = e.scene.item(rep).unwrap();
    assert_eq!(item.name, "Instancer");
    assert!(!item.is_mesh());
    assert_eq!(item.replicator.as_deref(), Some(&Replicator::default()));
    assert_eq!(e.scene.selection.item, Some(rep), "alone selected");
    assert!(
        shown_copies(&e, Purpose::Final).is_empty(),
        "nothing picked"
    );

    // Undo takes it away; redo brings it back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), 1);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(rep_id(&e), rep);

    // A cloud of two points and the prototype picked: two copies.
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = replicator::cloud(&[
        Transform::default(),
        Transform {
            translation: DVec3::X * 3.,
            ..Default::default()
        },
    ])
    .into();
    let settings = Replicator {
        point_source: cloud,
        prototype: proto,
        ..Default::default()
    };
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(settings.clone()),
    })
    .unwrap();
    assert_eq!(shown_copies(&e, Purpose::Final).len(), 2);

    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.item(rep).unwrap().replicator.as_deref(),
        Some(&settings)
    );
    // An empty one saves and reopens too.
    e.dispatch(Command::AddItem(item_list::AddItemKind::Replicator))
        .unwrap();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.items.iter().filter(|i| i.replicator.is_some()).count(),
        2
    );
}

// ------------------------------------------------ stable instance ids

/// A Replicator of 3 x 1 x 3 with random rotation and scale.
fn random_replicator(e: &mut Editor) -> u64 {
    run(e, Tool::Array, |d| d.array.count = [3, 1, 3]).unwrap();
    let id = rep_id(e);
    let mut s = (**e.scene.item(id).unwrap().replicator.as_ref().unwrap()).clone();
    s.random_rotation = DVec3::new(30., 180., 10.);
    s.random_scale = DVec3::splat(40.);
    s.random_position = DVec3::splat(0.25);
    e.dispatch(Command::SetReplicator {
        item: id,
        settings: Box::new(s),
    })
    .unwrap();
    id
}

/// Each copy's world matrix by instance id.
fn by_id(e: &Editor, rep: u64) -> std::collections::BTreeMap<u64, DMat4> {
    replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.world))
        .collect()
}

/// `mesh` without point `gone`, its typed maps following the points.
fn without_point(mesh: &Mesh, gone: u32) -> Mesh {
    let mut out = mesh.clone();
    out.vertices.remove(gone as usize);
    for map in out.attributes.typed_maps.values_mut() {
        map.points = std::mem::take(&mut map.points)
            .into_iter()
            .filter(|(v, _)| *v != gone)
            .map(|(v, x)| (if v > gone { v - 1 } else { v }, x))
            .collect();
    }
    out
}

fn set_cloud(e: &mut Editor, mesh: Mesh) {
    let c = cloud(e).id;
    e.scene.item_mut(c).unwrap().mesh = mesh.into();
}

#[test]
fn a_new_cloud_numbers_its_points() {
    let mut e = editor();
    let rep = random_replicator(&mut e);
    let mesh: &Mesh = &cloud(&e).mesh;
    assert!(mesh.attributes.typed_maps.contains_key(replicator::ID_MAP));
    assert_eq!(replicator::point_ids(mesh), (0..8).collect::<Vec<u64>>());
    assert!(replicator::has_stable_ids(&e.scene, rep));
}

#[test]
fn deleting_a_point_leaves_the_other_copies_as_they_were() {
    let mut e = editor();
    let rep = random_replicator(&mut e);
    let before = by_id(&e, rep);
    let mesh: Mesh = (*cloud(&e).mesh).clone();
    set_cloud(&mut e, without_point(&mesh, 2));
    let after = by_id(&e, rep);
    assert_eq!(after.len(), before.len() - 1);
    assert!(!after.contains_key(&2));
    for (id, w) in &after {
        assert!(w.abs_diff_eq(before[id], 1e-12), "copy {id} moved");
    }
    // The evaluated scene keeps each copy's id with its instance.
    let s = e.evaluated(Purpose::Final);
    assert!(s.item(replicator::copy_id(rep, 7)).is_some());
    assert!(s.item(replicator::copy_id(rep, 2)).is_none());
}

#[test]
fn without_ids_a_deleted_point_reshuffles_the_rest() {
    // The behaviour stable ids fix, kept as a check that the index
    // fallback still works as before.
    let mut e = editor();
    let rep = random_replicator(&mut e);
    let mut mesh: Mesh = (*cloud(&e).mesh).clone();
    mesh.attributes.typed_maps.remove(replicator::ID_MAP);
    set_cloud(&mut e, mesh.clone());
    assert!(!replicator::has_stable_ids(&e.scene, rep));
    let before = by_id(&e, rep);
    set_cloud(&mut e, without_point(&mesh, 2));
    let after = by_id(&e, rep);
    // Point 3 is now index 2 and takes index 2's random values.
    assert!(!after[&2].abs_diff_eq(before[&3], 1e-9));
}

#[test]
fn an_old_cloud_evaluates_as_before() {
    let mut e = editor();
    let rep = random_replicator(&mut e);
    let with = by_id(&e, rep);
    let mut mesh: Mesh = (*cloud(&e).mesh).clone();
    mesh.attributes.typed_maps.remove(replicator::ID_MAP);
    set_cloud(&mut e, mesh);
    let without = by_id(&e, rep);
    assert_eq!(with.len(), without.len());
    for (id, w) in &with {
        assert!(w.abs_diff_eq(without[id], 1e-12));
    }
}

#[test]
fn density_keeps_each_copy_where_it_was() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| d.array.count = [10, 1, 10]).unwrap();
    let rep = rep_id(&e);
    let mut s = (**e.scene.item(rep).unwrap().replicator.as_ref().unwrap()).clone();
    s.random_rotation = DVec3::splat(90.);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s.clone()),
    })
    .unwrap();
    let all = by_id(&e, rep);
    s.density = 40.;
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
    .unwrap();
    let some = by_id(&e, rep);
    assert!(some.len() < all.len());
    for (id, w) in &some {
        assert!(w.abs_diff_eq(all[id], 1e-12));
    }
    // Evaluated ids follow instance ids, not the running count.
    let shown = e.evaluated(Purpose::Final);
    for id in some.keys() {
        assert!(shown.item(replicator::copy_id(rep, *id as usize)).is_some());
    }
}

#[test]
fn duplicated_and_missing_ids_get_fresh_ones() {
    let mut mesh = replicator::cloud(&vec![Transform::default(); 4]);
    let map = mesh
        .attributes
        .typed_maps
        .get_mut(replicator::ID_MAP)
        .unwrap();
    map.points = [(0, vec![0.]), (1, vec![0.]), (2, vec![5.])]
        .into_iter()
        .collect();
    assert_eq!(replicator::point_ids(&mesh), vec![0, 6, 5, 7]);
    let fixed = replicator::with_ids(&mesh).unwrap();
    assert_eq!(replicator::point_ids(&fixed), vec![0, 6, 5, 7]);
    assert!(replicator::with_ids(&fixed).is_none());
}

#[test]
fn assign_instance_ids_writes_the_map_in_one_undo_step() {
    let mut e = editor();
    let rep = random_replicator(&mut e);
    let mut mesh: Mesh = (*cloud(&e).mesh).clone();
    mesh.attributes.typed_maps.remove(replicator::ID_MAP);
    set_cloud(&mut e, mesh);
    e.scene.select_item(Some(rep));
    e.history.undo.clear();
    e.dispatch(Command::AssignReplicaIds).unwrap();
    assert!(replicator::has_stable_ids(&e.scene, rep));
    assert_eq!(e.history.undo.len(), 1);
    // Again: nothing to do, no undo step.
    e.dispatch(Command::AssignReplicaIds).unwrap();
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(!replicator::has_stable_ids(&e.scene, rep));
}

// ------------------------------------------------ convert to instancer

fn add_mesh(e: &mut Editor, name: &str, mesh: Mesh, transform: Transform) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = mesh.into();
    item.transform = transform;
    item.id
}

fn world_points(e: &Editor, id: u64) -> Vec<DVec3> {
    let w = e.scene.world_matrix(id).unwrap();
    e.scene
        .item(id)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|p| w.transform_point3(*p))
        .collect()
}

#[test]
fn convert_to_instancer_keeps_every_copy_in_place() {
    let mut e = editor();
    let proto = e.scene.items[0].id;
    let base: Mesh = (*e.scene.item(proto).unwrap().mesh).clone();
    // Baked: turned and moved in the vertices, the item at the origin.
    let baked_m = DMat4::from_translation(DVec3::new(3., 1., 0.)) * DMat4::from_rotation_y(0.8);
    let mut baked = base.clone();
    for v in &mut baked.vertices {
        *v = baked_m.transform_point3(*v);
    }
    let a = add_mesh(&mut e, "baked", baked, Transform::default());
    // Placed by the item, scaled 2x.
    let b = add_mesh(
        &mut e,
        "placed",
        base.clone(),
        Transform {
            translation: DVec3::new(-2., 0., 4.),
            rotation: DVec3::new(0.3, 0., 1.0),
            scale: DVec3::splat(2.),
            zxy: false,
            order: None,
            shear: DVec3::ZERO,
        },
    );
    // Mirrored, and a different shape: both stay.
    let mut mirrored = base.clone();
    for v in &mut mirrored.vertices {
        v.x = -v.x - 5.;
    }
    let m = add_mesh(&mut e, "mirrored", mirrored, Transform::default());
    let other = add_mesh(
        &mut e,
        "other",
        Mesh::box_mesh(DVec3::ZERO, DVec3::new(0.5, 1., 0.5), 0).unwrap(),
        Transform::default(),
    );
    let expect_a = world_points(&e, a);
    let expect_b = world_points(&e, b);
    e.scene.select_item(Some(proto));
    e.scene.selection.also = vec![a, b, m, other].into();
    e.history.undo.clear();
    e.dispatch(Command::ConvertToReplicator).unwrap();
    assert!(e.scene.item(a).is_none() && e.scene.item(b).is_none());
    assert!(e.scene.item(m).is_some() && e.scene.item(other).is_some());
    let rep = rep_id(&e);
    assert_eq!(e.scene.selection.item, Some(rep));
    assert_eq!(e.history.undo.len(), 1);
    let copies = replicator::copies(&e.scene, rep, false);
    assert_eq!(copies.len(), 2);
    let local = &e.scene.item(proto).unwrap().mesh.vertices.clone();
    for (copy, expect) in copies.iter().zip([&expect_a, &expect_b]) {
        for (p, q) in local.iter().zip(expect) {
            assert!(copy.world.transform_point3(*p).abs_diff_eq(*q, 1e-9));
        }
    }
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(a).is_some() && e.scene.items.iter().all(|i| i.replicator.is_none()));
}

#[test]
fn convert_to_instancer_with_no_copies_is_refused() {
    let mut e = editor();
    let proto = e.scene.items[0].id;
    let other = add_mesh(
        &mut e,
        "other",
        Mesh::box_mesh(DVec3::ZERO, DVec3::new(0.5, 1., 0.5), 0).unwrap(),
        Transform::default(),
    );
    e.scene.select_item(Some(proto));
    e.scene.selection.also = vec![other].into();
    let err = e.dispatch(Command::ConvertToReplicator).unwrap_err();
    assert!(err.contains("other: a different shape"), "{err}");
}

// ------------------------------------------------ weighted variants

/// A 40 x 1 x 25 Replicator (999 copies) and two more meshes.
fn variant_scene() -> (Editor, u64, [u64; 3]) {
    let mut e = editor();
    let proto = e.scene.items[0].id;
    run(&mut e, Tool::Array, |d| d.array.count = [40, 1, 25]).unwrap();
    let rep = rep_id(&e);
    let small = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.25), 0).unwrap();
    let b = add_mesh(&mut e, "b", small.clone(), Transform::default());
    let c = add_mesh(&mut e, "c", small, Transform::default());
    (e, rep, [proto, b, c])
}

fn settings(e: &Editor, rep: u64) -> Replicator {
    (**e.scene.item(rep).unwrap().replicator.as_ref().unwrap()).clone()
}

fn set(e: &mut Editor, rep: u64, s: Replicator) {
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
    .unwrap();
}

fn variant(item: u64, weight: f64) -> replicator::Variant {
    replicator::Variant {
        item,
        weight,
        enabled: true,
    }
}

fn count(e: &Editor, rep: u64, item: u64) -> usize {
    replicator::copies(&e.scene, rep, false)
        .iter()
        .filter(|c| c.source == item)
        .count()
}

#[test]
fn weights_set_each_variants_share() {
    let (mut e, rep, [a, b, c]) = variant_scene();
    let mut s = settings(&e, rep);
    s.variants = vec![variant(a, 3.), variant(b, 1.), variant(c, 0.)];
    set(&mut e, rep, s);
    let (na, nb) = (count(&e, rep, a), count(&e, rep, b));
    assert_eq!(na + nb, 999);
    assert_eq!(count(&e, rep, c), 0, "weight 0 never shows");
    assert!((700..800).contains(&na), "{na} of 999 for weight 3 of 4");
}

#[test]
fn a_disabled_variant_shows_nowhere() {
    let (mut e, rep, [a, b, c]) = variant_scene();
    let mut s = settings(&e, rep);
    s.variants = vec![variant(a, 1.), variant(b, 1.), variant(c, 1.)];
    s.variants[1].enabled = false;
    set(&mut e, rep, s);
    assert_eq!(count(&e, rep, b), 0);
    assert!(count(&e, rep, a) > 400 && count(&e, rep, c) > 400);
}

#[test]
fn equal_weights_pick_as_the_group_did() {
    let (mut e, rep, [a, b, c]) = variant_scene();
    let mut s = settings(&e, rep);
    s.members = vec![a, b, c];
    set(&mut e, rep, s.clone());
    let before: Vec<u64> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.source)
        .collect();
    s.variants = replicator::variants_from_prototype(&e.scene, &s);
    assert_eq!(s.variants.len(), 3);
    set(&mut e, rep, s);
    let after: Vec<u64> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.source)
        .collect();
    assert_eq!(before, after);
}

#[test]
fn sequential_takes_turns_by_instance_id() {
    let (mut e, rep, [a, b, c]) = variant_scene();
    let mut s = settings(&e, rep);
    s.variants = vec![variant(a, 1.), variant(b, 5.), variant(c, 1.)];
    s.pick = replicator::VariantPick::Sequential;
    set(&mut e, rep, s);
    for copy in replicator::copies(&e.scene, rep, false) {
        assert_eq!(copy.source, [a, b, c][(copy.id % 3) as usize]);
    }
}

#[test]
fn point_map_names_a_variant_row() {
    let (mut e, rep, [a, b, c]) = variant_scene();
    let mut mesh: Mesh = (*cloud(&e).mesh).clone();
    mesh.attributes.typed_maps.insert(
        replicator::MEMBER_MAP.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: (0..999u32)
                .map(|v| (v, vec![(v % 2) as f64 * 2.]))
                .collect(),
            corners: Vec::new(),
        },
    );
    set_cloud(&mut e, mesh);
    let mut s = settings(&e, rep);
    s.variants = vec![variant(a, 1.), variant(b, 1.), variant(c, 1.)];
    s.pick = replicator::VariantPick::PointMap;
    set(&mut e, rep, s.clone());
    assert_eq!(count(&e, rep, a), 500);
    assert_eq!(count(&e, rep, c), 499);
    // Row 2 off: those points pick among the rows still on.
    s.variants[2].enabled = false;
    set(&mut e, rep, s);
    assert_eq!(count(&e, rep, c), 0);
    assert!(count(&e, rep, a) > 500 && count(&e, rep, b) > 0);
}

#[test]
fn variants_save_and_reopen_and_validate() {
    let (mut e, rep, [a, b, _]) = variant_scene();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("variants"));
    let mut s = settings(&e, rep);
    s.variants = vec![variant(a, 2.), variant(b, 1.)];
    s.pick = replicator::VariantPick::Sequential;
    set(&mut e, rep, s.clone());
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    s.variants[0].weight = -1.;
    assert!(
        e.dispatch(Command::SetReplicator {
            item: rep,
            settings: Box::new(s),
        })
        .is_err()
    );
}

/// UIC-307: the Items list's Freeze Instancer row (select the Instancer,
/// then freeze it) runs with Move on and dragged. The drag is kept as its
/// own step, Move is still on afterwards, and undoing every step gives
/// back the scene as it was before the tool.
#[test]
fn freeze_instancer_settles_a_dragged_item_tool() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 2];
        d.array.offset = DVec3::new(2., 1., 1.);
    })
    .unwrap();
    let proto = e.scene.items[0].id;
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    e.history.undo.clear();
    let start = e.scene.clone();
    let rest = e.scene.world_matrix(proto).unwrap();

    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    let dragged = e.scene.world_matrix(proto).unwrap();
    assert!(!dragged.abs_diff_eq(rest, 1e-9), "the drag moved nothing");

    let instancer = rep_id(&e);
    e.dispatch(Command::SelectItem(Some(instancer))).unwrap();
    e.dispatch(Command::FreezeReplicator).unwrap();
    assert!(e.scene.items.iter().all(|i| i.replicator.is_none()));
    let live = e.session.live.as_ref().map(|l| l.tool);
    assert_eq!(live, Some(Tool::Move), "Move starts again");
    assert!(
        e.scene
            .world_matrix(proto)
            .unwrap()
            .abs_diff_eq(dragged, 1e-9),
        "the drag is kept"
    );

    e.dispatch(Command::Drop).unwrap();
    let steps = e.history.undo.len();
    assert!(steps >= 2, "the drag and the freeze are separate steps");
    for _ in 0..steps {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.items, start.items, "undo left a mark");
    assert_eq!(e.scene.selection.item, start.selection.item);
}

#[test]
fn copies_are_kept_until_the_scene_changes() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 1];
        d.array.offset = DVec3::new(2., 0., 0.);
    })
    .unwrap();
    let display = Purpose::Display { base_edit: None };
    let first = e.evaluated(display).items.stamp();
    assert_eq!(e.evaluated(display).items.stamp(), first, "kept");
    // The selection is the scene's own, kept copies or not.
    e.dispatch(Command::SelectItem(None)).unwrap();
    let shown = e.evaluated(display);
    assert_eq!(shown.selection, e.scene.selection);
    drop(shown);
    // Another prototype mesh: the copies show it.
    let proto = e.scene.items.iter().find(|i| i.name == "proto").unwrap().id;
    let before = shown_copies(&e, display);
    e.scene.item_mut(proto).unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let right_side = |e: &Editor| {
        e.evaluated(display)
            .items
            .iter()
            .filter(|i| replicator::copy_replicator(i.id).is_some())
            .map(|i| i.mesh.bounds().unwrap().1.x)
            .collect::<Vec<_>>()
    };
    assert!(right_side(&e).iter().all(|x| (x - 0.5).abs() < 1e-9));
    // The cloud moved: the copies move with it.
    let cloud = cloud(&e).id;
    e.scene.item_mut(cloud).unwrap().transform.translation.y = 3.;
    let after = shown_copies(&e, display);
    assert_eq!(after.len(), before.len());
    for (a, b) in after.iter().zip(&before) {
        assert!((a.w_axis.y - b.w_axis.y - 3.).abs() < 1e-9);
    }
    // Another time: made again (and the same copies, nothing animates).
    let stamp = e.evaluated(display).items.stamp();
    e.scene.time.current = e.scene.time.rate.tick_of(5);
    assert_ne!(e.evaluated(display).items.stamp(), stamp);
    assert_eq!(shown_copies(&e, display), after);
}

#[test]
fn instancer_display_follows_pivots_and_simulation_at_the_same_time() {
    use operandi_core::{physics_items::PhysicsPoses, rig::Pivot};

    // Adapted from the solver invalidation regression in #802.
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [2, 1, 1];
        d.array.offset = DVec3::X;
    })
    .unwrap();
    let cloud = cloud(&e).id;
    let copy = replicator::copy_id(rep_id(&e), 0);
    let cloud_item = e.scene.item_mut(cloud).unwrap();
    cloud_item.transform.scale = DVec3::splat(2.);
    cloud_item.mesh.vertices[0] = DVec3::ZERO;
    let position = |editor: &Editor, purpose| {
        editor
            .evaluated(purpose)
            .item(copy)
            .unwrap()
            .transform
            .translation
    };
    for purpose in [Purpose::Display { base_edit: None }, Purpose::Final] {
        assert_eq!(position(&e, purpose), DVec3::ZERO);
    }
    let pivot = Pivot {
        position: DVec3::X,
        ..Default::default()
    };
    e.scene.set_pivot_of(cloud, pivot).unwrap();

    for purpose in [Purpose::Display { base_edit: None }, Purpose::Final] {
        assert_eq!(position(&e, purpose), DVec3::NEG_X);
        for x in [2., 3.] {
            let target = DVec3::X * x;
            e.scene.physics_poses =
                PhysicsPoses::new([(cloud, DMat4::from_translation(target))].into());
            assert_eq!(position(&e, purpose), target);
        }
        e.scene.physics_poses = PhysicsPoses::default();
        assert_eq!(position(&e, purpose), DVec3::NEG_X);
    }
}

/// Only Where (point_filter.rs): copies only on the cloud's points whose
/// weight map of that name is in the range; a point without the map
/// counts as 0. Works for any mesh cloud, not only simulated points.
#[test]
fn only_where_copies_on_the_points_a_weight_map_picks() {
    let mut e = editor();
    run(&mut e, Tool::Array, |d| {
        d.array.count = [3, 1, 2];
        d.array.offset = DVec3::new(2., 1., 1.);
    })
    .unwrap();
    let cloud_id = cloud(&e).id;
    // `pick` is 1 on points 0 and 2, 0.25 on point 1, absent elsewhere.
    let cloud = e.scene.item_mut(cloud_id).unwrap();
    let mut mesh = Mesh::clone(&cloud.mesh);
    mesh.attributes.typed_maps.insert(
        "pick".into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: [(0, vec![1.0]), (1, vec![0.25]), (2, vec![1.0])]
                .into_iter()
                .collect(),
            corners: Vec::new(),
        },
    );
    cloud.mesh = mesh.into();
    let id = rep_id(&e);
    let filter = |from: f64, to: f64| operandi_core::point_filter::PointFilter {
        value: "pick".into(),
        from,
        to,
    };
    let set = |e: &mut Editor, only| {
        let rep = e
            .scene
            .item_mut(id)
            .unwrap()
            .replicator
            .as_deref_mut()
            .unwrap();
        rep.only = only;
    };
    set(&mut e, Some(filter(0.5, 1.0)));
    assert_eq!(shown_copies(&e, Purpose::Final).len(), 2);
    set(&mut e, Some(filter(0.0, 0.5)));
    assert_eq!(
        shown_copies(&e, Purpose::Final).len(),
        3,
        "point 1 and the two without"
    );
    set(&mut e, None);
    assert_eq!(shown_copies(&e, Purpose::Final).len(), 5);
    // An empty name is refused.
    let bad = Replicator {
        only: Some(operandi_core::point_filter::PointFilter {
            value: String::new(),
            ..filter(0.0, 1.0)
        }),
        ..Default::default()
    };
    assert!(bad.validate().is_err());
}
