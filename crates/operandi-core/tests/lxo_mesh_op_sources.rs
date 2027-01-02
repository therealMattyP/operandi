//! Mesh Operations that read other meshes, curves and lists in LXO scenes
//! (spec lxo-mesh-operations LMO-110 to 152): clone sources, bevel
//! profiles, sweeps that keep or lose their source, Loop Slice's own
//! places. The scenes and `sources.json` were measured in the reference.
use super::lxo_mesh_operations::{id, open, steps};
use super::lxo_textures::left_out;
use super::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::lxo::{self, Candidate, Control};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::scene_features::version_of;
use operandi_core::{
    Command, CurveKind, Editor, Face, Mesh, PolygonRepresentation, Scene, persistence,
};
use serde_json::{Value, json};
use std::path::Path;

fn imported(c: Candidate) -> Editor {
    let mut editor = Editor::default();
    let scene = Box::new(c.scene);
    editor.dispatch(Command::ImportScene { scene }).unwrap();
    editor
}

/// Whether both lists have the same points, in any order.
fn same_places(ours: &[DVec3], measured: &[DVec3]) -> bool {
    let mut left = measured.to_vec();
    let all = ours.iter().all(|p| {
        let found = left.iter().position(|q| p.distance(*q) < 1e-3);
        found.map(|at| left.swap_remove(at)).is_some()
    });
    all && left.is_empty()
}

/// Every scene ends with the measured points and as many polygons, also
/// after saving and opening again.
#[test]
fn finished_meshes_match_the_measured_points() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lxo-mesh-operations");
    let file = std::fs::read(folder.join("sources.json")).unwrap();
    let measured: serde_json::Map<String, Value> = serde_json::from_slice(&file).unwrap();
    let mut wrong = Vec::new();
    for (scene, meshes) in &measured {
        let mut editor = imported(open(&format!("{scene}.lxo")));
        for again in [false, true] {
            if again {
                let saved = persistence::encode(&editor.scene).unwrap();
                editor.scene = persistence::decode(&saved).unwrap();
            }
            for (name, mesh) in meshes.as_object().unwrap() {
                // A source has no steps of its own.
                let on = id(&editor.scene, name);
                let Some(result) = editor.stack_result(on) else {
                    continue;
                };
                let points: Vec<DVec3> = serde_json::from_value(mesh["points"].clone()).unwrap();
                let polygons = mesh["polygons"].as_u64().unwrap() as usize;
                if result.mesh.faces.len() != polygons
                    || !same_places(&result.mesh.vertices, &points)
                {
                    let (p, f) = (result.mesh.vertices.len(), result.mesh.faces.len());
                    wrong.push(format!("{scene} {name} (again: {again}): {p} {f}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The importer says nothing is missing where nothing is, and names what
/// does nothing.
#[test]
fn the_report_is_true() {
    for name in ["p4-clone-two-items", "z2-curve6", "p4-loopslice-string"] {
        let c = open(&format!("{name}.lxo"));
        let raw = |k: &str| k.starts_with("ITEM.") || k.starts_with("VMAP.");
        let named = |k: &&String| k.contains("not imported") && !raw(k);
        let lost = c.report.omissions.keys().filter(named);
        assert_eq!(lost.count(), 0, "{name}: {:?}", c.report.omissions);
    }
    // LMO-111: a profile on an Edge Bevel does nothing, so the step is on.
    let c = open("p4-edgebevel-profile.lxo");
    assert!(steps(&c.scene, "Box")[0].enabled);
    assert_eq!(left_out(&c, "bevel profiles"), 1);
}

/// LMO-147: the sweep's element type says whether the source stays.
#[test]
fn a_sweep_keeps_or_loses_its_source() {
    let e = imported(open("z3-quad-edge.lxo"));
    let kept = e.stack_result(id(&e.scene, "Profile")).unwrap();
    assert_eq!((kept.mesh.vertices.len(), kept.mesh.faces.len()), (24, 19));
    let e = imported(open("z3-cube-polysel1.lxo"));
    let taken = e.stack_result(id(&e.scene, "Box")).unwrap();
    assert_eq!(
        (taken.mesh.vertices.len(), taken.mesh.faces.len()),
        (28, 23)
    );
}

/// LMO-146: a profile without height leaves the plain bevel, and the step
/// says why.
#[test]
fn a_flat_profile_leaves_the_plain_bevel() {
    let e = imported(open("z2-xz.lxo"));
    let r = e.stack_result(id(&e.scene, "Box")).unwrap();
    assert_eq!((r.mesh.vertices.len(), r.mesh.faces.len()), (12, 10));
    let OpStatus::Noted(notes) = &r.statuses[0] else {
        panic!("{:?}", r.statuses)
    };
    assert!(notes[0].text.contains("height"), "{}", notes[0].text);
}

/// LMO-113: a text whose way of separating numbers isn't measured is
/// named, and Loop Slice keeps Count and Mode.
#[test]
fn a_list_from_an_unknown_text_is_named() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lxo-mesh-operations");
    let mut file = std::fs::read(folder.join("p4-loopslice-string.lxo")).unwrap();
    let at = (0..file.len()).filter(|&i| file[i..].starts_with(b"word\0"));
    for at in at.collect::<Vec<_>>() {
        file[at..at + 4].copy_from_slice(b"line");
    }
    let c = lxo::parse(&file, &mut Control::new(&mut |_| true)).unwrap();
    assert_eq!(left_out(&c, "array"), 1, "{:?}", c.report.omissions);
    assert!(
        steps(&c.scene, "Plate")[0]
            .kind
            .values()
            .get("array")
            .is_none()
    );
}

fn quad() -> Mesh {
    let corners = [(0., 0.), (0., 1.), (1., 1.), (1., 0.)];
    let mut m = Mesh {
        vertices: corners.map(|(x, z)| DVec3::new(x, 0., z)).to_vec(),
        ..Default::default()
    };
    m.faces.push(face(4));
    m
}
fn face(n: u32) -> Face {
    Face {
        vertices: (0..n).collect(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}
fn polyline(points: &[[f64; 3]]) -> Mesh {
    let mut m = Mesh {
        vertices: points.iter().copied().map(DVec3::from_array).collect(),
        ..Default::default()
    };
    m.faces.push(face(points.len() as u32));
    m.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    }];
    m
}
/// Another item with `mesh`.
fn other(e: &mut Editor, mesh: Mesh) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}
fn version(scene: &Scene) -> u32 {
    let saved = persistence::encode(scene).unwrap();
    assert!(&persistence::decode(&saved).unwrap() == scene);
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    saved["version"].as_u64().unwrap() as u32
}

/// Each new setting is saved only once it is used, and then the file asks
/// for an Operandi that has it.
#[test]
fn scenes_without_the_new_settings_save_as_before() {
    let cases = [
        ("poly.bevel.item", "profileCurve", "bevel_profile_curves"),
        ("array.clone.item", "sources", "clone_sources"),
        ("curve.extrude.item", "source", "curve_extrude_source"),
        ("curve.extrude.item", "pivot", "curve_extrude_pivot"),
        ("edge.bevel.item", "autoWeld", "edge_bevel_step_auto_weld"),
        ("radial.sweep.item", "source", "radial_sweep_source"),
        ("poly.loopSlice.item", "array", "loop_slice_positions"),
    ];
    for (kind, key, feature) in cases {
        let needed = version_of(feature).unwrap();
        let (mut e, item) = with_base(quad());
        let curve = other(&mut e, polyline(&[[0.; 3], [1., 1., 0.]]));
        let op = add(&mut e, item, kind, json!({}));
        if kind == "edge.bevel.item" {
            // A new step starts with Even Width on, which is newer still.
            let values = serde_json::Map::from_iter([("evenWidth".to_owned(), json!(false))]);
            e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        }
        assert!(version(&e.scene) < needed, "{kind}");
        let value = match key {
            "profileCurve" => json!(curve),
            "sources" => json!([curve]),
            "source" | "pivot" => json!(2),
            "autoWeld" => json!(true),
            _ => json!("20 50"),
        };
        let values = serde_json::Map::from_iter([(key.to_owned(), value)]);
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        assert!(version(&e.scene) >= needed, "{kind}");
        e.dispatch(Command::Undo).unwrap();
        assert!(version(&e.scene) < needed, "{kind}");
    }
}

/// A Profile Curve made here works like an imported one, and follows the
/// curve when it is edited.
#[test]
fn a_profile_curve_is_live() {
    let (mut e, item) = with_base(quad());
    let curve = other(
        &mut e,
        polyline(&[[1., 0., 0.], [1., 1., 0.], [0., 1., 0.]]),
    );
    let values = json!({"shift": 0.25, "group": false, "segments": 3, "profileCurve": curve});
    add(&mut e, item, "poly.bevel.item", values);
    // Three rings of four points on the old four: straight up, then in.
    let m = ok(&e, item);
    assert_eq!(m.vertices.len(), 16);
    let top = m
        .vertices
        .iter()
        .filter(|v| (v.y - 0.25).abs() < 1e-9)
        .count();
    assert_eq!(top, 8);
    let taller = polyline(&[[1., 0., 0.], [1., 4., 0.], [0., 4., 0.]]);
    e.scene.item_mut(curve).unwrap().mesh = taller.into();
    let after = e.stack_result(item).unwrap().mesh.vertices.clone();
    assert!(!same_places(&after, &m.vertices));
}
