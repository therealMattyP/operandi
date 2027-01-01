//! Copies hold their geometry once, and one copy's changes stay its own.
use super::*;
use crate::{Buffer, scene_meshes, separate_overlaps};
use glam::DVec3;
use operandi_core::duplication::instance_override::InstanceOverride;
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{Replicator, Variant, VariantPick, copy_replicator};
use operandi_core::{Command, Editor, Mesh};

const COPIES: usize = 40;

/// A scene with an Instancer's `COPIES` copies of `prototype`, 5 m apart;
/// its point cloud, prototype and Instancer.
fn scattered(prototype: Mesh) -> (Editor, [u64; 3]) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let points = Mesh {
        vertices: (0..COPIES)
            .map(|k| DVec3::new(5. * k as f64, 0., 0.))
            .collect(),
        ..Default::default()
    };
    e.scene.item_mut(cloud).unwrap().mesh = points.into();
    let proto = new_item(&mut e, prototype);
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let item = e.scene.selection.item.unwrap();
    let settings = Replicator {
        point_source: cloud,
        prototype: proto,
        ..Default::default()
    };
    set(&mut e, item, settings);
    (e, [cloud, proto, item])
}

fn new_item(e: &mut Editor, mesh: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}

fn set(e: &mut Editor, item: u64, settings: Replicator) {
    let settings = Box::new(settings);
    e.dispatch(Command::SetReplicator { item, settings })
        .unwrap();
}

/// The copies a render of `e` makes.
fn rendered(e: &Editor) -> Vec<RenderMesh> {
    let mut meshes = scene_meshes(&e.evaluated(Purpose::Final)).unwrap();
    meshes.retain(|m| copy_replicator(m.item_id).is_some());
    meshes
}

fn copies_of(prototype: Mesh) -> Vec<RenderMesh> {
    let meshes = rendered(&scattered(prototype).0);
    assert_eq!(meshes.len(), COPIES);
    meshes
}

fn a_box() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap()
}

/// A box with a second one's top in the same plane as its own.
fn box_with_overlaps() -> Mesh {
    let mut mesh = a_box();
    let other = Mesh::box_mesh(DVec3::new(0.25, 0.25, 0.), DVec3::splat(0.5), 1).unwrap();
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(other.vertices.iter().copied());
    for face in other.faces.iter() {
        let mut face = face.clone();
        face.vertices.iter_mut().for_each(|v| *v += first);
        mesh.faces.push(face);
    }
    mesh
}

/// How many different allocations the meshes' geometry is in.
fn allocations(meshes: &[RenderMesh]) -> usize {
    meshes.iter().map(places).collect::<HashSet<_>>().len()
}

/// The same meshes, every one with buffers of its own.
fn unshared(meshes: &[RenderMesh]) -> Vec<RenderMesh> {
    fn own<T: Clone>(b: &Buffer<T>) -> Buffer<T> {
        b.to_owned_value().into()
    }
    let detach = |m: &RenderMesh| RenderMesh {
        positions: own(&m.positions),
        triangles: own(&m.triangles),
        smooth: own(&m.smooth),
        polygon_order: own(&m.polygon_order),
        uvs: own(&m.uvs),
        attributes: own(&m.attributes),
        normals: own(&m.normals),
        curve_keys: own(&m.curve_keys),
        curve_firsts: own(&m.curve_firsts),
        ..m.clone()
    };
    meshes.iter().map(detach).collect()
}

#[test]
fn copies_hold_their_geometry_once() {
    let meshes = copies_of(a_box());
    assert_eq!(allocations(&meshes), 1);
    // Each is still a mesh of its own, at its own place.
    let places: HashSet<_> = (meshes.iter())
        .map(|m| (m.item_id, m.transform.unwrap()[3] as i32))
        .collect();
    assert_eq!(places.len(), COPIES);
}

#[test]
fn a_change_to_one_copy_leaves_the_others() {
    let mut meshes = copies_of(a_box());
    let before = unshared(&meshes);
    meshes[3].positions[0] = [9.; 3];
    assert_ne!(meshes[3], before[3]);
    assert!(
        (0..COPIES)
            .filter(|&k| k != 3)
            .all(|k| meshes[k] == before[k])
    );
    assert_eq!(allocations(&meshes), 2);
}

/// Copies come out of the overlap pass as meshes with buffers of their own
/// do, and still share.
#[test]
fn overlaps_move_shared_copies_as_separate_ones() {
    let mut meshes = copies_of(box_with_overlaps());
    let untouched = unshared(&meshes);
    let mut separate = unshared(&meshes);
    assert!(separate_overlaps(&mut meshes) > 0);
    separate_overlaps(&mut separate);
    assert_ne!(meshes[0].positions, untouched[0].positions);
    assert!(meshes == separate);
    assert_eq!(allocations(&meshes), 1);
}

#[test]
fn one_bad_copy_is_still_refused() {
    let mut meshes = copies_of(a_box());
    assert!(geometry_is_valid(&meshes));
    meshes[COPIES - 1].triangles[0][0] = u32::MAX;
    assert!(!geometry_is_valid(&meshes));
    let mut meshes = copies_of(a_box());
    meshes[COPIES - 1].smooth.pop();
    assert!(!geometry_is_valid(&meshes));
}

/// The keys Cycles shares meshes by are the ones each mesh has by itself.
#[cfg(feature = "cycles")]
#[test]
fn shared_keys_are_each_meshs_own() {
    let mut meshes = copies_of(a_box());
    meshes[3].positions[0] = [9.; 3];
    let ctx = operandi_core::shader_eval::Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let scene = operandi_core::Scene::default();
    let surface = scene.shader_tree.evaluate(&ctx).principled();
    let mut shader = crate::RenderShader::compile(&surface, &scene);
    shader.attributes = vec!["heat".into()];
    meshes[5].shader = Some(shader);
    let keys = geometry_keys(&meshes);
    let own: Vec<u64> = meshes.iter().map(crate::ffi::geometry_key).collect();
    assert_eq!(keys, own);
    assert_eq!(keys.iter().collect::<HashSet<_>>().len(), 3);
}

/// A renderer kit's snapshot reads shared points once, and holds what it
/// would if every copy had its own.
#[test]
fn a_snapshot_of_shared_copies_is_the_same() {
    let mut meshes = copies_of(a_box());
    meshes[3].positions[0] = [9.; 3];
    let mut hashes = ShapeHashes::default();
    let all: HashSet<u64> = meshes.iter().map(|m| hashes.of(m)).collect();
    assert_eq!((all.len(), hashes.known.len()), (2, 2));

    let scene = operandi_core::Scene::default();
    let eye = DVec3::new(0., 0., 5.);
    let view = crate::View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.5);
    let settings = crate::Settings::studio(8, 8, view);
    let of = |meshes: &[RenderMesh]| crate::snapshot::snapshot(&scene, meshes, &settings, &[]);
    let shared = of(&meshes);
    assert_eq!(shared.meshes.len(), 2);
    assert_eq!(shared.instances[0].ids.len(), COPIES - 2);
    assert!(shared == of(&unshared(&meshes)));
}

/// Geometry is held once per prototype, not once per copy: with two
/// prototypes, with a second Instancer of one of them, and with surfaces
/// of two materials.
#[test]
fn geometry_grows_with_prototypes_and_not_with_copies() {
    let (mut e, [cloud, proto, item]) = scattered(a_box());
    let mut striped = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 2).unwrap();
    let mut faces = striped.faces.clone();
    faces
        .iter_mut()
        .step_by(2)
        .for_each(|f| f.material = "Other".into());
    striped.faces = faces;
    let red = operandi_core::Material {
        color: [0.8, 0., 0.],
        ..Default::default()
    };
    e.scene.materials.insert("Other".into(), red);
    let other = new_item(&mut e, striped);
    let variant = |item| Variant {
        item,
        ..Default::default()
    };
    let both = Replicator {
        point_source: cloud,
        prototype: proto,
        variants: vec![variant(proto), variant(other)],
        pick: VariantPick::Sequential,
        ..Default::default()
    };
    set(&mut e, item, both.clone());
    let meshes = rendered(&e);
    // Half the copies are one surface and half are two.
    assert_eq!((meshes.len(), allocations(&meshes)), (COPIES * 3 / 2, 3));
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let second = e.scene.selection.item.unwrap();
    set(&mut e, second, both);
    let meshes = rendered(&e);
    assert_eq!((meshes.len(), allocations(&meshes)), (COPIES * 3, 3));
}

/// A render after the prototype changed has the new geometry on every copy,
/// and the old render's meshes keep the old one.
#[test]
fn an_edited_prototype_reaches_every_copy() {
    let (mut e, [_, proto, _]) = scattered(a_box());
    let before = rendered(&e);
    let old = unshared(&before);
    let bigger = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(3.), 1).unwrap();
    e.scene.item_mut(proto).unwrap().mesh = bigger.clone().into();
    let after = rendered(&e);
    assert!(after == copies_like(&after, rendered(&scattered(bigger).0)));
    assert!(after.iter().all(|m| m.positions != old[0].positions));
    assert_eq!(allocations(&after), 1);
    assert!(before == old);
}

/// `fresh` with the content stamps of `like`: two scenes stamp equal
/// meshes differently.
fn copies_like(like: &[RenderMesh], mut fresh: Vec<RenderMesh>) -> Vec<RenderMesh> {
    for (f, l) in fresh.iter_mut().zip(like) {
        f.shared_geometry = l.shared_geometry;
    }
    fresh
}

/// Fewer, more and hidden copies: each render has the ones asked for, and
/// they share.
#[test]
fn removed_added_and_hidden_copies_still_share() {
    let (mut e, [cloud, proto, item]) = scattered(a_box());
    let at = |k: usize| DVec3::new(5. * k as f64, 0., 0.);
    for count in [COPIES / 2, COPIES * 2, 1] {
        let points = Mesh {
            vertices: (0..count).map(at).collect(),
            ..Default::default()
        };
        e.scene.item_mut(cloud).unwrap().mesh = points.into();
        let meshes = rendered(&e);
        assert_eq!((meshes.len(), allocations(&meshes)), (count, 1));
    }
    let points = Mesh {
        vertices: (0..COPIES).map(at).collect(),
        ..Default::default()
    };
    e.scene.item_mut(cloud).unwrap().mesh = points.into();
    let moved = InstanceOverride {
        offset: DVec3::Y,
        ..Default::default()
    };
    let hidden = InstanceOverride {
        hidden: true,
        ..Default::default()
    };
    let settings = Replicator {
        point_source: cloud,
        prototype: proto,
        overrides: [(2, hidden), (3, moved)].into(),
        ..Default::default()
    };
    set(&mut e, item, settings);
    let meshes = rendered(&e);
    assert_eq!((meshes.len(), allocations(&meshes)), (COPIES - 1, 1));
    let raised = |m: &&RenderMesh| m.transform.unwrap()[7] != 0.;
    assert_eq!(meshes.iter().filter(raised).count(), 1);
}

/// Meshes that aren't copies keep buffers of their own.
#[test]
fn ordinary_meshes_do_not_share() {
    let mut e = Editor::default();
    for _ in 0..3 {
        new_item(&mut e, a_box());
    }
    let meshes = scene_meshes(&e.evaluated(Purpose::Final)).unwrap();
    assert_eq!((meshes.len(), allocations(&meshes)), (3, 3));
}
