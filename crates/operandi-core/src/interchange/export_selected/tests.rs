//! The spec's test scene, rule by rule.
use super::*;
use crate::interchange::import;
use crate::{Item, Mesh};
use glam::{DMat4, DVec3};

/// A folder of its own per test, deleted at the end.
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "operandi-export-selected-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn id(scene: &Scene, name: &str) -> u64 {
    scene.items.iter().find(|i| i.name == name).unwrap().id
}

fn edit<'a>(scene: &'a mut Scene, name: &str) -> &'a mut Item {
    let id = id(scene, name);
    scene.item_mut(id).unwrap()
}

/// A unit cube named `name`, its polygons tagged `material`.
fn cube(scene: &mut Scene, name: &str, parent: Option<&str>, at: DVec3, material: &str) {
    let parent = parent.map(|p| id(scene, p));
    scene.new_mesh().unwrap();
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    for face in &mut mesh.faces {
        face.material = material.into();
    }
    let item = scene.items.last_mut().unwrap();
    item.name = name.into();
    item.parent = parent;
    item.transform.translation = at;
    item.mesh = mesh.into();
}

/// Parent > (A > (Child, HiddenChild), Inst of A), Other, Hidden.
fn scene() -> Scene {
    let mut s = Scene::default();
    cube(&mut s, "Parent", None, DVec3::X, "Grey");
    let parent = edit(&mut s, "Parent");
    parent.transform.rotation.y = 30f64.to_radians();
    parent.transform.scale = DVec3::splat(2.);
    cube(&mut s, "A", Some("Parent"), DVec3::Y * 3., "Red");
    cube(&mut s, "Child", Some("A"), DVec3::Y * 2., "Blue");
    cube(&mut s, "HiddenChild", Some("A"), DVec3::Z * 2., "Red");
    edit(&mut s, "HiddenChild").visible = false;
    cube(&mut s, "Inst", Some("Parent"), DVec3::X * 11., "");
    edit(&mut s, "Inst").instance_of = Some(id(&s.clone(), "A"));
    cube(&mut s, "Other", None, DVec3::X * 5., "Green");
    cube(&mut s, "Hidden", None, DVec3::X * 7., "Green");
    edit(&mut s, "Hidden").visible = false;
    s.sync_instances(None);
    s.validate().unwrap();
    s
}

const JUST: SelectedOptions = SelectedOptions {
    all_layers: false,
    separate: false,
    just_layers: true,
};
const PLAIN: SelectedOptions = SelectedOptions {
    just_layers: false,
    ..JUST
};

/// The names in the file, before its format writes it.
fn held(scene: &Scene, picked: &[&str], format: ExportFormat, o: SelectedOptions) -> Vec<String> {
    let picked: Vec<u64> = picked.iter().map(|n| id(scene, n)).collect();
    let files = files(scene, &picked, Path::new("x"), format, o).unwrap();
    let keep = contents(scene, &files[0].items, format, o);
    let names = scene.items.iter().filter(|i| keep.contains(&i.id));
    names.map(|i| i.name.clone()).collect()
}

fn cut(scene: &Scene, picked: &[&str]) -> Scene {
    let keep = picked.iter().map(|n| id(scene, n)).collect();
    cut_down(scene, &keep, &mut Vec::new()).unwrap()
}

#[test]
fn h1_to_h3_what_comes_along() {
    use ExportFormat::{Lxo, Obj};
    let s = scene();
    let below = ["A", "Child", "HiddenChild"];
    assert_eq!(held(&s, &["A"], Lxo, PLAIN), below);
    assert_eq!(held(&s, &["A"], Lxo, JUST), ["A"]);
    for o in [PLAIN, JUST] {
        assert_eq!(held(&s, &["A", "Other"], Lxo, o), ["A", "Other"]);
    }
    // F1: OBJ never brings children.
    assert_eq!(held(&s, &["A"], Obj, PLAIN), ["A"]);
    // S5: every mesh, hidden ones too, but no instances.
    let all = SelectedOptions {
        all_layers: true,
        ..PLAIN
    };
    let meshes = ["Parent", "A", "Child", "HiddenChild", "Other", "Hidden"];
    assert_eq!(held(&s, &[], Lxo, all), meshes);
}

#[test]
fn h5_to_h7_parenting_is_kept_only_to_a_direct_parent_and_nothing_moves() {
    let s = scene();
    let place = |s: &Scene, name: &str| s.world_matrix(id(s, name)).unwrap();
    let same = |a: DMat4, b: DMat4| assert!(a.abs_diff_eq(b, 1e-9), "{a} {b}");
    for (picked, child_parent) in [
        (&["A", "Child"][..], Some("A")),
        (&["Parent", "Child"][..], None),
        (&["Child"][..], None),
    ] {
        let only = cut(&s, picked);
        assert_eq!(only.items.len(), picked.len());
        let parent = only.item(id(&only, "Child")).unwrap().parent;
        assert_eq!(parent, child_parent.map(|p| id(&only, p)));
        same(place(&only, "Child"), place(&s, "Child"));
        only.validate().unwrap();
    }
}

#[test]
fn a_lone_instance_keeps_its_mesh_and_one_with_its_source_stays_linked() {
    let s = scene();
    let lone = cut(&s, &["Inst"]);
    assert_eq!(lone.items[0].instance_of, None);
    assert_eq!(lone.items[0].mesh.faces.len(), 6);
    let both = cut(&s, &["A", "Inst"]);
    let inst = both.item(id(&both, "Inst")).unwrap();
    assert_eq!(inst.instance_of, Some(id(&both, "A")));
}

/// Every format core writes by itself, for the cases the spec lists as
/// losing data: a lone instance, a hidden mesh, a child without its parent.
#[test]
fn every_format_keeps_the_geometry() {
    let s = scene();
    let folder = Folder::new("formats");
    let formats = ExportFormat::ALL.into_iter().filter(|f| !f.is_usd());
    for format in formats {
        for name in ["Inst", "Hidden", "Child"] {
            for o in [PLAIN, JUST] {
                let path = folder.0.join(format!("{name}.{}", format.extension()));
                let report = export_layers(&s, &[id(&s, name)], &path, format, o)
                    .unwrap_or_else(|e| panic!("{format:?} {name}: {e}"));
                assert_eq!((report.items, report.polygons), (1, 6), "{format:?} {name}");
                assert!(path.exists());
            }
        }
    }
}

#[test]
fn a_child_alone_reads_back_where_it_was() {
    let s = scene();
    let folder = Folder::new("place");
    for format in [ExportFormat::Obj, ExportFormat::Glb, ExportFormat::Lxo] {
        let path = folder.0.join(format!("child.{}", format.extension()));
        export_layers(&s, &[id(&s, "Child")], &path, format, JUST).unwrap();
        let back = match format {
            ExportFormat::Lxo => {
                crate::lxo::load(&path, &mut crate::lxo::Control::new(&mut |_| true))
                    .unwrap()
                    .scene
            }
            _ => import(&path).unwrap().scene,
        };
        let item = back.items.iter().find(|i| i.is_mesh()).unwrap();
        let world = back.world_matrix(item.id).unwrap();
        let ys = (item.mesh.vertices.iter()).map(|p| world.transform_point3(*p).y);
        let (low, high) = ys.fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
        assert!((high - low - 2.).abs() < 1e-5, "{format:?} {low} {high}");
        assert!((low + high - 20.).abs() < 1e-4, "{format:?} {low} {high}");
    }
}

/// M1, M2: only used materials, and with Just Layers only their names.
#[test]
fn just_layers_keeps_material_names_without_settings() {
    let mut s = scene();
    for name in ["Red", "Green"] {
        let material = crate::Material::default();
        s.shader_tree.ensure_material(name, &material).unwrap();
        s.materials.insert(name.into(), material);
    }
    let folder = Folder::new("materials");
    for (o, colored) in [(PLAIN, true), (JUST, false)] {
        let path = folder.0.join("a.obj");
        export_layers(&s, &[id(&s, "A")], &path, ExportFormat::Obj, o).unwrap();
        let mtl = std::fs::read_to_string(path.with_extension("mtl")).unwrap();
        assert!(mtl.contains("newmtl Red"), "{mtl}");
        assert!(!mtl.contains("Green"), "{mtl}");
        assert_eq!(mtl.contains("Kd "), colored, "{mtl}");
    }
    let mut bare = s.clone();
    strip_materials(&mut bare).unwrap();
    assert!(bare.shader_tree.material_for_tag("Red").is_none());
    assert_eq!(
        bare.item(id(&bare, "A")).unwrap().mesh.faces[0].material,
        "Red"
    );
    bare.validate().unwrap();
}

/// D1, D2: a new default camera in glTF, beside a selected one.
#[test]
fn defaults_are_added_unless_just_layers() {
    let mut s = scene();
    let settings = camera_light::new_scene_camera_settings();
    let camera = s.add_camera(settings, Default::default()).unwrap();
    let folder = Folder::new("defaults");
    let picked = [id(&s, "Other"), camera];
    for (o, cameras) in [(PLAIN, 2), (JUST, 1)] {
        let path = folder.0.join("x.gltf");
        export_layers(&s, &picked, &path, ExportFormat::Gltf, o).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["cameras"].as_array().unwrap().len(), cameras);
    }
}

#[test]
fn separate_files_are_named_after_their_layers() {
    let mut s = scene();
    edit(&mut s, "Hidden").name = "other".into();
    let settings = camera_light::new_scene_camera_settings();
    let camera = s.add_camera(settings, Default::default()).unwrap();
    let folder = Folder::new("separate");
    let o = SelectedOptions {
        separate: true,
        ..JUST
    };
    let picked = [id(&s, "Other"), id(&s, "other"), camera];
    let report = export_layers(&s, &picked, &folder.0, ExportFormat::StlBinary, o).unwrap();
    assert_eq!(report.files, 2);
    assert!(report.notes.iter().any(|n| n.starts_with("Skipped")));
    assert_eq!(folder.names(), ["Other.stl", "other (2).stl"]);
    // N4: a slash fails that file and keeps the ones before it.
    edit(&mut s, "other").name = "up/../../out".into();
    let error = export_layers(&s, &picked, &folder.0, ExportFormat::Geo, o).unwrap_err();
    assert!(error.contains("1 file(s) already written"), "{error}");
}

#[test]
fn nothing_selected_is_refused() {
    let s = scene();
    let refused = export_layers(&s, &[], Path::new("x"), ExportFormat::Obj, PLAIN);
    assert_eq!(refused.unwrap_err(), NOTHING_SELECTED);
}

/// A selected group brings its contents, which LXO keeps in place.
#[test]
fn a_group_exports_its_contents_to_lxo() {
    let mut s = scene();
    let parent = edit(&mut s, "Parent");
    parent.mesh = Mesh::default().into();
    let folder = Folder::new("group");
    let path = folder.0.join("group.lxo");
    let picked = [id(&s, "Parent")];
    let report = export_layers(&s, &picked, &path, ExportFormat::Lxo, PLAIN).unwrap();
    assert_eq!(report.items, 4, "A, Child, HiddenChild and Inst");
}

/// glTF's Export Type preference filters by the selection too, which is
/// used up by then.
#[test]
fn gltf_export_type_does_not_narrow_the_selection_again() {
    let s = scene();
    let folder = Folder::new("gltf-type");
    let path = folder.0.join("x.glb");
    let before = io_options();
    for kind in GltfExportType::ALL {
        set_io_options(IoOptions {
            gltf_export: kind,
            ..before.clone()
        });
        let ids = [id(&s, "Other")];
        let one = export_only(&path, &s, &ids, ExportFormat::Glb);
        assert_eq!(io_options().gltf_export, kind, "the preference is put back");
        assert_eq!(one.unwrap().items, 1, "{kind:?}");
    }
    set_io_options(before);
}

/// Two instances without their source share one mesh in the file.
#[test]
fn instances_without_their_source_still_share_its_mesh() {
    let mut s = scene();
    cube(&mut s, "Inst2", None, DVec3::X * 20., "");
    edit(&mut s, "Inst2").instance_of = Some(id(&s.clone(), "Inst"));
    s.sync_instances(None);
    let only = cut(&s, &["Inst", "Inst2"]);
    let (one, two) = (id(&only, "Inst"), id(&only, "Inst2"));
    assert_eq!(only.item(one).unwrap().instance_of, None);
    assert_eq!(only.item(two).unwrap().instance_of, Some(one));
    assert_eq!(only.item(two).unwrap().mesh.faces.len(), 6);
}

/// An Instancer exports its copies, with or without what it copies.
#[test]
fn an_instancer_brings_its_copies() {
    let mut s = scene();
    let instancer = s.add_replicator().unwrap();
    let (points, copied) = (id(&s, "Other"), id(&s, "Child"));
    let mut settings = crate::replicator::Replicator {
        point_source: points,
        prototype: copied,
        ..Default::default()
    };
    settings.density = 100.;
    s.item_mut(instancer).unwrap().replicator = Some(settings.into());
    let shown = crate::replicator::expand(&s, &s, false).unwrap();
    let folder = Folder::new("instancer");
    let path = folder.0.join("copies.obj");
    let report = export_layers(&shown, &[instancer], &path, ExportFormat::Obj, JUST).unwrap();
    assert_eq!(report.items, 8, "a copy on each corner of Other");
}
