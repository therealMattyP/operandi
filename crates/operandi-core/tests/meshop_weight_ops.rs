//! Grow, Jitter, Remap and Smooth Weight as Mesh Stack ops, checked
//! against the measured numbers in spec meshops-weight-poly-bezier-2026-12-16
//! (WPB-GW/JW/RW/SW; the numbers are its raw tables).
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, only, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::{Value, json};

fn quad(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// `n` quads in a row along X, one metre each, as the spec's strips:
/// row 0 is points 0..=n (z = 0), row 1 is points n+1..=2n+1 (z = 1).
fn rows(n: u32) -> Mesh {
    let mut m = Mesh::default();
    for z in 0..2 {
        for i in 0..=n {
            m.vertices.push(DVec3::new(f64::from(i), 0., f64::from(z)));
        }
    }
    for i in 0..n {
        m.faces.push(quad(vec![i, i + 1, n + 2 + i, n + 1 + i]));
    }
    m.validate().unwrap();
    m
}

/// A 5 x 5-point grid of quads: point `5 j + i` at (i, 0, j).
fn grid() -> Mesh {
    let mut m = Mesh::default();
    for j in 0..5 {
        for i in 0..5 {
            m.vertices.push(DVec3::new(f64::from(i), 0., f64::from(j)));
        }
    }
    for j in 0..4 {
        for i in 0..4 {
            let a = 5 * j + i;
            m.faces.push(quad(vec![a, a + 1, a + 6, a + 5]));
        }
    }
    m.validate().unwrap();
    m
}

/// `base` with weight map `name` holding `w` for each listed point.
fn with_map(mut base: Mesh, name: &str, w: &[(u32, f64)]) -> Mesh {
    base.attributes
        .point_weights
        .insert(name.into(), w.iter().copied().collect());
    base
}

/// rows(n) with map "W" set to `w[i]` on both points of column i (None
/// leaves the column unset).
fn columns(n: u32, w: &[Option<f64>]) -> Mesh {
    let mut list = Vec::new();
    for (i, v) in w.iter().enumerate() {
        if let Some(v) = v {
            list.push((i as u32, *v));
            list.push((n + 1 + i as u32, *v));
        }
    }
    with_map(rows(n), "W", &list)
}

/// Row 0 of map `name` on rows(n), as printed in the spec's tables.
fn row0(m: &Mesh, name: &str, n: u32) -> Vec<Option<f64>> {
    let map = &m.attributes.point_weights[name];
    (0..=n).map(|i| map.get(&i).copied()).collect()
}

/// Row 1 of map `name` on rows(n).
fn row1(m: &Mesh, name: &str, n: u32) -> Vec<Option<f64>> {
    let map = &m.attributes.point_weights[name];
    (0..=n).map(|i| map.get(&(n + 1 + i)).copied()).collect()
}

/// Spec-table shorthand: a number, or -1 for "no value".
fn table(v: &[f64]) -> Vec<Option<f64>> {
    v.iter().map(|&x| (x >= -0.5).then_some(x)).collect()
}

/// `got` matches the spec's 4-decimal table.
fn same(got: &[Option<f64>], want: &[f64]) {
    let want = table(want);
    let ok = got.len() == want.len()
        && got.iter().zip(&want).all(|(g, w)| match (g, w) {
            (Some(g), Some(w)) => (g - w).abs() < 6e-5,
            (None, None) => true,
            _ => false,
        });
    assert!(ok, "got {got:?}\nwant {want:?}");
}

const U: f64 = -1.;

/// Runs op `id` with `values` on `base` (optionally with the points in
/// `sel` chosen) and returns the result.
fn run(base: Mesh, id: &str, values: Value, sel: Option<&str>) -> Mesh {
    let (mut e, item) = with_base(base);
    let op = add(&mut e, item, id, values);
    if let Some(sel) = sel {
        only(&mut e, op, sel);
    }
    ok(&e, item)
}

/// As `run`, with a Linear falloff from x = 0 (weight 1) to x = 4
/// (weight 0): columns weigh 1 .75 .5 .25 0 0 0.
fn run_with_falloff(base: Mesh, id: &str, values: Value) -> Mesh {
    let (mut e, item) = with_base(base);
    let op = add(&mut e, item, id, values);
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::ZERO,
            end: DVec3::new(4., 0., 0.),
            ..Default::default()
        }),
    );
    ok(&e, item)
}

fn grow(base: Mesh, values: Value) -> Mesh {
    run(base, "setvmap.grow", values, None)
}

#[test]
fn grow_weight_rings_take_the_method_values() {
    let seed = || columns(6, &[Some(1.)]);
    let lin = |steps: f64| grow(seed(), json!({ "MapName": "W", "Steps": steps }));
    same(&row0(&lin(1.), "W", 6), &[1., 1., U, U, U, U, U]);
    same(&row0(&lin(1.5), "W", 6), &[1., 1., 0.5, U, U, U, U]);
    same(&row1(&lin(3.), "W", 6), &[1., 1., 1., 1., U, U, U]);
    let grad = |steps: f64| {
        grow(
            seed(),
            json!({ "MapName": "W", "Steps": steps, "GrowMethod": 0 }),
        )
    };
    same(&row0(&grad(1.), "W", 6), &[1., 0., U, U, U, U, U]);
    same(&row0(&grad(3.), "W", 6), &[1., 0.6667, 0.3333, 0., U, U, U]);
    same(&row0(&grad(1.5), "W", 6), &[1., 0.3333, 0., U, U, U, U]);
    // Linear Gradient: as Linear, but the part ring gets 1 - its part.
    let lg = |steps: f64| {
        grow(
            seed(),
            json!({ "MapName": "W", "Steps": steps, "GrowMethod": 2 }),
        )
    };
    same(&row0(&lg(1.25), "W", 6), &[1., 1., 0.75, U, U, U, U]);
    same(&row0(&lg(2.25), "W", 6), &[1., 1., 1., 0.75, U, U, U]);
    same(&row0(&lin(1.25), "W", 6), &[1., 1., 0.25, U, U, U, U]);
    // The rings' values don't come from the seed's.
    let low = || columns(6, &[Some(0.6)]);
    let m = grow(low(), json!({ "MapName": "W", "Steps": 3.0 }));
    same(&row0(&m, "W", 6), &[0.6, 1., 1., 1., U, U, U]);
    let m = grow(
        low(),
        json!({ "MapName": "W", "Steps": 3.0, "GrowMethod": 0 }),
    );
    same(&row0(&m, "W", 6), &[0.6, 0.6667, 0.3333, 0., U, U, U]);
}

#[test]
fn grow_weight_seeds_are_the_top_weights() {
    let base = || columns(6, &[Some(1.), U_, U_, U_, U_, U_, Some(0.4)]);
    let m = grow(base(), json!({ "MapName": "W", "Steps": 2.0 }));
    same(&row0(&m, "W", 6), &[1., 1., 1., U, U, U, 0.4]);
    // Start Threshold is relative to the highest weight.
    let two = || columns(6, &[Some(1.), U_, U_, U_, U_, U_, Some(0.8)]);
    let thr = |t: f64| {
        grow(
            two(),
            json!({ "MapName": "W", "Steps": 1.0, "HighWeightThreshhold": t }),
        )
    };
    same(&row0(&thr(0.1), "W", 6), &[1., 1., U, U, U, U, 0.8]);
    same(&row0(&thr(0.2), "W", 6), &[1., 1., U, U, U, 1., 0.8]);
    let rel = columns(6, &[Some(0.5), U_, U_, U_, U_, U_, Some(0.42)]);
    let m = grow(
        rel,
        json!({ "MapName": "W", "Steps": 1.0, "HighWeightThreshhold": 0.15 }),
    );
    same(&row0(&m, "W", 6), &[0.5, 1., U, U, U, U, 0.42]);
}

/// Shorthand for an unset column in `columns`.
const U_: Option<f64> = None;

#[test]
fn grow_weight_keeps_the_larger_weight() {
    let base = || columns(6, &[Some(1.), U_, Some(0.3), Some(0.9), U_, Some(0.2), U_]);
    let m = grow(base(), json!({ "MapName": "W", "Steps": 3.0 }));
    same(&row0(&m, "W", 6), &[1., 1., 1., 1., U, 0.2, U]);
    let m = grow(
        base(),
        json!({ "MapName": "W", "Steps": 3.0, "GrowMethod": 0 }),
    );
    same(&row0(&m, "W", 6), &[1., 0.6667, 0.3333, 0.9, U, 0.2, U]);
    let zeros = columns(
        6,
        &[
            Some(1.),
            Some(0.),
            Some(0.),
            Some(0.),
            Some(0.),
            Some(0.),
            Some(0.),
        ],
    );
    let m = grow(zeros, json!({ "MapName": "W", "Steps": 2.0 }));
    same(&row0(&m, "W", 6), &[1., 1., 1., 0., 0., 0., 0.]);
}

#[test]
fn grow_weight_connection_type_picks_the_neighbours() {
    let base = || with_map(grid(), "W", &[(12, 1.)]);
    let grown =
        |m: &Mesh| -> Vec<u32> { m.attributes.point_weights["W"].keys().copied().collect() };
    let poly = grow(base(), json!({ "MapName": "W", "Steps": 1.0 }));
    assert_eq!(grown(&poly), vec![6, 7, 8, 11, 12, 13, 16, 17, 18]);
    let edge = grow(
        base(),
        json!({ "MapName": "W", "Steps": 1.0, "connectedVerts": 1 }),
    );
    assert_eq!(grown(&edge), vec![7, 11, 12, 13, 17]);
    let diamond = grow(
        base(),
        json!({ "MapName": "W", "Steps": 2.0, "connectedVerts": 1, "GrowMethod": 0 }),
    );
    let w = &diamond.attributes.point_weights["W"];
    assert_eq!(w.len(), 13);
    assert_eq!((w[&12], w[&7], w[&2], w[&10]), (1., 0.5, 0., 0.));
}

#[test]
fn grow_weight_border_map_and_step_map() {
    let border = |values: Value| {
        let base = with_map(columns(6, &[Some(1.)]), "B", &[(3, 1.), (10, 1.)]);
        grow(base, values)
    };
    let m = border(json!({ "MapName": "W", "Steps": 6.0, "BorderMapName": "B" }));
    same(&row0(&m, "W", 6), &[1., 1., 1., 1., U, U, U]);
    let m = grow(
        columns(6, &[Some(1.)]),
        json!({ "MapName": "W", "Steps": 3.0, "GrowMethod": 0, "SaveStepMap": true }),
    );
    same(&row0(&m, "StepMap", 6), &[U, 0., 1., 2., U, U, U]);
    same(&row0(&m, "W", 6), &[1., 0.6667, 0.3333, 0., U, U, U]);
}

#[test]
fn grow_weight_selection_protects_and_shrink_starts_from_it() {
    let seed = || columns(6, &[Some(1.)]);
    let steps6 = json!({ "MapName": "W", "Steps": 6.0 });
    let m = run(seed(), "setvmap.grow", steps6.clone(), Some("3,10"));
    same(&row0(&m, "W", 6), &[1., 1., 1., U, 1., 1., 1.]);
    let m = run(
        seed(),
        "setvmap.grow",
        steps6,
        Some("1,2,3,4,5,6,8,9,10,11,12,13"),
    );
    same(&row0(&m, "W", 6), &[1., U, U, U, U, U, U]);
    // Shrink: the selection becomes 1.0 and the rings fade in.
    let full = || columns(6, &[Some(1.), Some(1.), Some(1.), Some(1.), Some(1.)]);
    let shrink = |values: Value| run(full(), "setvmap.grow", values, Some("5,6,12,13"));
    let m = shrink(json!({ "MapName": "W", "Steps": 2.0, "GrowShrink": 0 }));
    same(&row0(&m, "W", 6), &[1., 1., 1., 0., 0., 1., 1.]);
    let m = shrink(json!({ "MapName": "W", "Steps": 1.5, "GrowShrink": 0 }));
    same(&row0(&m, "W", 6), &[1., 1., 1., 0.5, 0., 1., 1.]);
    let m = shrink(json!({ "MapName": "W", "Steps": 3.0, "GrowShrink": 0, "GrowMethod": 0 }));
    same(&row0(&m, "W", 6), &[1., 1., 0., 0.3333, 0.6667, 1., 1.]);
    let half = columns(6, &[Some(0.5), Some(0.5), Some(0.5), Some(0.5), Some(0.5)]);
    let m = run(
        half,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 2.0, "GrowShrink": 0 }),
        Some("5,6,12,13"),
    );
    same(&row0(&m, "W", 6), &[0.5, 0.5, 0.5, 0., 0., 1., 1.]);
    // No selection: Shrink changes nothing.
    let m = grow(
        full(),
        json!({ "MapName": "W", "Steps": 2.0, "GrowShrink": 0 }),
    );
    assert_eq!(m, full());
}

#[test]
fn grow_weight_falloff_scales_the_rings() {
    let seed = || columns(6, &[Some(1.)]);
    let m = run_with_falloff(
        seed(),
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 6.0 }),
    );
    same(&row0(&m, "W", 6), &[1., 0.75, 0.5, 0.25, 0., 0., 0.]);
    // Falloff Start Percent 50% of 6 steps: rings 1..3 are not scaled.
    let m = run_with_falloff(
        seed(),
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 6.0, "GrowMethod": 0, "StartFalloff": 0.5 }),
    );
    same(&row0(&m, "W", 6), &[1., 0.8333, 0.6667, 0.5, 0., 0., 0.]);
    // Without a falloff, Falloff Start Percent does nothing.
    let m = grow(
        seed(),
        json!({ "MapName": "W", "Steps": 6.0, "GrowMethod": 0, "StartFalloff": 0.5 }),
    );
    same(
        &row0(&m, "W", 6),
        &[1., 0.8333, 0.6667, 0.5, 0.3333, 0.1667, 0.],
    );
}

#[test]
fn weight_ops_leave_a_blank_or_missing_map_alone() {
    let base = columns(2, &[Some(1.)]);
    for (id, values) in [
        ("setvmap.grow", json!({ "MapName": "W" })),
        ("setvmap.grow", json!({ "MapName": "", "Steps": 2.0 })),
        ("setvmap.grow", json!({ "MapName": "Nope", "Steps": 2.0 })),
        ("setvmap.jitter", json!({ "MapName": "Nope" })),
        ("setvmap.jitter", json!({})),
        ("setvmap.remap", json!({ "MapName": "Nope" })),
        ("setvmap.smooth", json!({ "MapName": "Nope" })),
        ("setvmap.smooth", json!({ "MapName": "W", "Count": 0 })),
        ("setvmap.smooth", json!({ "MapName": "W", "Weight": 0.0 })),
    ] {
        assert_eq!(
            run(base.clone(), id, values.clone(), None),
            base,
            "{id} {values}"
        );
    }
}

fn jitter(base: Mesh, values: Value, sel: Option<&str>) -> Vec<Option<f64>> {
    row0(&run(base, "setvmap.jitter", values, sel), "W", 20)
}

#[test]
fn jitter_weight_follows_one_stream_per_seed() {
    let flat = |w: f64| columns(20, &vec![Some(w); 21]);
    let seed1 = jitter(flat(0.5), json!({ "MapName": "W" }), None);
    assert!(
        seed1
            .iter()
            .all(|w| w.is_some_and(|w| (0. ..1.).contains(&w)))
    );
    assert_eq!(
        seed1,
        jitter(flat(1.), json!({ "MapName": "W" }), None),
        "old values don't matter"
    );
    assert_ne!(
        seed1,
        jitter(flat(0.5), json!({ "MapName": "W", "Seed": 2 }), None)
    );
    // Zero and unset points stay and use up no number.
    let mut ramp: Vec<Option<f64>> = (0..21).map(|i| Some(f64::from(i) / 20.)).collect();
    ramp[2] = None;
    let got = jitter(columns(20, &ramp), json!({ "MapName": "W" }), None);
    assert_eq!((got[0], got[2]), (Some(0.), None));
    assert_eq!((got[1], got[3]), (seed1[0], seed1[1]));
    // With a selection only those points change, the stream in index order.
    let got = jitter(flat(0.5), json!({ "MapName": "W" }), Some("4,3"));
    assert_eq!((got[3], got[4], got[5]), (seed1[0], seed1[1], Some(0.5)));
}

#[test]
fn jitter_weight_ignores_a_falloff() {
    let flat = columns(20, &vec![Some(0.5); 21]);
    let plain = run(
        flat.clone(),
        "setvmap.jitter",
        json!({ "MapName": "W" }),
        None,
    );
    let with = run_with_falloff(flat, "setvmap.jitter", json!({ "MapName": "W" }));
    assert_eq!(plain, with);
}

fn remap(values: Value) -> Vec<Option<f64>> {
    let ramp: Vec<Option<f64>> = (0..=10).map(|i| Some(f64::from(i) / 10.)).collect();
    row0(
        &run(columns(10, &ramp), "setvmap.remap", values, None),
        "W",
        10,
    )
}

#[test]
fn remap_weight_modes_match_the_measured_tables() {
    let inv = [1., 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0.];
    same(&remap(json!({ "MapName": "W" })), &inv);
    // Gradient ignores the ranges.
    same(
        &remap(
            json!({ "MapName": "W", "inputMin": 0.2, "inputMax": 0.8, "outputMin": 0.1, "outputMax": 0.5 }),
        ),
        &inv,
    );
    let inputs = remap(json!({ "MapName": "W", "useInputs": 1, "inputMin": 0.2, "inputMax": 0.8 }));
    assert!(
        (inputs[0].unwrap() + 0.3333).abs() < 1e-4 && (inputs[10].unwrap() - 1.3333).abs() < 1e-4
    );
    same(
        &remap(json!({ "MapName": "W", "useInputs": 1, "outputMin": 1.0, "outputMax": 0.0 })),
        &inv,
    );
    let both = remap(
        json!({ "MapName": "W", "useInputs": 2, "inputMin": 0.2, "inputMax": 0.8,
        "outputMin": 0.1, "outputMax": 0.5 }),
    );
    same(&both[..3], &[1., 0.9667, 0.9]);
    assert!((both[10].unwrap() - 0.3667).abs() < 1e-4);
    // Automatic Input reads the map's own lowest and highest weights.
    let ramp: Vec<Option<f64>> = (0..=10).map(|i| Some(0.2 + 0.08 * f64::from(i))).collect();
    let m = run(
        columns(10, &ramp),
        "setvmap.remap",
        json!({ "MapName": "W", "useInputs": 1, "autoMin": true, "autoMax": true }),
        None,
    );
    let got = row0(&m, "W", 10);
    assert!(
        got.iter()
            .enumerate()
            .all(|(i, w)| (w.unwrap() - i as f64 / 10.).abs() < 1e-9)
    );
}

#[test]
fn remap_weight_writes_every_point_and_the_target_map() {
    let sparse = || columns(10, &[Some(0.), U_, Some(0.4), U_, Some(0.8)]);
    let flip = json!({ "MapName": "W", "useInputs": 1, "outputMin": 1.0, "outputMax": 0.0 });
    let m = run(sparse(), "setvmap.remap", flip, None);
    same(
        &row0(&m, "W", 10),
        &[1., 1., 0.6, 1., 0.2, 1., 1., 1., 1., 1., 1.],
    );
    let m = run(
        sparse(),
        "setvmap.remap",
        json!({ "MapName": "W", "TargetMap": "T" }),
        None,
    );
    assert_eq!(
        m.attributes.point_weights["W"],
        sparse().attributes.point_weights["W"]
    );
    same(
        &row0(&m, "T", 10),
        &[1., 1., 0.6, 1., 0.2, 1., 1., 1., 1., 1., 1.],
    );
    // Only the selected points change.
    let m = run(
        sparse(),
        "setvmap.remap",
        json!({ "MapName": "W" }),
        Some("2"),
    );
    same(&row0(&m, "W", 10), &[0., U, 0.6, U, 0.8, U, U, U, U, U, U]);
}

#[test]
fn remap_weight_falloff_none_ignores_and_after_scales() {
    let ramp: Vec<Option<f64>> = (0..=10).map(|i| Some(f64::from(i) / 10.)).collect();
    let base = || columns(10, &ramp);
    let plain = run(base(), "setvmap.remap", json!({ "MapName": "W" }), None);
    let none = run_with_falloff(base(), "setvmap.remap", json!({ "MapName": "W" }));
    assert_eq!(plain, none);
    let m = run_with_falloff(
        base(),
        "setvmap.remap",
        json!({ "MapName": "W", "falloffType": 2 }),
    );
    same(&row0(&m, "W", 10)[..6], &[1., 0.675, 0.4, 0.175, 0., 0.]);
}

fn smooth(base: Mesh, values: Value) -> Mesh {
    run(base, "setvmap.smooth", values, None)
}

/// rows(10) with a spike of 1.0 on column `at`, 0 elsewhere.
fn spike(at: usize) -> Mesh {
    let mut w = vec![Some(0.); 11];
    w[at] = Some(1.);
    columns(10, &w)
}

#[test]
fn smooth_weight_polygon_formula() {
    let m = smooth(spike(5), json!({ "MapName": "W" }));
    same(&row0(&m, "W", 10)[3..8], &[0., 0.2222, 0.5556, 0.2222, 0.]);
    let m = smooth(spike(5), json!({ "MapName": "W", "Weight": 0.5 }));
    same(&row0(&m, "W", 10)[4..7], &[0.2, 0.6, 0.2]);
    let m = smooth(spike(5), json!({ "MapName": "W", "Weight": 2.0 }));
    same(&row0(&m, "W", 10)[4..7], &[0.2353, 0.5294, 0.2353]);
    let m = smooth(spike(0), json!({ "MapName": "W" }));
    same(&row0(&m, "W", 10)[..3], &[0.6, 0.2222, 0.]);
    let m = smooth(spike(5), json!({ "MapName": "W", "WeightingType": 1 }));
    same(&row0(&m, "W", 10)[4..7], &[0.25, 0.5, 0.25]);
    let g = smooth(
        with_map(grid(), "W", &[(12, 1.)]),
        json!({ "MapName": "W" }),
    );
    let w = &g.attributes.point_weights["W"];
    assert!((w[&12] - 5. / 17.).abs() < 1e-12 && (w[&7] - 2. / 17.).abs() < 1e-12);
    assert!((w[&6] - 1. / 17.).abs() < 1e-12 && w[&0] == 0.);
}

#[test]
fn smooth_weight_later_passes_run_in_point_order() {
    let m = smooth(spike(5), json!({ "MapName": "W", "Count": 2 }));
    same(
        &row0(&m, "W", 10),
        &[
            0., 0., 0., 0.0494, 0.2524, 0.4108, 0.2308, 0.0503, 0.0056, 0.0006, 0.0001,
        ],
    );
    same(
        &row1(&m, "W", 10),
        &[
            0., 0., 0.0055, 0.0643, 0.2502, 0.3826, 0.2191, 0.0618, 0.0138, 0.0023, 0.0006,
        ],
    );
    let m = smooth(spike(5), json!({ "MapName": "W", "Count": 3 }));
    same(
        &row0(&m, "W", 10),
        &[
            0., 0.0006, 0.0139, 0.0888, 0.2449, 0.327, 0.2169, 0.0811, 0.0211, 0.0047, 0.0016,
        ],
    );
}

#[test]
fn smooth_weight_selection_unset_points_and_falloff() {
    // Unset points read as 0 and are written.
    let sparse = columns(10, &[U_, U_, U_, U_, U_, Some(1.)]);
    let m = smooth(sparse, json!({ "MapName": "W" }));
    same(&row0(&m, "W", 10)[3..8], &[0., 0.2222, 0.5556, 0.2222, 0.]);
    // Only the selected points change; the rest still count.
    let m = run(
        spike(5),
        "setvmap.smooth",
        json!({ "MapName": "W" }),
        Some("4,5,15,16"),
    );
    same(&row0(&m, "W", 10)[3..8], &[0., 0.2222, 0.5556, 0., 0.]);
    // The falloff multiplies the result.
    let alt: Vec<Option<f64>> = (0..=10).map(|i| Some(f64::from((i + 1) % 2))).collect();
    let m = run_with_falloff(
        columns(10, &alt),
        "setvmap.smooth",
        json!({ "MapName": "W" }),
    );
    same(
        &row0(&m, "W", 10)[..6],
        &[0.6, 0.3333, 0.2778, 0.1111, 0., 0.],
    );
}

#[test]
fn bad_values_are_refused() {
    for (id, values) in [
        ("setvmap.grow", json!({ "Steps": -1.0 })),
        ("setvmap.grow", json!({ "GrowMethod": 9 })),
        ("setvmap.smooth", json!({ "WeightingType": 4 })),
        ("setvmap.smooth", json!({ "Weight": -1.0 })),
        ("setvmap.remap", json!({ "inputMax": f64::NAN })),
        ("setvmap.remap", json!({ "useInputs": 3 })),
        ("setvmap.remap", json!({ "falloffType": 3 })),
    ] {
        let (mut e, item) = with_base(cube());
        e.scene.select_item(Some(item));
        e.dispatch(Command::MeshOpCreate(id.into())).unwrap();
        let op = mesh_stack_editor::OpRef {
            item,
            op: e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
        };
        let values = values.as_object().unwrap().clone();
        assert!(
            e.dispatch(Command::MeshOpSet { op, values }).is_err(),
            "{id}"
        );
    }
}

#[test]
fn grow_weight_flood_border_counts_two_extra_rings() {
    let base = |border: &[(u32, f64)]| with_map(columns(10, &[Some(1.)]), "B", border);
    let b3 = [(3, 1.), (14, 1.)];
    let flood = |border: &[(u32, f64)], method: u32| {
        grow(
            base(border),
            json!({ "MapName": "W", "Steps": 8.0, "GrowMethod": method,
                "BorderMapName": "B", "BreakBorder": true }),
        )
    };
    let m = flood(&b3, 1);
    same(
        &row0(&m, "W", 10),
        &[1., 1., 1., 1., 1., 1., 1., U, U, U, U],
    );
    let m = flood(&b3, 0);
    same(
        &row0(&m, "W", 10),
        &[1., 0.875, 0.75, 0.625, 0.25, 0.125, 0., U, U, U, U],
    );
    // A border two points wide adds no more.
    let m = flood(&[(3, 1.), (4, 1.), (14, 1.), (15, 1.)], 1);
    same(
        &row0(&m, "W", 10),
        &[1., 1., 1., 1., 1., 1., 1., U, U, U, U],
    );
    // Border values below 1 don't block.
    let m = grow(
        base(&[(3, 0.99), (14, 0.99)]),
        json!({ "MapName": "W", "Steps": 5.0, "BorderMapName": "B" }),
    );
    same(&row0(&m, "W", 10), &[1., 1., 1., 1., 1., 1., U, U, U, U, U]);
}

#[test]
fn jitter_weight_min_and_max_set_the_range() {
    let flat = || columns(20, &vec![Some(0.5); 21]);
    let plain = jitter(flat(), json!({ "MapName": "W" }), None);
    let ranged = jitter(
        flat(),
        json!({ "MapName": "W", "Min": 0.2, "Max": 0.5 }),
        None,
    );
    for (a, b) in plain.iter().zip(&ranged) {
        assert!((0.2 + a.unwrap() * 0.3 - b.unwrap()).abs() < 1e-12);
    }
}

#[test]
fn remap_weight_falloff_before_scales_the_input() {
    let ramp: Vec<Option<f64>> = (0..=10).map(|i| Some(f64::from(i) / 10.)).collect();
    // Before: 1 - (w x F); columns weigh 1 .75 .5 .25 0 ...
    let m = run_with_falloff(
        columns(10, &ramp),
        "setvmap.remap",
        json!({ "MapName": "W", "falloffType": 1 }),
    );
    same(&row0(&m, "W", 10)[..6], &[1., 0.925, 0.9, 0.925, 1., 1.]);
}
