//! Falloffs on Mesh Operations in LXO scenes
//! (`lxo/mesh_op_falloff_import.rs`, spec lxo-mesh-operations LMO-60 to 63
//! and 90 to 101). The scenes and their weights were measured in the
//! reference.
use super::lxo_mesh_op_selections::{alike, editor, finished, outlines, there};
use super::lxo_mesh_operations::{id, on_box, open, steps};
use super::lxo_textures::Set::{self, N, T};
use super::lxo_textures::left_out;
use operandi_core::meshop_tool_chain::resolve;
use operandi_core::persistence;

use serde_json::Value;

fn measured() -> Value {
    serde_json::from_str(include_str!("fixtures/lxo-mesh-operations/falloffs.json")).unwrap()
}

/// The weight of every point is the measured one: places, turns, scales,
/// decays, Mirror, Strength, Invert, a moved mesh with and without the
/// falloff under it, a weight map, and off.
#[test]
fn falloffs_weigh_what_was_measured() {
    let mut wrong = Vec::new();
    for (name, meshes) in measured()["weights"].as_object().unwrap() {
        let c = open(&format!("{name}.lxo"));
        for (mesh, weights) in meshes.as_object().unwrap() {
            let step = &steps(&c.scene, mesh)[0];
            if !step.enabled {
                wrong.push(format!("{name} off: {:?}", c.report.omissions));
                break;
            }
            let item = c.scene.item(id(&c.scene, mesh)).unwrap();
            let chain = resolve(&c.scene, item.id, &step.falloffs);
            let here = if chain.is_empty() {
                vec![1.; item.mesh.vertices.len()]
            } else {
                chain.point_weights(&item.mesh)
            };
            let there: Vec<f64> = serde_json::from_value(weights.clone()).unwrap();
            let far = here.iter().zip(&there).map(|(a, b)| (a - b).abs());
            let far = far.fold(0., f64::max);
            if here.len() != there.len() || far > 1e-3 {
                wrong.push(format!("{name} {mesh}: {far}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A Push and a Polygon Bevel under a falloff make the measured polygons.
/// The bevel has 16 more: the reference leaves the four polygons with a
/// corner of weight 0 as they are, ours bevels them a little (LMO-Q10).
#[test]
fn shaped_steps_make_the_measured_meshes() {
    for (name, meshes) in measured()["finished"].as_object().unwrap() {
        let c = open(&format!("{name}.lxo"));
        assert_eq!(left_out(&c, "falloff"), 0, "{:?}", c.report.omissions);
        let editor = editor(c);
        for mesh in meshes.as_object().unwrap().keys() {
            let (points, polygons) = finished(&editor, mesh);
            let here = outlines(&points, &polygons);
            let (points, polygons) = there(meshes, mesh);
            let mut left = outlines(&points, &polygons);
            let more = if name == "d7-falloff" { 16 } else { 0 };
            assert_eq!(here.len(), left.len() + more, "{name}");
            left.retain(|p| !here.iter().any(|q| alike(p, q)));
            assert!(left.is_empty(), "{name}: {left:?}");
        }
    }
}

/// The first falloff linked counts and the others are listed (LMO-61).
#[test]
fn only_the_first_falloff_counts() {
    let c = open("b3c-falloffs.lxo");
    let mesh = c.scene.items.iter().find(|i| i.mesh_stack.is_some());
    let step = &steps(&c.scene, &mesh.unwrap().name)[0];
    assert!(step.enabled);
    let [row] = &step.falloffs[..] else { panic!() };
    assert_eq!(c.scene.item(row.falloff).unwrap().name, "F first");
    assert_eq!(left_out(&c, "behind another one"), 1);
}

/// What has no match here switches the step off and is listed.
#[test]
fn falloffs_that_cannot_come_in() {
    let c = open("v1-radial-power.lxo");
    assert!(!steps(&c.scene, "Strip X")[0].enabled);
    assert_eq!(left_out(&c, "Power or Gaussian"), 5);

    let with = |step: &str, kind: &str, settings: &[(&str, Set)]| {
        let mut f = on_box(step, &[]);
        f.item(kind, "Falloff", 30, &[("tool", 20, 0)], settings);
        let c = f.import();
        let on = steps(&c.scene, "Box")[0].enabled;
        (on, left_out(&c, "their steps come in switched off"))
    };
    let push = "xfrm.push.item";
    assert_eq!(with(push, "falloff.linear", &[]), (true, 0));
    let held = (false, 1);
    assert_eq!(with(push, "falloff.capsule", &[]), held);
    assert_eq!(with(push, "symmetry.tool.item", &[]), held);
    assert_eq!(with(push, "falloff.linear", &[("range", N(0.))]), held);
    assert_eq!(
        with(push, "falloff.linear", &[("deformMode", T("rotYZ"))]),
        held
    );
    assert_eq!(with(push, "falloff.radial", &[("core", N(1.))]), held);
    let half = [("strength", N(0.5))];
    assert_eq!(with("prim.cube.item", "falloff.linear", &half), held);
    // A step that adds points isn't shaped by a falloff here.
    assert_eq!(with("subdivide.tool.item", "falloff.linear", &[]), held);
}

/// Keys on the falloff's settings and place move it (LMO-100). Strength has
/// no channel here: it keeps its value and the keys are listed. Save and
/// reopen keeps the falloffs.
#[test]
fn keys_and_saving() {
    let c = open("v1-strength-keys.lxo");
    assert!(steps(&c.scene, "Strip X")[0].enabled);
    assert_eq!(left_out(&c, "keyed falloff.linear channels"), 1);
    let editor = editor(open("v1-strength-invert.lxo"));
    let again = persistence::decode(&persistence::encode(&editor.scene).unwrap()).unwrap();
    assert_eq!(steps(&again, "Strip X"), steps(&editor.scene, "Strip X"));
    assert!(again == editor.scene);
}
