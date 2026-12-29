//! Overrides-only export (USD roadmap step 5, #229): each kind of change
//! lands in the layer, and the layer over the original file imports as
//! the edited scene. The file is Z-up in centimetres, so the unit scale
//! and the up-axis turn are both undone.
use crate::override_layer::{OverrideOptions, OverrideReport, override_layer};
use glam::DVec3;
use operandi_core::{Mesh, Scene};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const SET: &str = r#"#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 0.01
    upAxis = "Z"
)

def Xform "World"
{
    def Xform "Box"
    {
        double3 xformOp:translate = (100, 200, 300)
        float xformOp:rotateZ = 30
        uniform token[] xformOpOrder = ["xformOp:translate", "xformOp:rotateZ"]

        def Mesh "BoxMesh" (
            prepend apiSchemas = ["MaterialBindingAPI"]
        )
        {
            int[] faceVertexCounts = [4, 4]
            int[] faceVertexIndices = [0, 1, 2, 3, 3, 2, 4, 5]
            point3f[] points = [(0, 0, 0), (10, 0, 0), (10, 10, 0), (0, 10, 0), (10, 10, 10), (0, 10, 10)]
            rel material:binding = </World/Looks/Red>
        }
    }

    def Mesh "Floor" (
        prepend apiSchemas = ["MaterialBindingAPI"]
    )
    {
        rel material:binding = </World/Looks/Blue>
        int[] faceVertexCounts = [4]
        int[] faceVertexIndices = [0, 1, 2, 3]
        point3f[] points = [(-50, -50, 0), (50, -50, 0), (50, 50, 0), (-50, 50, 0)]
    }

    def Scope "Looks"
    {
        def Material "Red"
        {
        }

        def Material "Blue"
        {
        }
    }
}
"#;

fn scratch() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "operandi-override-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn import(path: &Path) -> Scene {
    let stage = crate::read_stage(path).unwrap();
    crate::import::build(&stage, path, &Default::default(), &crate::FileAssets)
        .unwrap()
        .scene
}

/// The set file in a new folder, and its import.
fn set() -> (PathBuf, Scene) {
    let dir = scratch();
    let file = dir.join("set.usda");
    std::fs::write(&file, SET).unwrap();
    let scene = import(&file);
    (dir, scene)
}

fn item<'a>(scene: &'a Scene, name: &str) -> &'a operandi_core::Item {
    scene
        .items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no {name} in {:?}", names(scene)))
}

fn item_mut<'a>(scene: &'a mut Scene, name: &str) -> &'a mut operandi_core::Item {
    let id = item(scene, name).id;
    scene.item_mut(id).unwrap()
}

fn names(scene: &Scene) -> Vec<&str> {
    scene.items.iter().map(|i| i.name.as_str()).collect()
}

/// Writes the layer for `scene` and imports it.
fn round_trip(
    dir: &Path,
    scene: &Scene,
    options: OverrideOptions,
) -> (String, OverrideReport, Scene) {
    let layer = dir.join("edits.usda");
    let (text, report) = override_layer(&layer, scene, &options).unwrap();
    std::fs::write(&layer, &text).unwrap();
    let back = import(&layer);
    (text, report, back)
}

fn same_place(a: &operandi_core::Item, b: &operandi_core::Item) {
    let (m, n) = (a.transform.matrix(), b.transform.matrix());
    assert!(m.abs_diff_eq(n, 1e-6), "{} at\n{m}\nnot\n{n}", a.name);
}

#[test]
fn an_unedited_scene_writes_a_layer_with_no_opinions() {
    let (dir, scene) = set();
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!(report, OverrideReport::default(), "{text}");
    assert!(!text.contains("over ") && !text.contains("def "), "{text}");
    assert!(text.contains("@./set.usda@"), "{text}");
    assert!(text.contains("upAxis = \"Z\"") && text.contains("metersPerUnit = 0.01"));
    assert_eq!(names(&back), names(&scene));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_moved_item_lands_where_it_was_moved_to() {
    let (dir, mut scene) = set();
    let t = &mut item_mut(&mut scene, "Box").transform;
    t.translation += DVec3::new(0.5, 1.0, -2.0);
    t.rotation.y += 0.3;
    t.scale = DVec3::splat(2.0);
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!(report.moved, 1, "{text}");
    assert!(text.contains("over \"Box\""), "{text}");
    assert!(
        !text.contains("over \"Floor\""),
        "only what changed: {text}"
    );
    same_place(item(&back, "Box"), item(&scene, "Box"));
    same_place(item(&back, "Floor"), item(&scene, "Floor"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn hidden_and_deleted_items_are_hidden_and_deactivated() {
    let (dir, mut scene) = set();
    item_mut(&mut scene, "Box").visible = false;
    let floor = item(&scene, "Floor").id;
    scene.items.retain(|i| i.id != floor);
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!((report.visibility, report.deactivated), (1, 1), "{text}");
    assert!(text.contains("token visibility = \"invisible\""), "{text}");
    assert!(text.contains("active = false"), "{text}");
    assert!(!item(&back, "Box").visible);
    assert!(back.items.iter().all(|i| i.name != "Floor"), "{text}");

    // Shown again, it says so.
    item_mut(&mut scene, "Box").visible = true;
    let mut hidden = import(&dir.join("edits.usda"));
    item_mut(&mut hidden, "Box").visible = true;
    let layer = dir.join("shown.usda");
    let (text, _) = override_layer(&layer, &hidden, &OverrideOptions::default()).unwrap();
    assert!(text.contains("\"inherited\""), "{text}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn moved_points_and_a_new_material_override_the_mesh() {
    let (dir, mut scene) = set();
    let tags: Vec<String> = item(&scene, "Box")
        .mesh
        .faces
        .iter()
        .map(|f| f.material.to_string())
        .collect();
    assert!(tags.iter().all(|t| t == "Red"), "{tags:?}");
    {
        let mesh = &mut *item_mut(&mut scene, "Box").mesh;
        mesh.vertices[4].y += 0.25;
        for f in mesh.faces.iter_mut() {
            f.material = "Blue".into();
        }
    }
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!((report.reshaped, report.rematerialled), (1, 1), "{text}");
    assert!(text.contains("over \"BoxMesh\""), "{text}");
    assert!(text.contains("</World/Looks/Blue>"), "{text}");
    let now = &item(&back, "Box").mesh;
    let want = &item(&scene, "Box").mesh;
    assert_eq!(now.vertices.len(), want.vertices.len());
    for (a, b) in now.vertices.iter().zip(&want.vertices) {
        assert!(a.abs_diff_eq(*b, 1e-5), "{a} {b}");
    }
    assert!(now.faces.iter().all(|f| f.material == "Blue"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn new_polygons_are_reported_or_written_in_full() {
    let (dir, mut scene) = set();
    {
        let mesh = &mut *item_mut(&mut scene, "Box").mesh;
        let faces = &mut *mesh.faces;
        let mut extra = faces[0].clone();
        extra.vertices = vec![0, 3, 5];
        faces.push(extra);
    }
    let (text, report, _) = round_trip(&dir, &scene, OverrideOptions::default());
    assert!(!text.contains("faceVertexCounts"), "{text}");
    assert_eq!(report.not_written.len(), 1, "{report:?}");
    assert!(
        report.summary().contains("polygons changed"),
        "{}",
        report.summary()
    );

    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions { full: true });
    assert_eq!(report.written_in_full, vec!["Box".to_string()], "{text}");
    assert!(report.not_written.is_empty(), "{report:?}");
    assert_eq!(item(&back, "Box").mesh.faces.len(), 3);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_new_item_is_defined_in_full_under_its_parent() {
    let (dir, mut scene) = set();
    scene.new_mesh_named(Some("Crate".into())).unwrap();
    let id = scene.items.last().unwrap().id;
    let parent = item(&scene, "Box").id;
    {
        let crate_item = scene.item_mut(id).unwrap();
        crate_item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
        crate_item.transform.translation = DVec3::new(0.0, 2.0, 0.0);
        crate_item.parent = Some(parent);
    }
    scene.new_mesh_named(Some("Stool 2".into())).unwrap();
    let stool = scene.items.last().unwrap().id;
    {
        let s = scene.item_mut(stool).unwrap();
        s.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
        s.transform.translation = DVec3::new(3.0, 0.0, 1.0);
    }
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!(report.new_items, 2, "{text}");
    assert!(text.contains("def Xform \"Crate\""), "{text}");
    assert!(text.contains("def Xform \"Stool_2\""), "{text}");
    let crate_back = item(&back, "Crate");
    assert_eq!(crate_back.parent, Some(item(&back, "Box").id));
    same_place(crate_back, scene.item(id).unwrap());
    let stool_back = item(&back, "Stool_2");
    same_place(stool_back, scene.item(stool).unwrap());
    let want = &scene.item(stool).unwrap().mesh;
    assert_eq!(stool_back.mesh.faces.len(), want.faces.len());
    for (a, b) in stool_back.mesh.vertices.iter().zip(&want.vertices) {
        assert!(a.abs_diff_eq(*b, 1e-5), "{a} {b}");
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_scene_with_nothing_from_usd_is_refused() {
    let dir = scratch();
    let err = override_layer(
        &dir.join("edits.usda"),
        &Scene::default(),
        &OverrideOptions::default(),
    )
    .unwrap_err();
    assert!(err.contains("Export USD"), "{err}");
    let (dir2, scene) = set();
    let err = override_layer(
        &dir2.join("edits.usdc"),
        &scene,
        &OverrideOptions::default(),
    )
    .unwrap_err();
    assert!(err.contains(".usda"), "{err}");
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(dir2).ok();
}

/// Prims brought in by a sublayer, a reference and a payload take
/// overrides too, from a layer in another folder (fixtures/usd/origins).
#[test]
fn prims_from_arcs_take_overrides() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd/origins/set.usda");
    let mut scene = import(&file);
    for name in ["Rug", "Chair_01", "Lamp"] {
        item_mut(&mut scene, name).transform.translation += DVec3::new(0.0, 0.0, 1.5);
    }
    let dir = scratch();
    let (text, report, back) = round_trip(&dir, &scene, OverrideOptions::default());
    assert_eq!(report.moved, 3, "{text}");
    assert!(report.not_written.is_empty(), "{report:?}");
    for name in ["Rug", "Chair_01", "Lamp"] {
        same_place(item(&back, name), item(&scene, name));
    }
    std::fs::remove_dir_all(dir).ok();
}
