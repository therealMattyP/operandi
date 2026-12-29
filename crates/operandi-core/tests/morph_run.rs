//! A run of Morph Influences is added up in one go (morph_run.rs): the
//! result, every row's own mesh and every row's state must be what the
//! steps give one at a time.
use crate::mesh_stack_tools::with_base;
use glam::DVec3;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_morph_influence::{MorphInfluenceOp, add_morph_influence};
use operandi_core::*;
use serde_json::json;

/// Points on each side of the test grid: more than one block of points.
const SIDE: u32 = 60;

fn at(i: u32) -> DVec3 {
    DVec3::new(f64::from(i % SIDE) * 0.1, 0., f64::from(i / SIDE) * 0.1)
}

/// Relative "all", "patch" and "tail", absolute "abs", on a flat grid.
fn head() -> Mesh {
    let mut mesh = Mesh {
        vertices: (0..SIDE * SIDE).map(at).collect(),
        faces: (0..SIDE - 1)
            .flat_map(|r| (0..SIDE - 1).map(move |c| r * SIDE + c))
            .map(|a| Face {
                vertices: vec![a, a + SIDE, a + SIDE + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    let wave = |v: u32| DVec3::new(0.013, 0.37, -0.007) * (f64::from(v) * 0.7).sin() * 0.1;
    let n = SIDE * SIDE;
    let a = &mut *mesh.attributes;
    let maps = &mut a.relative_morphs;
    maps.insert("all".into(), (0..n).map(|v| (v, wave(v))).collect());
    let patch = (500..700).map(|v| (v, wave(v * 3))).collect();
    maps.insert("patch".into(), patch);
    let tail = (n - 5..n).map(|v| (v, wave(v))).collect();
    maps.insert("tail".into(), tail);
    let abs = (100..2500).map(|v| (v, at(v) + wave(v + 9))).collect();
    maps.insert("abs".into(), abs);
    a.absolute_morphs.insert("abs".into());
    mesh
}

fn step(map: &str, strength: f64) -> MorphInfluenceOp {
    MorphInfluenceOp {
        map_name: map.into(),
        strength,
        ..Default::default()
    }
}

/// `input` after `op`, worked out the plain way: point + strength × (its
/// place in the morph − point), for every point.
fn by_hand(input: &[DVec3], base: &Mesh, op: &MorphInfluenceOp) -> Vec<DVec3> {
    let a = &base.attributes;
    let Some(map) = a.relative_morphs.get(&op.map_name).filter(|_| op.enable) else {
        return input.to_vec();
    };
    let absolute = a.absolute_morphs.contains(&op.map_name);
    (0u32..)
        .zip(input)
        .map(|(v, &p)| {
            let offset = map
                .get(&v)
                .map_or(DVec3::ZERO, |&m| if absolute { m - p } else { m });
            p + (p + offset - p) * op.strength
        })
        .collect()
}

fn build(steps: &[MorphInfluenceOp]) -> (Editor, u64, Vec<u64>) {
    let (mut e, item) = with_base(head());
    let ops = (steps.iter())
        .map(|op| add_morph_influence(&mut e.scene, item, op, None, &[], &[]).unwrap())
        .collect();
    (e, item, ops)
}

fn points(e: &Editor, item: u64) -> Vec<DVec3> {
    let result = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert!(
        result.statuses.iter().all(|s| *s == OpStatus::Ok),
        "{:?}",
        result.statuses
    );
    result.mesh.validate().unwrap();
    result.mesh.vertices.clone()
}

fn mixed_steps() -> Vec<MorphInfluenceOp> {
    let off = MorphInfluenceOp {
        enable: false,
        ..step("all", 1.)
    };
    vec![
        step("all", 0.3),
        step("abs", 0.6),
        step("patch", -1.5),
        step("gone", 1.),
        off,
        step("all", 0.),
        step("tail", 2.),
        step("abs", 0.25),
    ]
}

#[test]
fn a_run_matches_the_steps_one_by_one_to_the_last_bit() {
    let steps = mixed_steps();
    let (e, item, ops) = build(&steps);
    let base = head();
    let mut want = base.vertices.clone();
    let top = points(&e, item);
    for (op, id) in steps.iter().zip(ops) {
        want = by_hand(&want, &base, op);
        // Every row's own mesh too, though nobody had asked for it.
        let scene = &e.scene;
        let row = e
            .mesh_stack
            .level(scene, scene.item(item).unwrap(), Some(id));
        assert_eq!(row.unwrap().0.vertices, want, "after {op:?}");
    }
    assert_eq!(top, want);
}

#[test]
fn dragging_a_step_inside_a_run_reruns_only_from_there() {
    let mut steps = mixed_steps();
    let (mut e, item, ops) = build(&steps);
    points(&e, item);
    for strength in [0.1, 0.8, 0.] {
        steps[2].strength = strength;
        let before = e.mesh_stack.op_runs();
        let mut values = serde_json::Map::new();
        values.insert("strength".into(), json!(strength));
        let op = OpRef { item, op: ops[2] };
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        let base = head();
        let want = (steps.iter()).fold(base.vertices.clone(), |p, op| by_hand(&p, &base, op));
        assert_eq!(points(&e, item), want, "at {strength}");
        assert_eq!(e.mesh_stack.op_runs() - before, 6, "the two below stand");
    }
}

/// A step with an Influence runs by itself, between two runs.
#[test]
fn a_step_with_an_influence_splits_the_run() {
    let mut steps = mixed_steps();
    steps.truncate(3);
    let (mut e, item, ops) = build(&steps);
    let mut mesh = head();
    let half = (0..SIDE * SIDE).map(|v| (v, 0.5)).collect();
    mesh.attributes.point_weights.insert("half".into(), half);
    e.scene.item_mut(item).unwrap().mesh = mesh.into();
    let mut values = serde_json::Map::new();
    values.insert("influenceType".into(), json!(1));
    values.insert("influenceName".into(), json!("half"));
    let op = OpRef { item, op: ops[2] };
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    steps[2].strength *= 0.5;
    let base = head();
    let want = (steps.iter()).fold(base.vertices.clone(), |p, op| by_hand(&p, &base, op));
    let got = points(&e, item);
    let near = got.iter().zip(&want).all(|(a, b)| a.abs_diff_eq(*b, 1e-12));
    assert!(near);
}

/// A step that breaks the mesh still fails alone, and says so.
#[test]
fn a_step_that_breaks_the_mesh_fails_alone() {
    let (mut e, item, _) = build(&[step("all", 0.3), step("fold", 10.), step("patch", 1.)]);
    let mut mesh = head();
    // Point 0 far out of the space a mesh may use.
    let far = [(0, DVec3::X * 5e8)].into_iter().collect();
    mesh.attributes.relative_morphs.insert("fold".into(), far);
    e.scene.item_mut(item).unwrap().mesh = mesh.into();
    let result = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert_eq!(result.statuses[0], OpStatus::Ok);
    assert!(matches!(result.statuses[1], OpStatus::Failed(_)));
    assert_eq!(result.statuses[2], OpStatus::Ok);
    let base = head();
    let steps = [step("all", 0.3), step("patch", 1.)];
    let want = (steps.iter()).fold(base.vertices.clone(), |p, op| by_hand(&p, &base, op));
    assert_eq!(result.mesh.vertices, want);
}
