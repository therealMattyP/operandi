//! Morphs through FBX and glTF (SPEC-FBX-GLTF-MORPHS, FXM-xx / GLM-xx).
use super::*;
use crate::scene_items::{morph_maps, vertex_map_order};
use crate::statistics::MapKind;
use std::fs;

fn scratch(name: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "operandi-morph-io-{name}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The spec's probe on a unit box: relative M moves point 6 up 0.25 (and
/// stores a zero at point 1), absolute A puts point 7 0.5 further along
/// +Z. Kept order M, A.
fn probe() -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.name = "Probe".into();
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let a = &mut mesh.attributes;
    a.relative_morphs.insert(
        "M".into(),
        BTreeMap::from([(6, DVec3::new(0., 0.25, 0.)), (1, DVec3::ZERO)]),
    );
    let seven = mesh.vertices[7];
    morph_maps::new_morph(&mut mesh, "A", morph_maps::MorphKind::Absolute, true).unwrap();
    let abs = mesh.attributes.relative_morphs.get_mut("A").unwrap();
    abs.clear();
    abs.insert(7, seven + DVec3::new(0., 0., 0.5));
    vertex_map_order::record_file_order(&mut mesh, MapKind::Morph, &["M".into(), "A".into()]);
    item.mesh = mesh.into();
    scene
}

fn write(scene: &Scene, file: &str) -> (std::path::PathBuf, ExportReport) {
    let path = scratch(file).join(file);
    let format = export_format_of_path(path.to_str().unwrap()).unwrap();
    let report = export(&path, scene, format).unwrap();
    (path, report)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

/// FXM-01..04 (FXM-CASE-01): one BlendShape named after the mesh, a
/// channel and a full shape per map in kept order, offsets of moving
/// points only (absolute as value − base), DeformPercent 0 without a
/// Morph Influence.
#[test]
fn fxm_case_01_blend_shape_layout_and_values() {
    let (path, report) = write(&probe(), "probe.fbx");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let bytes = fs::read(&path).unwrap();
    let scene = ufbx::load_memory(&bytes, ufbx::LoadOpts::default()).unwrap();
    let mesh = scene.meshes.iter().next().unwrap();
    assert_eq!(mesh.blend_deformers.len(), 1);
    let deformer = &mesh.blend_deformers[0];
    assert_eq!(deformer.element.name.to_string(), "Probe_blendShape");
    let names: Vec<String> = (deformer.channels.iter())
        .map(|c| c.element.name.to_string())
        .collect();
    assert_eq!(names, ["M", "A"]);
    for c in deformer.channels.iter() {
        assert_eq!(c.weight, 0.0, "DeformPercent 0");
        let shape = c.target_shape.as_ref().unwrap();
        assert_eq!(shape.element.name.to_string(), c.element.name.to_string());
        assert_eq!(shape.offset_vertices.len(), 1, "only the moving point");
    }
    let shape = |i: usize| deformer.channels[i].target_shape.as_ref().unwrap();
    assert_eq!(shape(0).offset_vertices[0], 6);
    let d = shape(0).position_offsets[0];
    assert!(near(DVec3::new(d.x, d.y, d.z), DVec3::new(0., 0.25, 0.)));
    assert_eq!(shape(1).offset_vertices[0], 7);
    let d = shape(1).position_offsets[0];
    assert!(near(DVec3::new(d.x, d.y, d.z), DVec3::new(0., 0., 0.5)));
}

/// FXM-10 (FXM-CASE-02): reopened, each channel is a relative morph in
/// file order; the absolute map comes back as its offsets.
#[test]
fn fxm_case_02_reimport_gives_relative_morphs_in_order() {
    let (path, _) = write(&probe(), "probe.fbx");
    let back = import(&path).unwrap();
    let mesh = &back.scene.items[0].mesh;
    assert_eq!(vertex_map_order::ordered(mesh, MapKind::Morph), ["M", "A"]);
    assert!(mesh.attributes.absolute_morphs.is_empty());
    let m = &mesh.attributes.relative_morphs["M"];
    let a = &mesh.attributes.relative_morphs["A"];
    assert_eq!(m.len(), 1);
    assert!(near(m[&6], DVec3::new(0., 0.25, 0.)));
    assert!(near(a[&7], DVec3::new(0., 0., 0.5)));
    assert!(
        !back.notes.iter().any(|n| n.contains("deformer")),
        "{:?}",
        back.notes
    );
}

/// The item's transform is baked into the points, so the offsets turn
/// and scale with them (FXM-03: the same space as the mesh's points).
#[test]
fn fbx_morph_offsets_follow_the_baked_transform() {
    let mut scene = probe();
    scene.items[0].transform.scale = DVec3::new(2., 2., 2.);
    scene.items[0].transform.translation = DVec3::new(5., 0., 0.);
    let (path, _) = write(&scene, "scaled.fbx");
    let back = import(&path).unwrap();
    let a = &back.scene.items[0].mesh.attributes.relative_morphs;
    assert!(near(a["M"][&6], DVec3::new(0., 0.5, 0.)));
    assert!(near(a["A"][&7], DVec3::new(0., 0., 1.)));
}

/// GLM-01/02 (GLM-CASE-01): glTF and GLB round trips keep the maps, their
/// names and order and their offsets; weights are written as 0 and the
/// names go in `extras.targetNames`.
#[test]
fn glm_case_01_gltf_round_trip() {
    for file in ["probe.gltf", "probe.glb"] {
        let (path, report) = write(&probe(), file);
        assert!(report.notes.is_empty(), "{:?}", report.notes);
        let back = import(&path).unwrap();
        let mesh = &back.scene.items[0].mesh;
        assert_eq!(vertex_map_order::ordered(mesh, MapKind::Morph), ["M", "A"]);
        // glTF welds by position: find the morphed points by where they are.
        let source = &probe().items[0].mesh;
        let at = |p: DVec3| mesh.vertices.iter().position(|v| near(*v, p)).unwrap() as u32;
        let m = &mesh.attributes.relative_morphs["M"];
        let a = &mesh.attributes.relative_morphs["A"];
        assert_eq!((m.len(), a.len()), (1, 1));
        assert!(near(m[&at(source.vertices[6])], DVec3::new(0., 0.25, 0.)));
        assert!(near(a[&at(source.vertices[7])], DVec3::new(0., 0., 0.5)));
        assert!(
            !back.notes.iter().any(|n| n.contains("morph")),
            "{:?}",
            back.notes
        );
    }
    let (path, _) = write(&probe(), "probe.gltf");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        json["meshes"][0]["extras"]["targetNames"],
        serde_json::json!(["M", "A"])
    );
    assert_eq!(json["meshes"][0]["weights"], serde_json::json!([0.0, 0.0]));
    for p in json["meshes"][0]["primitives"].as_array().unwrap() {
        assert_eq!(p["targets"].as_array().unwrap().len(), 2);
    }
}

/// GLM-02: without `extras.targetNames` the targets are "Morph 1",
/// "Morph 2" (the weights' Morph Influences: morph_strength_tests.rs).
#[test]
fn glm_02_unnamed_targets_and_weights() {
    let (path, _) = write(&probe(), "probe.gltf");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mesh = json["meshes"][0].as_object_mut().unwrap();
    mesh.remove("extras");
    mesh.insert("weights".into(), serde_json::json!([0.5, 0.0]));
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let back = import(&path).unwrap();
    let mesh = &back.scene.items[0].mesh;
    assert_eq!(
        vertex_map_order::ordered(mesh, MapKind::Morph),
        ["Morph 1", "Morph 2"]
    );
}
