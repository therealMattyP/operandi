//! Clamp, Quantize, Jitter, Cull, Normalize, Smooth and Vertex Map Math on
//! weight maps (spec SPEC-WEIGHT-EXTRAS v1.1). The numbers are the spec's
//! measured ones, on its cube.
use glam::DVec3;
use operandi_core::weight_map_values::WeightMapEdit as E;
use operandi_core::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Weights = BTreeMap<u32, f64>;

/// The spec's cube: 0-1-2-3 and 4-5-6-7 are rings, joined 0-4 .. 3-7.
fn cube() -> Mesh {
    let mut mesh = Mesh::default();
    for y in [0., 1.] {
        for (x, z) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
            mesh.vertices.push(DVec3::new(x, y, z));
        }
    }
    for ring in [
        [0, 1, 2, 3],
        [7, 6, 5, 4],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ] {
        mesh.faces.push(Face {
            vertices: ring.to_vec(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    mesh
}

fn weights(list: &[f64]) -> Weights {
    (0u32..).zip(list.iter().copied()).collect()
}

/// Point 7 has no value.
fn start() -> Weights {
    weights(&[-0.8, -0.3, 0.1, 0.35, 0.5, 0.74, 1.0])
}

fn editor_with(w: Weights) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = cube();
    mesh.attributes.point_weights.insert("W".into(), w);
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.mode = Mode::Vertex;
    e.dispatch(Command::SelectWeightMap(Some("W".into())))
        .unwrap();
    e
}

fn map(e: &Editor, name: &str) -> Weights {
    e.scene.active().unwrap().mesh.attributes.point_weights[name].clone()
}

fn select(e: &mut Editor, points: &[u32]) {
    e.scene.selection.vertices = points.to_vec().into();
}

#[track_caller]
fn assert_close(got: &Weights, want: &Weights) {
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>()
    );
    for (v, w) in want {
        assert!((got[v] - w).abs() < 1e-5, "point {v}: {} not {w}", got[v]);
    }
}

fn after(edit: E, w: Weights, selected: &[u32]) -> Weights {
    let mut e = editor_with(w);
    select(&mut e, selected);
    e.dispatch(Command::EditWeightMap(edit)).unwrap();
    map(&e, "W")
}

#[test]
fn clamp_lowers_only_what_is_above_cutoff() {
    let clamp = E::Clamp { cutoff: 0.4 };
    assert_close(
        &after(clamp, start(), &[]),
        &weights(&[-0.8, -0.3, 0.1, 0.35, 0.4, 0.4, 0.4]),
    );
    // WX-01: selected points only; the empty point stays empty.
    let mut want = start();
    want.insert(6, 0.4);
    assert_close(&after(clamp, start(), &[6, 7]), &want);
}

#[test]
fn quantize_rounds_to_the_nearest_step_and_halves_up() {
    assert_close(
        &after(E::Quantize { amount: 0.25 }, start(), &[]),
        &weights(&[-0.75, -0.25, 0., 0.25, 0.5, 0.75, 1.]),
    );
    assert_close(
        &after(
            E::Quantize { amount: 0.25 },
            weights(&[0.125, -0.125, -0.375, -0.875]),
            &[],
        ),
        &weights(&[0.25, 0., -0.25, -0.75]),
    );
    assert_close(
        &after(E::Quantize { amount: 1. }, weights(&[-2.5, -0.5, 2.5]), &[]),
        &weights(&[-2., 0., 3.]),
    );
}

#[test]
fn jitter_offsets_are_within_amount_and_follow_the_seed() {
    let run = |seed| after(E::Jitter { amount: 0.1, seed }, start(), &[]);
    let one = run(1);
    assert_eq!(one.len(), 7, "the empty point stays empty");
    let mut offsets: Vec<f64> = one.iter().map(|(v, w)| w - start()[v]).collect();
    assert!(offsets.iter().all(|o| o.abs() <= 0.1 + 1e-12));
    offsets.sort_by(f64::total_cmp);
    assert!(offsets[0] < 0. && offsets[6] > 0., "both ways: {offsets:?}");
    assert_eq!(one, run(1));
    assert_ne!(one, run(2));
    // The script line without a seed differs from run to run (WX-30).
    let line = || {
        let mut e = editor_with(start());
        script(&mut e, "operandi.weightMap.jitter", json!({"amount": 0.1}));
        map(&e, "W")
    };
    assert_ne!(line(), line());
}

#[test]
fn cull_removes_low_values_and_hollow_keeps_a_ring() {
    let cull = |hollow| E::Cull {
        cutoff: 0.4,
        hollow,
    };
    let high = Weights::from([(4, 0.5), (5, 0.74), (6, 1.)]);
    assert_close(&after(cull(false), start(), &[]), &high);
    let mut ring = start();
    ring.remove(&3);
    assert_close(&after(cull(true), start(), &[]), &ring);
    // Only selected points lose their value.
    let mut want = start();
    want.remove(&1);
    assert_close(&after(cull(false), start(), &[1, 4]), &want);
}

#[test]
fn normalize_spreads_the_range_of_the_points_it_acts_on() {
    let unit = E::Normalize { min: 0., max: 1. };
    let all = after(unit, start(), &[]);
    assert!((all[&2] - 0.5).abs() < 1e-5 && (all[&3] - 0.63889).abs() < 1e-5);
    assert!(all[&0].abs() < 1e-12 && (all[&6] - 1.).abs() < 1e-12);
    assert!(!all.contains_key(&7));
    let signed = after(E::Normalize { min: -1., max: 1. }, start(), &[]);
    assert!(signed[&2].abs() < 1e-5);
    let mut want = start();
    want.extend([(0, 0.), (2, 0.78261), (3, 1.)]);
    assert_close(&after(unit, start(), &[0, 2, 3]), &want);
    // WX-72: no range, so everything becomes Max.
    assert_close(&after(unit, weights(&[0.4; 7]), &[]), &weights(&[1.; 7]));
    let mut want = start();
    want.insert(3, 1.);
    assert_close(&after(unit, start(), &[3]), &want);
}

#[test]
fn smooth_works_through_the_points_in_order() {
    let smooth = |amount, count| E::Smooth { amount, count };
    let one = after(smooth(1., 1), start(), &[3]);
    let mut want = start();
    want.insert(3, -0.0875);
    assert_close(&one, &want);
    let all = after(smooth(0.5, 1), start(), &[]);
    assert!((all[&0] + 0.21).abs() < 1e-5 && (all[&1] - 0.006).abs() < 1e-5);
    let full = after(smooth(1., 1), start(), &[]);
    let empty = full[&7];
    assert!((empty - 0.23676).abs() < 1e-5, "the empty point: {empty}");
    // WX-81: Count 3 is the pass three times.
    let twice = after(smooth(0.5, 2), all, &[]);
    assert_close(&after(smooth(0.5, 3), start(), &[]), &twice);
    assert_eq!(after(smooth(0., 3), start(), &[]), start());
}

fn script(e: &mut Editor, name: &str, args: Value) {
    command_exec::run(e, name, args.as_object().unwrap()).unwrap();
}

#[test]
fn math_adds_scaled_sources_where_they_have_values() {
    let mut e = editor_with(Weights::from([(0, 0.2), (1, -0.5)]));
    {
        let a = &mut e.scene.active_mut().unwrap().mesh.attributes;
        a.point_weights
            .insert("B".into(), Weights::from([(1, 0.3), (2, 0.4)]));
        a.point_weights
            .insert("D".into(), Weights::from([(0, 9.), (7, 0.7)]));
        a.relative_morphs
            .insert("M".into(), BTreeMap::from([(0, DVec3::new(0.3, -0.4, 0.))]));
    }
    // WX-60 and WX-62: point 7 has no source value and keeps its own.
    script(
        &mut e,
        "operandi.weightMap.math",
        json!({"destination": "D", "aMap": "W", "aScale": 0.5, "aOffset": 0.1}),
    );
    assert_close(
        &map(&e, "D"),
        &Weights::from([(0, 0.15), (1, -0.2), (7, 0.7)]),
    );
    // WX-61, WX-64: A - B; a missing source adds nothing.
    script(
        &mut e,
        "operandi.weightMap.math",
        json!({"destination": "D", "aMap": "W", "bMap": "B", "bScale": -1}),
    );
    assert_close(
        &map(&e, "D"),
        &Weights::from([(0, 0.2), (1, -0.8), (2, -0.4), (7, 0.7)]),
    );
    // WX-63.
    for (mode, want) in [
        ("direct", 0.3),
        ("component", 0.3),
        ("magnitude", 0.5),
        ("maximum", 0.3),
        ("minimum", -0.4),
    ] {
        script(
            &mut e,
            "operandi.weightMap.math",
            json!({"destination": "D", "aMap": "M", "aType": "morf", "aMode": mode}),
        );
        assert!((map(&e, "D")[&0] - want).abs() < 1e-9, "{mode}");
    }
    // Only selected points are written.
    select(&mut e, &[2]);
    script(
        &mut e,
        "operandi.weightMap.math",
        json!({"destination": "D", "aMap": "B", "aScale": 2}),
    );
    let d = map(&e, "D");
    assert!((d[&2] - 0.8).abs() < 1e-9 && (d[&1] + 0.8).abs() < 1e-9);
}

#[test]
fn math_operations_blend_by_amount() {
    // WX-67's own numbers: A 0.6, B 0.2.
    let run = |operation: &str, amount: f64, old: Option<f64>| {
        let mut e = editor_with(Weights::from([(0, 0.6), (1, 0.6)]));
        let a = &mut e.scene.active_mut().unwrap().mesh.attributes;
        a.point_weights
            .insert("B".into(), Weights::from([(0, 0.2)]));
        a.point_weights
            .insert("D".into(), old.map(|w| (0, w)).into_iter().collect());
        script(
            &mut e,
            "operandi.weightMap.math",
            json!({"destination": "D", "operation": operation, "amount": amount, "aMap": "W", "bMap": "B"}),
        );
        map(&e, "D")
    };
    for (operation, want) in [
        ("add", 0.8),
        ("multiply", 0.12),
        ("average", 0.4),
        ("subtract", 0.4),
        ("divide", 3.),
    ] {
        let got = run(operation, 1., None)[&0];
        assert!((got - want).abs() < 1e-9, "{operation}: {got}");
    }
    assert!((run("add", 0.5, Some(1.))[&0] - 0.9).abs() < 1e-9);
    // Point 1 has no B: dividing would divide by zero, so it stays empty.
    assert!(!run("divide", 1., None).contains_key(&1));
    assert_eq!(run("add", 0., Some(1.)), Weights::from([(0, 1.)]));
}

#[test]
fn an_edit_is_one_undo_step_and_a_refused_one_changes_nothing() {
    let mut e = editor_with(start());
    let steps = e.history.undo.len();
    e.dispatch(Command::EditWeightMap(E::Clamp { cutoff: 0.4 }))
        .unwrap();
    let clamped = map(&e, "W");
    assert_eq!(e.history.undo.len(), steps + 1);
    let saved = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        saved.active().unwrap().mesh.attributes.point_weights["W"],
        clamped
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(map(&e, "W"), start());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(map(&e, "W"), clamped);
    // Nothing to change: no step.
    e.dispatch(Command::EditWeightMap(E::Clamp { cutoff: 5. }))
        .unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);

    let before = e.scene.clone();
    for bad in [
        E::Quantize { amount: 0. },
        E::Clamp { cutoff: f64::NAN },
        E::Smooth {
            amount: -1.,
            count: 1,
        },
    ] {
        assert!(e.dispatch(Command::EditWeightMap(bad)).is_err());
    }
    e.dispatch(Command::SelectWeightMap(None)).unwrap();
    let err = e
        .dispatch(Command::EditWeightMap(E::Clamp { cutoff: 0. }))
        .unwrap_err();
    assert!(err.contains("Select a weight map"), "{err}");
    assert_eq!(e.scene, before);
}

#[test]
fn a_map_with_corner_values_is_refused() {
    let mut e = editor_with(start());
    let mut rows = vec![vec![None; 4]; 6];
    rows[1][2] = Some(0.9);
    e.scene
        .active_mut()
        .unwrap()
        .mesh
        .attributes
        .corner_weights
        .insert("W".into(), rows);
    let err = e
        .dispatch(Command::EditWeightMap(E::Clamp { cutoff: 0.4 }))
        .unwrap_err();
    assert!(err.contains("per polygon"), "{err}");
    assert_eq!(map(&e, "W"), start());
}

#[test]
fn edges_and_polygons_stand_for_their_points() {
    let mut e = editor_with(start());
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = vec![(5, 6)].into();
    e.dispatch(Command::EditWeightMap(E::Clamp { cutoff: 0. }))
        .unwrap();
    let mut want = start();
    want.extend([(5, 0.), (6, 0.)]);
    assert_close(&map(&e, "W"), &want);
}

/// WX-131's 4-segment 1 m cube is a 5 x 5 grid on each side; one side is
/// enough for the measured distances. Point (x, z) is index x + 5 z.
fn grid() -> Mesh {
    let mut mesh = Mesh::default();
    for z in 0..5 {
        for x in 0..5 {
            mesh.vertices
                .push(DVec3::new(f64::from(x) * 0.25, 0., f64::from(z) * 0.25));
        }
    }
    for z in 0..4u32 {
        for x in 0..4u32 {
            let v = x + 5 * z;
            mesh.faces.push(Face {
                vertices: vec![v, v + 5, v + 6, v + 1],
                ..cube().faces[0].clone()
            });
        }
    }
    mesh
}

fn falloff(e: &mut Editor, radius: f64, connectivity: bool) -> Weights {
    let args = json!({"name": "W", "radius": radius, "connectivity": connectivity});
    command_exec::run(e, "operandi.weightMap.falloff", args.as_object().unwrap()).unwrap();
    e.scene.active().unwrap().mesh.attributes.point_weights["W"].clone()
}

fn assert_near(got: Option<&f64>, want: f64) {
    let got = *got.expect("a value");
    assert!((got - want).abs() < 1e-12, "{got} is not {want}");
}

#[test]
fn falloff_weight_fades_from_the_selected_points() {
    let mut e = editor_with(weights(&[0.5; 7]));
    e.scene.active_mut().unwrap().mesh = grid().into();
    // Nothing selected: every point 1, and the map is made and selected.
    e.selected_weight_map = None;
    assert_eq!(falloff(&mut e, 0.6, true), weights(&[1.; 25]));
    assert_eq!(e.selected_weight_map.as_deref(), Some("W"));
    // From a corner, along edges: 0.25 away, the diagonal at 0.5, then the
    // first ring past Radius at 0 and nothing further out.
    e.scene.selection.vertices = vec![0].into();
    let w = falloff(&mut e, 0.6, true);
    assert_near(w.get(&0), 1.);
    assert_near(w.get(&1), 1. - 0.25 / 0.6);
    assert_near(w.get(&6), 1. - 0.5 / 0.6);
    assert_eq!(w.get(&3), Some(&0.));
    assert_eq!(w.get(&7), Some(&0.));
    assert_eq!(w.get(&4), None);
    assert_eq!(w.len(), 10);
    // Straight: the diagonal is 0.3536 away, and no 0 is stored.
    let w = falloff(&mut e, 0.6, false);
    assert_near(w.get(&6), 1. - 0.125f64.sqrt() / 0.6);
    assert_eq!(
        w.keys().copied().collect::<Vec<_>>(),
        [0, 1, 2, 5, 6, 7, 10, 11]
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.active().unwrap().mesh.attributes.point_weights["W"].len(),
        10
    );
}

#[test]
fn falloff_weight_measures_from_the_nearest_source() {
    let mut e = editor_with(Weights::new());
    e.scene.active_mut().unwrap().mesh = grid().into();
    let sources = [0u32, 3, 9, 16, 22];
    e.scene.selection.vertices = sources.to_vec().into();
    let w = falloff(&mut e, 0.4, false);
    let points = grid().vertices;
    for (v, p) in points.iter().enumerate() {
        let d = sources
            .iter()
            .map(|&s| p.distance(points[s as usize]))
            .fold(f64::INFINITY, f64::min);
        match w.get(&(v as u32)) {
            Some(&got) => assert!((got - (1. - d / 0.4)).abs() < 1e-12, "point {v}"),
            None => assert!(d >= 0.4, "point {v}"),
        }
    }
    let bad = json!({"radius": 0});
    let bad = bad.as_object().unwrap();
    assert!(command_exec::run(&mut e, "operandi.weightMap.falloff", bad).is_err());
}

/// `W` after mirroring into `dest` across X, on a cube centred on it.
/// Points 0, 3, 4, 7 are on the − side; 1, 2, 5, 6 their partners.
fn mirrored(w: Weights, dest: Weights, points: &[u32], into: &str) -> (Weights, Weights) {
    let mut e = editor_with(w);
    let mut mesh = Mesh::clone(&e.scene.active().unwrap().mesh);
    for p in &mut mesh.vertices {
        p.x -= 0.5;
    }
    if !dest.is_empty() {
        mesh.attributes.point_weights.insert("D".into(), dest);
    }
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.vertices = points.to_vec().into();
    let args = json!({"source": "W", "dest": into});
    let run = |e: &mut Editor| {
        command_exec::run(e, "operandi.weightMap.mirror", args.as_object().unwrap())
    };
    assert!(run(&mut e).is_err(), "Symmetry is off");
    e.symmetry = symmetry::Symmetry::x();
    run(&mut e).unwrap();
    let maps = &e.scene.active().unwrap().mesh.attributes.point_weights;
    (
        maps["W"].clone(),
        maps.get("D").cloned().unwrap_or_default(),
    )
}

#[test]
fn mirror_into_the_same_map_lets_the_plus_side_win() {
    let w = Weights::from([(0, 0.1), (1, 0.7), (5, 0.3), (7, 0.2)]);
    let (w, _) = mirrored(w, Weights::new(), &[], "W");
    let want = [(0, 0.7), (1, 0.7), (4, 0.3), (5, 0.3), (6, 0.2), (7, 0.2)];
    assert_eq!(w, Weights::from(want));
}

#[test]
fn mirror_into_another_map_reflects_the_whole_source() {
    let w = Weights::from([(0, 0.1), (1, 0.7), (5, 0.3)]);
    let (after, d) = mirrored(w.clone(), Weights::new(), &[], "D");
    assert_eq!(after, w, "the source stays as it is");
    assert_eq!(d, Weights::from([(0, 0.7), (1, 0.1), (4, 0.3)]));
    // The destination's other values stay.
    let (_, d) = mirrored(w.clone(), Weights::from([(0, 0.9), (2, 0.55)]), &[], "D");
    assert_eq!(d, Weights::from([(0, 0.7), (1, 0.1), (2, 0.55), (4, 0.3)]));
    // With a point selected, only its partner is written.
    let (_, d) = mirrored(w, Weights::new(), &[5], "D");
    assert_eq!(d, Weights::from([(4, 0.3)]));
}

#[test]
fn mirror_keeps_points_on_the_plane() {
    let mut mesh = grid();
    for p in &mut mesh.vertices {
        p.x -= 0.5;
    }
    let w = Weights::from([(2, 0.4), (0, 0.2)]);
    mesh.attributes.point_weights.insert("W".into(), w);
    let x = symmetry::Symmetry::x();
    let all = Default::default();
    assert!(weight_map_mirror::mirror_weight_map(&mut mesh, x, "W", "D", &all).unwrap());
    let d = &mesh.attributes.point_weights["D"];
    assert_eq!(*d, Weights::from([(2, 0.4), (4, 0.2)]));
}

#[test]
fn set_vertex_writes_one_point_and_ignores_unknown_ones() {
    let mut e = editor_with(Weights::from([(0, 0.5)]));
    let mut set = |name: &str, point: u32| {
        let args = json!({"name": name, "point": point, "value": 0.25});
        command_exec::run(
            &mut e,
            "operandi.weightMap.setVertex",
            args.as_object().unwrap(),
        )
        .unwrap();
        e.scene
            .active()
            .unwrap()
            .mesh
            .attributes
            .point_weights
            .clone()
    };
    let want = BTreeMap::from([("W".to_owned(), Weights::from([(0, 0.5), (3, 0.25)]))]);
    assert_eq!(set("W", 3), want);
    assert_eq!(set("W", 8), want);
    assert_eq!(set("Nope", 3), want);
}
