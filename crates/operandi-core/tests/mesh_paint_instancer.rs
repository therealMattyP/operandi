//! Mesh Paint Instancer keeps one Instancer per source (#2228, MPR-01..08).
use glam::{DMat4, DVec3};
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_paint::*;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

/// Cubes `sources` (the ones shown are what a stroke copies) and two planes
/// to paint on, the first selected. Answers their ids.
fn editor(sources: usize) -> (Editor, Vec<u64>, [u64; 2]) {
    let mut e = Editor::default();
    let mut add = |command| {
        e.dispatch(command).unwrap();
        e.scene.selection.item.unwrap()
    };
    let cubes = (0..sources)
        .map(|_| {
            add(Command::InsertUnit {
                tool: Tool::Box,
                destination: UnitDestination::NewMesh,
            })
        })
        .collect();
    let mut plane = || {
        add(Command::InsertShapeUnit(
            UnitShape::Plane,
            UnitDestination::NewMesh,
        ))
    };
    let targets = [plane(), plane()];
    e.scene.item_mut(targets[1]).unwrap().visible = false;
    e.scene.select_item(Some(targets[0]));
    (e, cubes, targets)
}

/// One stroke with a copy at each `xs`.
fn paint(e: &mut Editor, xs: &[f64]) {
    e.dispatch(Command::MeshPaint(Box::new(MeshPaintStroke {
        settings: MeshPaintSettings {
            replicas: true,
            mode: PaintMode::Drop,
            ..Default::default()
        },
        points: xs
            .iter()
            .map(|x| PaintPoint::at(DVec3::new(*x, 0., 0.), DVec3::Y))
            .collect(),
        seed: 7,
        view_up: DVec3::Y,
        brush_world: 0.5,
    })))
    .unwrap();
}

/// Shows only `shown` of the `all` sources.
fn show_only(e: &mut Editor, all: &[u64], shown: &[u64]) {
    for id in all {
        e.scene.item_mut(*id).unwrap().visible = shown.contains(id);
    }
}

fn instancers(e: &Editor) -> Vec<(u64, &Replicator)> {
    let items = e.scene.items.iter();
    items
        .filter_map(|i| Some((i.id, i.replicator.as_deref()?)))
        .collect()
}

/// How many points each Instancer has.
fn counts(e: &Editor) -> Vec<usize> {
    let points = |r: &Replicator| e.scene.item(r.point_source).unwrap().mesh.vertices.len();
    instancers(e).iter().map(|(_, r)| points(r)).collect()
}

fn copies(e: &Editor) -> Vec<DMat4> {
    let s = e.evaluated(Purpose::Final);
    let items = s.items.iter();
    items
        .filter(|i| replicator::copy_replicator(i.id).is_some())
        .map(|i| s.world_matrix(i.id).unwrap())
        .collect()
}

fn xs(e: &Editor) -> Vec<f64> {
    copies(e).iter().map(|m| m.w_axis.x).collect()
}

fn assert_xs(e: &Editor, wanted: &[f64]) {
    let xs = xs(e);
    assert_eq!(xs.len(), wanted.len(), "{xs:?}");
    for (x, w) in xs.iter().zip(wanted) {
        assert!((x - w).abs() < 1e-9, "{xs:?}, not {wanted:?}");
    }
}

#[test]
fn a_later_stroke_adds_to_the_same_cloud_and_undo_takes_one_back() {
    let (mut e, _, [target, _]) = editor(1);
    let empty = e.scene.clone();
    paint(&mut e, &[0.1, 0.2]);
    let one = e.scene.clone();
    let before = copies(&e);
    paint(&mut e, &[0.3]);
    assert_eq!(e.scene.items.len(), one.items.len(), "no new items");
    assert_eq!(counts(&e), [3]);
    assert_eq!(
        &copies(&e)[..2],
        before,
        "the first copies stay as they are"
    );
    assert_xs(&e, &[0.1, 0.2, 0.3]);
    let two = e.scene.clone();
    assert_eq!(e.scene.selection.item, Some(target));
    assert_eq!(e.scene.item(target).unwrap(), empty.item(target).unwrap());

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, one);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, empty);
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, two);
}

#[test]
fn each_source_keeps_its_own_instancer() {
    let (mut e, cubes, _) = editor(2);
    for (source, x) in [(0, 0.1), (1, 0.2), (0, 0.3)] {
        show_only(&mut e, &cubes, &[cubes[source]]);
        paint(&mut e, &[x]);
    }
    let sources: Vec<u64> = instancers(&e).iter().map(|(_, r)| r.prototype).collect();
    assert_eq!(sources, cubes);
    assert_eq!(counts(&e), [2, 1]);
}

#[test]
fn another_target_paints_into_the_same_cloud() {
    let (mut e, _, [first, second]) = editor(1);
    paint(&mut e, &[0.1]);
    e.scene.item_mut(second).unwrap().visible = true;
    e.scene.item_mut(first).unwrap().visible = false;
    e.scene.select_item(Some(second));
    paint(&mut e, &[0.2]);
    assert_eq!(counts(&e), [2]);
}

#[test]
fn a_reopened_scene_with_a_renamed_instancer_still_finds_it() {
    let (mut e, _, _) = editor(1);
    paint(&mut e, &[0.1]);
    let rep = instancers(&e)[0].0;
    e.scene.item_mut(rep).unwrap().name = "Forest".into();
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut e = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    paint(&mut e, &[0.2]);
    assert_eq!(counts(&e), [2]);
    assert_eq!(e.scene.item(rep).unwrap().name, "Forest");
    assert_xs(&e, &[0.1, 0.2]);
}

#[test]
fn a_deleted_instancer_gets_a_new_set_and_its_old_cloud_is_left_alone() {
    let (mut e, _, _) = editor(1);
    paint(&mut e, &[0.1]);
    let (rep, cloud) = {
        let (id, r) = instancers(&e)[0];
        (id, r.point_source)
    };
    let mut scene = e.scene.clone();
    scene.items.retain(|i| i.id != rep);
    e.scene = scene;
    paint(&mut e, &[0.2, 0.3]);
    assert_eq!(counts(&e), [2]);
    assert_ne!(instancers(&e)[0].1.point_source, cloud);
    assert_eq!(e.scene.item(cloud).unwrap().mesh.vertices.len(), 1);
}

#[test]
fn new_copies_land_on_the_stroke_when_the_group_was_moved() {
    let (mut e, _, _) = editor(1);
    paint(&mut e, &[0.1]);
    let rep = instancers(&e)[0].0;
    let group = e.scene.item(rep).unwrap().parent.unwrap();
    let moved = Transform {
        translation: DVec3::new(5., 0., 0.),
        ..Default::default()
    };
    e.scene.item_mut(group).unwrap().place_whole(moved);
    paint(&mut e, &[0.2]);
    assert_xs(&e, &[5.1, 0.2]);
}

#[test]
fn several_sources_share_one_instancer_that_only_the_same_set_adds_to() {
    let (mut e, cubes, _) = editor(2);
    let many: Vec<f64> = (0..12).map(f64::from).collect();
    paint(&mut e, &many);
    let members = |e: &Editor| {
        let cloud = e.scene.item(instancers(e)[0].1.point_source).unwrap();
        let map = &cloud.mesh.attributes.typed_maps[replicator::MEMBER_MAP];
        map.points.values().map(|v| v[0]).collect::<Vec<_>>()
    };
    let first = members(&e);
    paint(&mut e, &many);
    assert_eq!(counts(&e), [24]);
    assert_eq!(instancers(&e)[0].1.members.len(), 2);
    assert_eq!(members(&e), [first.clone(), first].concat());

    show_only(&mut e, &cubes, &cubes[..1]);
    paint(&mut e, &[0.5]);
    assert_eq!(counts(&e), [24, 1], "one of them alone gets its own set");
}

/// A mesh with polygons that an Instancer takes its points from is a model,
/// so painting never adds points to it (MPR-Q03).
#[test]
fn a_model_used_as_points_is_never_painted_into() {
    let (mut e, _, [_, second]) = editor(1);
    paint(&mut e, &[0.1]);
    let rep = instancers(&e)[0].0;
    let settings = e.scene.item_mut(rep).unwrap().replicator.as_mut().unwrap();
    settings.point_source = second;
    let model = e.scene.item(second).unwrap().clone();
    paint(&mut e, &[0.2]);
    assert_eq!(instancers(&e).len(), 2);
    assert_eq!(*e.scene.item(second).unwrap(), model);
}

/// Older builds made an Instancer per stroke. Painting on in such a scene
/// adds to the one made first, also when it is last in the list, and makes no
/// more (MPR-09).
#[test]
fn an_older_scene_with_an_instancer_per_stroke_gets_no_more_of_them() {
    let (mut e, _, _) = editor(1);
    paint(&mut e, &[0.1]);
    let first = e.scene.items[e.scene.items.len() - 3..].to_vec();
    let shift = 100;
    let (group, cloud, rep) = (first[0].id, first[1].id, first[2].id);
    for (item, old) in first.iter().zip([group, cloud, rep]) {
        let mut copy = item.clone();
        copy.id = old + shift;
        copy.parent = item.parent.map(|p| p + shift);
        if let Some(r) = copy.replicator.as_mut() {
            r.point_source = cloud + shift;
        }
        e.scene.items.push(copy);
    }
    e.scene.items.rotate_right(3);
    e.scene.next_id += 2 * shift;
    e.scene.validate().unwrap();
    paint(&mut e, &[0.2]);
    paint(&mut e, &[0.3]);
    assert_eq!(counts(&e), [1, 3]);
}
