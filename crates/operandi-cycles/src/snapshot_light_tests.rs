//! Lights in both snapshots (Kit hooks P1, B1): the render snapshot (ORS)
//! and the kit query `operandi.scene.snapshot` describe each light with
//! the one core function, so a live bridge reading the query gets what a
//! helper renderer reading ORS gets.
use super::*;
use operandi_core::camera_light::{
    AreaShape, LightFalloff, LightKind, LightLinking, LightSettings, LinkMode,
};
use operandi_core::evaluate::Purpose;
use operandi_core::render_snapshot as ors;
use operandi_core::{Editor, Mesh, Transform};
use serde_json::{Value, json};

fn view() -> View {
    View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

fn at(x: f64) -> Transform {
    Transform {
        translation: DVec3::new(x, 3., 0.),
        ..Default::default()
    }
}

/// Every light kind, a mesh light glowing with a box, a coloured dome,
/// light linking to a group, a light group, Dissolve, a half-opaque light
/// material and a scaled elliptical area light.
pub(super) fn every_light() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let glow = e.scene.selection.item.unwrap();
    e.scene.item_mut(glow).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.5), 0)
        .unwrap()
        .into();
    let group = e.scene.new_group(Some("Lit"), &[glow]).unwrap();
    for (n, kind) in LightKind::ALL.into_iter().enumerate() {
        let mut l = LightSettings::new(kind);
        match kind {
            LightKind::Point => {
                l.falloff = LightFalloff::InverseDistance;
                l.linking = Some(LightLinking {
                    control: true,
                    group: Some(group),
                    mode: LinkMode::Include,
                });
            }
            LightKind::Spot => {
                l.lpe_label = "key".into();
                l.stored.opacity = 0.5;
                l.stored.visible_to_refraction = false;
                l.stored.shadow_color = [0.25, 0.5, 1.0];
            }
            LightKind::Area => {
                l.dissolve = 0.25;
                l.shape = AreaShape::Elliptical;
                l.affect_specular = 0.0;
            }
            LightKind::Mesh => l.prototype = Some(glow),
            LightKind::Dome => l.color = [0.5, 0.25, 1.0],
            LightKind::Photometric => l.photometry_file = "/nonexistent/fixture.ies".into(),
            _ => {}
        }
        let mut t = at(n as f64);
        if kind == LightKind::Area {
            t.scale = DVec3::new(2., 3., 1.);
        }
        e.scene.add_light(l, t).unwrap();
    }
    (e, glow)
}

/// The render snapshot of `e` as a final render makes it.
pub(super) fn ors_of(e: &Editor) -> ors::Snapshot {
    let scene = e.evaluated(Purpose::Final);
    let outputs = scene.shading_tree().render_outputs();
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 64, 48, view(), &outputs);
    snapshot::snapshot(&scene, &meshes, &settings, &["combined".to_owned()])
}

/// `operandi.scene.snapshot`'s answer for `e`.
fn query(e: &Editor, args: Value) -> Value {
    let Value::Object(a) = args else {
        unreachable!("args are an object")
    };
    let text =
        operandi_core::command_registry::scene_snapshot::answer(e, "operandi.scene.snapshot", &a)
            .expect("answers")
            .expect("ok");
    serde_json::from_str(&text).expect("json")
}

/// The query's light kind under ORS's name.
fn ors_kind(kind: &str) -> &str {
    if kind == "directional" {
        "distant"
    } else {
        kind
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn the_kit_snapshot_and_ors_describe_every_light_alike() {
    let (e, glow) = every_light();
    let ors = ors_of(&e);
    let s = query(&e, json!({}));
    let lights = s["lights"].as_array().expect("lights");
    assert_eq!(lights.len(), ors.lights.len(), "the same lights render");
    let mut dome = [0.0; 3];
    for (q, o) in lights.iter().zip(&ors.lights) {
        let Value::Object(q) = q else {
            panic!("a light is an object")
        };
        let Value::Object(ov) = serde_json::to_value(o).unwrap() else {
            unreachable!("ORS lights are objects")
        };
        assert_eq!(q["id"], json!(o.id), "item order");
        assert_eq!(ors_kind(q["kind"].as_str().unwrap()), o.kind);
        assert_eq!(q["name"], json!(o.name));
        // Every key the two share by name, the same value.
        for key in [
            "intensity_unit",
            "dissolve",
            "size",
            "shape",
            "falloff",
            "visibility",
            "light_group",
            "links",
        ] {
            assert_eq!(q.get(key), ov.get(key), "{} {key}", o.name);
        }
        // Keys under older names: colour, intensity,
        // sizes and angles, shadows, camera visibility, the IES file.
        let colour: Vec<f32> = q["color"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_f64().unwrap() as f32)
            .collect();
        assert_eq!(colour, o.colour);
        assert!(close(q["intensity"].as_f64().unwrap(), o.intensity));
        assert_eq!(q["shadows"], json!(o.shadows));
        // Shadow Color: the spot's own, black on the rest.
        let tint = if o.kind == "spot" {
            [0.25, 0.5, 1.0]
        } else {
            [0.0; 3]
        };
        assert_eq!(q["shadow_color"], json!(tint), "{}", o.name);
        assert_eq!(ov["shadow_colour"], json!(tint), "{}", o.name);
        assert_eq!(q["visible_to_camera"], json!(o.visibility.camera));
        let same = |query: &str, ors: &str| {
            if let Some(v) = ov.get(ors) {
                assert!(
                    close(q[query].as_f64().unwrap(), v.as_f64().unwrap()),
                    "{} {query}",
                    o.name
                );
            }
        };
        same("radius", "radius");
        same("length", "length");
        same("spread_angle", "angle_degrees");
        same("cone_angle", "cone_degrees");
        same("soft_edge", "edge_degrees");
        if let Some(ies) = &o.ies_path {
            // By folder names: Windows adds a drive and its own slashes.
            let listed = q["ies"].as_str().unwrap();
            assert!(std::path::Path::new(ies).ends_with(listed));
        }
        // Where it is and where it shines (−Z): ORS rows are the
        // normalised frame, the query's the world matrix.
        let world = q["world"].as_array().unwrap();
        let row = |r: usize| -> DVec3 {
            let v = world[r].as_array().unwrap();
            DVec3::new(
                v[0].as_f64().unwrap(),
                v[1].as_f64().unwrap(),
                v[2].as_f64().unwrap(),
            )
        };
        let t = &o.transform;
        let position = DVec3::new(t[3] as f64, t[7] as f64, t[11] as f64);
        let back = DVec3::new(t[2] as f64, t[6] as f64, t[10] as f64);
        assert!(row(3).abs_diff_eq(position, 1e-5));
        assert!(row(2).normalize().abs_diff_eq(back, 1e-5));
        // A mesh light names the item that glows; ORS the mesh it became.
        if o.kind == "mesh" {
            assert_eq!(q["mesh"], json!(glow));
            assert_eq!(q["use_mesh_transform"], json!(true));
            let index = o.mesh.expect("ORS sends the glowing mesh");
            assert_eq!(ors.meshes[index].id, o.id);
        } else {
            assert!(!q.contains_key("mesh"), "{}", o.name);
        }
        if o.kind == "dome" {
            let r = q["radiance"].as_array().unwrap();
            for (d, v) in dome.iter_mut().zip(r) {
                *d += v.as_f64().unwrap();
            }
        } else {
            assert!(!q.contains_key("radiance"), "{}", o.name);
        }
    }
    let ambient = e.scene.render.gi.ambient_radiance();
    for c in 0..3 {
        assert!(close(
            dome[c] + ambient[c],
            ors.world.dome_radiance[c] as f64
        ));
    }
    assert_eq!(dome, [1.5, 0.75, 3.0], "the coloured dome is in the answer");
}

#[test]
fn the_cheap_and_the_old_answers_keep_their_keys() {
    let (e, _) = every_light();
    // `transforms:true` stays as small as before.
    let t = query(&e, json!({"transforms": true}));
    for l in t["lights"].as_array().unwrap() {
        for key in ["intensity_unit", "visibility", "links", "mesh", "radiance"] {
            assert!(l.get(key).is_none(), "{key} in the cheap answer");
        }
    }
    // Every key a reader of the old answer knows is still there, with
    // its old meaning: Dissolve dims `intensity`, the area keeps its own
    // (unscaled) width.
    let s = query(&e, json!({}));
    let area = s["lights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["kind"] == "area")
        .unwrap();
    for key in [
        "id",
        "name",
        "kind",
        "world",
        "intensity",
        "color",
        "shadows",
        "visible_to_camera",
        "radius",
        "spread_angle",
        "cone_angle",
        "soft_edge",
        "width",
        "height",
        "ellipse",
        "length",
    ] {
        assert!(area.get(key).is_some(), "{key}");
    }
    assert_eq!(area["intensity"], json!(2.25));
    assert_eq!(area["width"], json!(1.0));
    assert_eq!(area["size"], json!([2.0, 3.0]), "size has the scale in it");
    assert_eq!(area["ellipse"], json!(true));
    assert_eq!(area["shape"], json!("ellipse"));
}

#[test]
fn a_mesh_light_without_a_mesh_names_none() {
    let (mut e, _) = every_light();
    for item in &mut e.scene.items {
        if let Some(l) = item.light.as_mut().filter(|l| l.kind == LightKind::Mesh) {
            l.prototype = None;
            l.use_prototype_transform = false;
        }
    }
    let s = query(&e, json!({}));
    let mesh = s["lights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["kind"] == "mesh")
        .unwrap();
    assert_eq!(mesh["mesh"], Value::Null);
    assert_eq!(mesh["use_mesh_transform"], json!(false));
}
