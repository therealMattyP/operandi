//! Morph Influence Strength through FBX and glTF (FXM-04/05/05a/05b/11,
//! GLM-01/02).
use super::*;
use crate::meshops::meshop_morph_influence::{
    MorphInfluenceOp, add_morph_influence, morph_influences,
};
use crate::time_tick::Tick;
use std::fs;

fn scratch(file: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "operandi-morph-strength-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join(file)
}

/// A box named Probe with relative morphs M (point 6 up 0.25) and N
/// (point 7 along +Z 0.5), kept order M, N.
fn probe() -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.name = "Probe".into();
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let a = &mut mesh.attributes;
    a.relative_morphs
        .insert("M".into(), BTreeMap::from([(6, DVec3::new(0., 0.25, 0.))]));
    a.relative_morphs
        .insert("N".into(), BTreeMap::from([(7, DVec3::new(0., 0., 0.5))]));
    item.mesh = mesh.into();
    scene
}

fn influence(scene: &mut Scene, map: &str, strength: f64, enable: bool) -> u64 {
    let id = scene.items[0].id;
    let settings = MorphInfluenceOp {
        enable,
        map_name: map.into(),
        strength,
        use_local: false,
    };
    add_morph_influence(scene, id, &settings, None, &[], &[]).unwrap()
}

fn write(scene: &Scene, file: &str) -> (std::path::PathBuf, ExportReport) {
    let path = scratch(file);
    let format = export_format_of_path(path.to_str().unwrap()).unwrap();
    let report = export(&path, scene, format).unwrap();
    (path, report)
}

/// DeformPercent of each channel, by name, as ufbx reads the file.
fn deform_percent(scene: &Scene) -> Vec<(String, f64)> {
    let (path, _) = write(scene, "probe.fbx");
    let bytes = fs::read(&path).unwrap();
    let fbx = ufbx::load_memory(&bytes, ufbx::LoadOpts::default()).unwrap();
    let mesh = fbx.meshes.iter().next().unwrap();
    (mesh.blend_deformers[0].channels.iter())
        .map(|c| (c.element.name.to_string(), (c.weight * 1000.).round() / 10.))
        .collect()
}

fn gltf_weights(scene: &Scene) -> serde_json::Value {
    let (path, _) = write(scene, "probe.gltf");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    json["meshes"][0]["weights"].clone()
}

/// FXM-04, GLM-01: Strength × 100 on the map's channel; a map with no
/// Morph Influence is written at 0.
#[test]
fn fxm_04_glm_01_strength_is_written() {
    let mut scene = probe();
    influence(&mut scene, "M", 0.3, true);
    assert_eq!(
        deform_percent(&scene),
        [("M".into(), 30.), ("N".into(), 0.)]
    );
    assert_eq!(gltf_weights(&scene), serde_json::json!([0.3, 0.0]));
}

/// FXM-05a: with two influences on one map the last one wins, not the
/// sum (30 % then 50 % → 50; swapped → 30).
#[test]
fn fxm_05a_last_influence_wins() {
    for (first, last) in [(0.3, 0.5), (0.5, 0.3)] {
        let mut scene = probe();
        influence(&mut scene, "M", first, true);
        influence(&mut scene, "M", last, true);
        assert_eq!(deform_percent(&scene)[0], ("M".into(), last * 100.));
        assert_eq!(gltf_weights(&scene)[0], serde_json::json!(last));
    }
}

/// FXM-05b: an influence with Enable off writes 0.
#[test]
fn fxm_05b_disabled_influence_writes_zero() {
    let mut scene = probe();
    influence(&mut scene, "N", 0.7, false);
    assert_eq!(deform_percent(&scene)[1], ("N".into(), 0.));
    assert_eq!(gltf_weights(&scene), serde_json::json!([0.0, 0.0]));
}

/// FXM-05: keyed Strength is written at the current frame and the notes
/// say the keys were left out.
#[test]
fn fxm_05_keyed_strength_is_written_at_the_current_frame() {
    let mut scene = probe();
    let id = scene.items[0].id;
    let settings = MorphInfluenceOp {
        map_name: "M".into(),
        strength: 0.0,
        ..Default::default()
    };
    let keys = [(Tick::from_seconds(0.), 0.0), (Tick::from_seconds(1.), 1.0)];
    add_morph_influence(&mut scene, id, &settings, None, &keys, &[]).unwrap();
    scene.time.current = Tick::from_seconds(1.);
    assert_eq!(deform_percent(&scene)[0], ("M".into(), 100.));
    for file in ["probe.fbx", "probe.gltf"] {
        let (_, report) = write(&scene, file);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.contains("Morph Influence keys not written")),
            "{file}: {:?}",
            report.notes
        );
    }
}

/// FXM-11: each channel comes back with a Morph Influence named
/// "<mesh>_<channel>" at DeformPercent ÷ 100, Enable on.
#[test]
fn fxm_11_fbx_import_adds_an_influence_per_channel() {
    let mut scene = probe();
    influence(&mut scene, "M", 0.4, true);
    let (path, _) = write(&scene, "probe.fbx");
    let back = import(&path).unwrap().scene;
    let item = &back.items[0];
    let got = morph_influences(&back, item.id, None, Tick::default());
    let summary: Vec<(Option<String>, String, f64, bool)> = (got.into_iter())
        .map(|i| {
            let s = i.settings;
            (
                i.label,
                s.map_name,
                (s.strength * 1e6).round() / 1e6,
                s.enable,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (Some("Probe_M".into()), "M".into(), 0.4, true),
            (Some("Probe_N".into()), "N".into(), 0.0, true),
        ]
    );
}

/// A hand-written ASCII FBX: one triangle, blend shape channel M moving
/// point 2, and a linear DeformPercent curve 0 → 80 over one second.
const ANIMATED_FBX: &str = r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {
	FBXHeaderVersion: 1003
	FBXVersion: 7400
}
Objects:  {
	Geometry: 100, "Geometry::Tri", "Mesh" {
		Vertices: *9 {
			a: 0,0,0,1,0,0,0,1,0
		}
		PolygonVertexIndex: *3 {
			a: 0,1,-3
		}
	}
	Model: 200, "Model::Tri", "Mesh" {
	}
	Deformer: 300, "Deformer::Tri_blendShape", "BlendShape" {
		Version: 100
	}
	Deformer: 400, "SubDeformer::M", "BlendShapeChannel" {
		Version: 100
		DeformPercent: 20
		FullWeights: *1 {
			a: 100
		}
	}
	Geometry: 500, "Geometry::M", "Shape" {
		Version: 100
		Indexes: *1 {
			a: 2
		}
		Vertices: *3 {
			a: 0,0.5,0
		}
		Normals: *3 {
			a: 0,0,0
		}
	}
	AnimationStack: 600, "AnimStack::Take 001", "" {
	}
	AnimationLayer: 700, "AnimLayer::BaseLayer", "" {
	}
	AnimationCurveNode: 800, "AnimCurveNode::DeformPercent", "" {
		Properties70:  {
			P: "d|DeformPercent", "Number", "", "A",20
		}
	}
	AnimationCurve: 900, "AnimCurve::", "" {
		Default: 20
		KeyVer: 4009
		KeyTime: *2 {
			a: 0,46186158000
		}
		KeyValueFloat: *2 {
			a: 0,80
		}
		KeyAttrFlags: *1 {
			a: 4
		}
		KeyAttrDataFloat: *4 {
			a: 0,0,0,0
		}
		KeyAttrRefCount: *1 {
			a: 2
		}
	}
}
Connections:  {
	C: "OO",200,0
	C: "OO",100,200
	C: "OO",300,100
	C: "OO",400,300
	C: "OO",500,400
	C: "OO",700,600
	C: "OO",800,700
	C: "OP",800,400, "DeformPercent"
	C: "OP",900,800, "d|DeformPercent"
}
"#;

/// FXM-11: a DeformPercent curve becomes Strength keys (÷ 100), its
/// linear shape kept.
#[test]
fn fxm_11_deform_percent_curve_becomes_strength_keys() {
    let path = scratch("animated.fbx");
    fs::write(&path, ANIMATED_FBX).unwrap();
    let back = import(&path).unwrap().scene;
    let item = &back.items[0];
    let at = |s: f64| {
        let i = &morph_influences(&back, item.id, Some("M"), Tick::from_seconds(s))[0];
        (i.settings.strength * 1e6).round() / 1e6
    };
    assert_eq!((at(0.), at(0.5), at(1.)), (0.0, 0.4, 0.8));
    let op = morph_influences(&back, item.id, None, Tick::default())[0].op;
    let key = crate::animation::ChannelKey::new(item.id, &format!("op{op}.strength"));
    let curve = &back.animation.channels[&key].curve;
    assert_eq!(curve.keys.len(), 2);
    assert_eq!(curve.keys[0].slope_out, crate::anim_curve::Slope::Linear);
    assert_eq!(curve.keys[1].slope_in, crate::anim_curve::Slope::Linear);
}

/// GLM-02: default weights become one Morph Influence per target (named
/// like its map, MIF-01) at that Strength.
#[test]
fn glm_02_weights_come_back_as_influences() {
    let mut scene = probe();
    influence(&mut scene, "N", 0.25, true);
    let (path, report) = write(&scene, "probe.glb");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let back = import(&path).unwrap();
    assert!(
        !back.notes.iter().any(|n| n.contains("weight")),
        "{:?}",
        back.notes
    );
    let item = back.scene.items.iter().find(|i| i.is_mesh()).unwrap();
    let got: Vec<(Option<String>, f64)> =
        morph_influences(&back.scene, item.id, None, Tick::default())
            .into_iter()
            .map(|i| (i.label, i.settings.strength))
            .collect();
    assert_eq!(got, [(Some("M".into()), 0.0), (Some("N".into()), 0.25)]);
}

/// GLM-02: an animation channel with path `weights` becomes Strength keys
/// on every target's influence, LINEAR kept as Linear slopes.
#[test]
fn glm_02_weights_animation_becomes_keys() {
    use base64::Engine;
    let (path, _) = write(&probe(), "probe.gltf");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // Times 0 s and 2 s; weights (M, N) = (0, 1) then (1, 0.5).
    let floats: [f32; 6] = [0., 2., 0., 1., 1., 0.5];
    let bytes: Vec<u8> = floats.iter().flat_map(|f| f.to_le_bytes()).collect();
    let buffers = json["buffers"].as_array_mut().unwrap();
    buffers.push(serde_json::json!({
        "byteLength": bytes.len(),
        "uri": format!(
            "data:application/octet-stream;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        ),
    }));
    let buffer = buffers.len() - 1;
    let views = json["bufferViews"].as_array_mut().unwrap();
    views.push(serde_json::json!({"buffer": buffer, "byteOffset": 0, "byteLength": 8}));
    views.push(serde_json::json!({"buffer": buffer, "byteOffset": 8, "byteLength": 16}));
    let view = views.len() - 2;
    let accessors = json["accessors"].as_array_mut().unwrap();
    accessors.push(serde_json::json!({
        "bufferView": view, "componentType": 5126, "count": 2, "type": "SCALAR",
        "min": [0.0], "max": [2.0],
    }));
    accessors.push(serde_json::json!({
        "bufferView": view + 1, "componentType": 5126, "count": 4, "type": "SCALAR",
    }));
    let accessor = accessors.len() - 2;
    let node = (json["nodes"].as_array().unwrap().iter())
        .position(|n| n.get("mesh").is_some())
        .unwrap();
    json["animations"] = serde_json::json!([{
        "samplers": [{"input": accessor, "output": accessor + 1, "interpolation": "LINEAR"}],
        "channels": [{"sampler": 0, "target": {"node": node, "path": "weights"}}],
    }]);
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let back = import(&path).unwrap();
    assert!(
        !back.notes.iter().any(|n| n.contains("animation")),
        "{:?}",
        back.notes
    );
    let item = back.scene.items.iter().find(|i| i.is_mesh()).unwrap();
    let at = |s: f64| -> Vec<f64> {
        morph_influences(&back.scene, item.id, None, Tick::from_seconds(s))
            .iter()
            .map(|i| (i.settings.strength * 1e6).round() / 1e6)
            .collect()
    };
    assert_eq!(at(0.), [0.0, 1.0]);
    assert_eq!(at(1.), [0.5, 0.75]);
    assert_eq!(at(2.), [1.0, 0.5]);
}
