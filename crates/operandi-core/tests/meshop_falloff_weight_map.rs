//! Weight Map Falloff on Mesh Stack operations (GitHub #1376, spec
//! WMF-01..31, meshop_weight_map_falloff.rs).
//!
//! Acceptance criteria:
//! 1. A new Weight Map Falloff is named "Weight Map Falloff (None)",
//!    weighs every point 1 with no map, Strength 100 % (WMF-01, 02, 06).
//! 2. With a map chosen, each point weighs its raw value: signed and above
//!    1 kept, no value = 0; the name follows the map (WMF-03..05).
//! 3. A map the mesh hasn't got weighs every point 0 (WMF-07).
//! 4. Strength multiplies; Invert is 1 − w before Strength (WMF-08/09).
//! 5. In a list with a position falloff, the result isn't clamped
//!    (WMF-Q7, Jason 2026-12-14).
//! 6. Add and Set are one undo step each; save/reopen keeps the settings
//!    at native version 132, and an older version claiming them is
//!    refused.
//! 7. The script commands add and set it.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use glam::DVec3;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::{FalloffBlend, FalloffEdit};
use operandi_core::*;
use serde_json::json;
use std::collections::BTreeMap;

/// Push 0.1·√3: a cube corner at weight w moves 0.1·√3·w outward.
const PUSH: f64 = 0.1 * 1.732_050_807_568_877_2;

fn edit(e: &mut Editor, edit: FalloffEdit) -> Result<()> {
    e.dispatch(Command::MeshOpFalloff(Box::new(edit)))
}
/// A cube whose points 0..3 carry "W" values 0.5, -0.5, 2, (none) ...
fn mapped_cube() -> Mesh {
    let mut c = cube();
    let values: BTreeMap<u32, f64> = [(0, 0.5), (1, -0.5), (2, 2.)].into();
    c.attributes.point_weights.insert("W".into(), values);
    c
}
/// A Push on the mapped cube with one Weight Map Falloff row.
fn pushed() -> (Editor, u64, OpRef, u64) {
    let (mut e, id) = with_base(mapped_cube());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": PUSH }));
    edit(&mut e, FalloffEdit::AddWeightMap { op }).unwrap();
    let f = e
        .scene
        .items
        .iter()
        .filter(|i| i.falloff.is_some())
        .map(|i| i.id)
        .max()
        .unwrap();
    (e, id, op, f)
}
fn set(e: &mut Editor, falloff: u64, map: Option<Option<&str>>, strength: Option<f64>) {
    let map = map.map(|m| m.map(str::to_string));
    edit(
        e,
        FalloffEdit::SetWeightMap {
            falloff,
            map,
            strength,
        },
    )
    .unwrap();
}
/// Each corner's signed weight, from how far the Push moved it.
fn weights(e: &Editor, item: u64) -> Vec<f64> {
    let c = cube();
    ok(e, item)
        .vertices
        .iter()
        .zip(&c.vertices)
        .map(|(p, was)| (p.length() - was.length()) / PUSH)
        .collect()
}
/// The falloff's map and Strength.
fn settings(e: &Editor, f: u64) -> (Option<String>, f64) {
    let item = e.scene.item(f).unwrap();
    let w = item.falloff.as_ref().unwrap().weight_map.clone().unwrap();
    (w.map, w.strength)
}
fn close(got: &[f64], want: &[f64], what: &str) {
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < 1e-9, "{what}: point {i}: got {g}, want {w}");
    }
}
/// The map's weights per corner, with Strength `s` and Invert.
fn want(s: f64, invert: bool) -> Vec<f64> {
    let raw = [0.5, -0.5, 2., 0., 0., 0., 0., 0.];
    raw.iter()
        .map(|&w| (if invert { 1. - w } else { w }) * s)
        .collect()
}

/// 1. A new one: named for None, every point 1, Strength 100 %.
#[test]
fn new_weight_map_falloff_weighs_every_point_one() {
    let (e, id, _, f) = pushed();
    assert_eq!(e.scene.item(f).unwrap().name, "Weight Map Falloff (None)");
    assert_eq!(settings(&e, f), (None, 1.));
    close(&weights(&e, id), &[1.; 8], "None");
}

/// 2 and 3. Raw signed values, no value = 0; a missing map weighs 0.
#[test]
fn chosen_map_gives_raw_values_and_a_missing_map_gives_zero() {
    let (mut e, id, _, f) = pushed();
    set(&mut e, f, Some(Some("W")), None);
    assert_eq!(e.scene.item(f).unwrap().name, "Weight Map Falloff (W)");
    close(&weights(&e, id), &want(1., false), "map W");
    set(&mut e, f, Some(Some("Nope")), None);
    close(&weights(&e, id), &[0.; 8], "missing map");
}

/// 4. Strength scales; Invert comes first.
#[test]
fn strength_scales_after_invert() {
    let (mut e, id, op, f) = pushed();
    set(&mut e, f, Some(Some("W")), Some(0.5));
    close(&weights(&e, id), &want(0.5, false), "50 %");
    edit(
        &mut e,
        FalloffEdit::SetRow {
            op,
            falloff: f,
            enable: None,
            invert: Some(true),
            blend: None,
        },
    )
    .unwrap();
    close(&weights(&e, id), &want(0.5, true), "inverted, 50 %");
}

/// Criterion 5: over a position falloff, the map row (Override) keeps its
/// negative and above-1 weights (WMF-Q7, Jason 2026-12-14).
#[test]
fn a_list_with_a_weight_map_row_is_not_clamped() {
    let (mut e, id) = with_base(mapped_cube());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": PUSH }));
    let everywhere = Falloff::Linear(LinearFalloff {
        start: DVec3::new(0., 10., 0.),
        end: DVec3::new(0., 9., 0.),
        ..Default::default()
    });
    crate::mesh_stack_tools::add_falloff(&mut e, op, everywhere);
    edit(&mut e, FalloffEdit::AddWeightMap { op }).unwrap();
    let f = e
        .scene
        .items
        .iter()
        .filter(|i| i.falloff.is_some())
        .map(|i| i.id)
        .max()
        .unwrap();
    set(&mut e, f, Some(Some("W")), None);
    edit(
        &mut e,
        FalloffEdit::SetRow {
            op,
            falloff: f,
            enable: None,
            invert: None,
            blend: Some(FalloffBlend::Override),
        },
    )
    .unwrap();
    close(&weights(&e, id), &want(1., false), "override, unclamped");
}

/// 6. Undo steps, save/reopen and the native version.
#[test]
fn undo_and_save_reopen_keep_the_settings() {
    let (mut e, id, _, f) = pushed();
    set(&mut e, f, Some(Some("W")), Some(0.25));
    let after = weights(&e, id);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, f), (None, 1.));
    e.dispatch(Command::Redo).unwrap();
    close(&weights(&e, id), &after, "redo");

    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(132));
    let again = persistence::decode(&bytes).unwrap();
    let item = again.item(f).unwrap();
    let w = item.falloff.as_ref().unwrap().weight_map.clone().unwrap();
    assert_eq!(w.map.as_deref(), Some("W"));
    assert_eq!(w.strength, 0.25);

    let text = String::from_utf8(bytes).unwrap();
    let older = text.replacen("\"version\": 132", "\"version\": 131", 1);
    assert_ne!(older, text);
    assert!(persistence::decode(older.as_bytes()).is_err());

    // Undo the add too: the falloff item goes.
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(f).is_none());
}

/// 7. meshop.falloffAdd type:weightmap and meshop.falloffSet map/strength.
#[test]
fn script_commands_add_and_set_it() {
    let (mut e, id) = with_base(mapped_cube());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": PUSH }));
    let at = format!("op:{}:{}", op.item, op.op);
    let run = |e: &mut Editor, line: String| {
        command_line::run_line(e, &line)
            .expect("a headless command")
            .map(|_| ())
    };
    run(&mut e, format!("meshop.falloffAdd op:{at} type:weightmap")).unwrap();
    let f = e
        .scene
        .items
        .iter()
        .filter(|i| i.falloff.is_some())
        .map(|i| i.id)
        .max()
        .unwrap();
    run(
        &mut e,
        format!("meshop.falloffSet falloff:{f} map:W strength:50"),
    )
    .unwrap();
    close(&weights(&e, id), &want(0.5, false), "script");
    run(&mut e, format!("meshop.falloffSet falloff:{f} map:none")).unwrap();
    assert_eq!(settings(&e, f).0, None);
}
