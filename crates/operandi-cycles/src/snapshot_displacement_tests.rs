//! Displacement in render snapshots: the renderers of the kits get
//! triangles that are already split and moved.
use super::*;
use operandi_core::render_snapshot::Snapshot;
use operandi_core::{Mesh, displaced_mesh};
use std::sync::Arc;

fn view() -> View {
    View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

/// A box whose surface moves out by half a metre.
fn relief_box() -> Scene {
    use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let id = scene.shader_tree.add(NewLayer::Constant, Some(4)).unwrap();
    let mut node = scene.shader_tree.get(id).unwrap().clone();
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::Displacement;
        t.source = TextureSource::Constant {
            color: [0.; 3],
            value: 0.5,
        };
    }
    scene.shader_tree.replace(node).unwrap();
    scene
}

/// Three copies of that box, as Replicators hand them over.
fn copies() -> (Scene, Vec<RenderMesh>) {
    let scene = relief_box();
    let meshes = scene_meshes(&scene).unwrap();
    assert_eq!(meshes.len(), 1);
    let copy = |x: f32| {
        let mut copy = meshes[0].clone();
        copy.transform = Some([1., 0., 0., x, 0., 1., 0., 0., 0., 0., 1., 0.]);
        copy.item_id += x as u64;
        copy
    };
    (scene, vec![copy(0.), copy(2.), copy(4.)])
}

/// `meshes`' snapshot, with `height` as their displacement.
fn displaced(scene: &Scene, meshes: &mut [RenderMesh], height: &Expr, rate: f32) -> Snapshot {
    for m in meshes.iter_mut() {
        set_height(m, Some(height.clone()));
    }
    let mut settings = final_settings(scene, 640, 480, view(), &[]);
    settings.dicing.rate = rate;
    snapshot::snapshot(scene, meshes, &settings, &["combined".to_owned()])
}

fn copies_sent(s: &Snapshot) -> usize {
    s.instances.iter().map(|i| i.transforms.0.len()).sum()
}

#[test]
fn a_displaced_surface_arrives_split_and_moved() {
    let (scene, mut meshes) = copies();
    let plain = undisplaced(&scene, &meshes);
    let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), 1.);
    // Copies still share one mesh.
    assert_eq!(copies_sent(&s), copies_sent(&plain));
    assert_eq!(s.meshes.len(), plain.meshes.len());
    let at = s.instances[0].prototype;
    let (before, after) = (&plain.meshes[at], &s.meshes[at]);
    assert!(after.triangles.0.len() > before.triangles.0.len() * 4);
    assert_eq!(
        after.corner_normals.as_ref().unwrap().0.len(),
        after.triangles.0.len() * 3
    );
    assert_eq!(after.smooth.0.len(), after.triangles.0.len());
    let reach = |m: &operandi_core::render_snapshot::Mesh| {
        m.positions.0.iter().map(|p| p[0]).fold(f32::MIN, f32::max)
    };
    assert!((reach(after) - reach(before) - 0.1).abs() < 1e-5);
    assert_eq!(after.transform, before.transform);
    assert_eq!(after.object_id, before.object_id);
    assert!(
        !s.notes.iter().any(|n| n.contains("Displace")),
        "{:?}",
        s.notes
    );
}

fn set_height(m: &mut RenderMesh, height: Option<Expr>) {
    Arc::make_mut(m.principled.as_mut().unwrap()).displacement = height;
}

fn undisplaced(scene: &Scene, meshes: &[RenderMesh]) -> Snapshot {
    let mut meshes = meshes.to_vec();
    for m in &mut meshes {
        set_height(m, None);
    }
    let settings = final_settings(scene, 640, 480, view(), &[]);
    snapshot::snapshot(scene, &meshes, &settings, &["combined".to_owned()])
}

#[test]
fn a_height_that_depends_on_the_place_gives_every_copy_its_own_mesh() {
    let (scene, mut meshes) = copies();
    let plain = undisplaced(&scene, &meshes);
    let height = Expr::times(Expr::DistanceTo([0., 0., 0.]), Expr::scalar(0.1));
    assert!(!displaced_mesh::same_on_every_copy(&height));
    let s = displaced(&scene, &mut meshes, &height, 1.);
    assert_eq!(copies_sent(&s), 0);
    assert_eq!(s.meshes.len(), plain.meshes.len() + copies_sent(&plain));
}

#[test]
fn a_finer_dicing_rate_makes_more_triangles() {
    let count = |rate: f32| -> usize {
        let (scene, mut meshes) = copies();
        let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), rate);
        s.meshes.iter().map(|m| m.triangles.0.len()).sum()
    };
    assert!(count(1.) > count(4.) * 4);
}

#[test]
fn a_rate_that_would_not_fit_in_memory_is_coarser_and_says_so() {
    let (scene, mut meshes) = copies();
    let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), 0.001);
    let made: usize = s.meshes.iter().map(|m| m.triangles.0.len()).sum();
    assert!(made < 12_000_000, "{made}");
    assert!(
        s.notes.iter().any(|n| n.starts_with("Displaced surfaces")),
        "{:?}",
        s.notes
    );
}

#[test]
fn a_live_view_keeps_its_triangles_when_the_camera_moves() {
    let scene = relief_box();
    let mut far = view();
    far.position *= 50.;
    let near = snapshot::live(&scene, view(), 640, 480).unwrap().0;
    let far = snapshot::live(&scene, far, 640, 480).unwrap().0;
    assert!(near.meshes[0].triangles.0.len() > 1000);
    assert_eq!(near.meshes, far.meshes);
}

#[test]
fn an_opted_in_renderer_gets_the_unmoved_mesh_and_material_once_for_all_copies() {
    let (scene, meshes) = copies();
    let settings = final_settings(&scene, 640, 480, view(), &[]);
    let plain = undisplaced(&scene, &meshes);
    let legacy = snapshot::snapshot(&scene, &meshes, &settings, &[]);
    let prepared = snapshot::prepare_for_renderer(&scene, &meshes, &settings, &[], true);
    let raw = snapshot::finish(prepared, &meshes);
    assert!(raw.render.renderer_displacement);
    assert!(!legacy.render.renderer_displacement);
    assert_eq!(raw.instances, plain.instances);
    assert_eq!(copies_sent(&raw), 2);
    assert_eq!(raw.meshes, plain.meshes);
    assert_ne!(raw.meshes, legacy.meshes);
    assert_eq!(raw.materials, legacy.materials);
    assert!(
        raw.materials[0]
            .materialx_text
            .as_deref()
            .unwrap()
            .contains("displacement")
    );
}

#[test]
fn a_live_renderer_can_own_displacement_independently_of_the_scene_camera() {
    let scene = relief_box();
    let mut far = view();
    far.position *= 50.;
    let raw = |v| {
        snapshot::live_for_renderer(&scene, v, 640, 480, true)
            .unwrap()
            .0
    };
    let near = raw(view());
    assert!(near.render.renderer_displacement);
    assert_eq!(near.meshes, raw(far).meshes);
    assert_eq!(near.meshes[0].triangles.0.len(), 12);
    let normal = snapshot::live(&scene, view(), 640, 480).unwrap().0;
    assert!(!normal.render.renderer_displacement);
    assert!(normal.meshes[0].triangles.0.len() > 1000);
}
