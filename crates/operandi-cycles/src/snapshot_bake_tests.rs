//! Which materials a snapshot bakes, and that a live view gets its pictures
//! once they are.
use super::kit_renderer_hydra_pattern_tests::uv_square;
use super::*;
use operandi_core::process_occlusion::Occlusion;
use operandi_core::shader_tree::{Layer, Node, TextureEffect, TextureLayer, TextureSource};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

/// An occlusion distance no other run has asked for, so its picture isn't on
/// disk. It stays under the setting's limit of a million, which a process
/// number can pass on Linux.
fn new_distance() -> f64 {
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
    1. + f64::from(now.subsec_nanos()) * 1e-9 + f64::from(std::process::id() % 900_000)
}

/// Two squares with UVs, one over the other.
pub(super) fn squares() -> Scene {
    let mut scene = Scene::default();
    for z in [0., 0.5] {
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh = uv_square(1., z).into();
    }
    scene
}

fn view() -> View {
    View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

pub(super) fn prepared(scene: &Scene) -> (snapshot::Prepared, Vec<RenderMesh>) {
    let meshes = scene_meshes(scene).unwrap();
    let settings = final_settings(scene, 64, 48, view(), &[]);
    let names = ["combined".to_owned()];
    let prepared = snapshot::prepare(scene, &meshes, &settings, &names);
    (prepared, meshes)
}

#[test]
fn items_share_a_material_unless_each_has_pictures_of_its_own() {
    let (plain, meshes) = prepared(&squares());
    assert!(!plain.needs_baking());
    assert_eq!(snapshot::finish(plain, &meshes).materials.len(), 1);

    let (occluded, meshes) = prepared(&occluded_scene());
    assert!(occluded.needs_baking());
    let s = snapshot::finish(occluded, &meshes);
    assert_eq!(s.materials.len(), 2);
    // Nothing in the layers reads UVs, but the pictures do.
    assert!(s.meshes.iter().all(|m| !m.uvs.is_empty()));
    let pictures: Vec<&str> = s.images.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(pictures.len(), 2, "one each: {pictures:?}");
    for (material, picture) in s.materials.iter().zip(&pictures) {
        let network = material.network.as_ref().unwrap().to_string();
        let name = std::path::Path::new(picture).file_name().unwrap();
        assert!(network.contains(name.to_str().unwrap()), "{network}");
    }
}

/// `squares` with an Occlusion layer, as a live view has it.
fn occluded_scene() -> Scene {
    let mut scene = squares();
    let occlusion = Occlusion {
        distance: new_distance(),
        ..Default::default()
    };
    let source = TextureSource::Occlusion(Box::new(occlusion));
    add_layer(&mut scene, source, TextureEffect::DiffuseColor);
    scene
}

/// `source` as the top layer of everything in `scene`.
pub(super) fn add_layer(scene: &mut Scene, source: TextureSource, effect: TextureEffect) {
    let tree = &mut scene.shader_tree;
    let id = tree.next_id;
    tree.next_id += 1;
    let layer = Node {
        extras: Default::default(),
        id,
        parent: None,
        name: "Layer".into(),
        layer: Layer::default(),
        kind: NodeKind::Texture(TextureLayer {
            source,
            effect,
            locator: None,
            legacy_projection: None,
            legacy_axis: None,
            ignore_scale_group: false,
            node_input: None,
        }),
    };
    tree.nodes.insert(3, layer);
    tree.validate().unwrap();
}

#[test]
fn a_live_view_draws_at_once_and_again_with_its_pictures() {
    let scene = occluded_scene();
    let (jobs, queue) = mpsc::channel();
    jobs.send(scene).unwrap();
    // Dropped with the second snapshot, which ends the worker.
    let mut jobs = Some(jobs);
    let baking = AtomicBool::new(false);
    let mut sent = Vec::new();
    live_snapshots::run(
        queue,
        &baking,
        |scene: &Scene| snapshot::live(scene, view(), 64, 48),
        |_, taken, snapshot| {
            let waiting = baking.load(std::sync::atomic::Ordering::Relaxed);
            sent.push((taken, waiting, snapshot.unwrap().images.len()));
            if sent.len() == 2 {
                jobs = None;
            }
        },
    );
    assert_eq!(sent, [(1, true, 0), (0, true, 2)]);
    assert!(!baking.load(std::sync::atomic::Ordering::Relaxed));
}
