//! Edge Relax Convergence and Arc Approximation on open runs, and the exact
//! curve rule (spec tool-recheck-2026-12-22, ESR-02, 03, 10 and 11).
use glam::DVec3;
use operandi_core::edge_relax::{
    EdgeRelaxOptions, SelectionShape, edge_relax_with, selection_shape,
};
use operandi_core::*;

/// A strip of quads `rows` deep in Z under the profile `line`: point `i` of
/// row `z` is `z * line.len() + i`.
fn sheet(line: &[(f64, f64)], rows: u32) -> Mesh {
    let n = line.len() as u32;
    let vertices = (0..=rows)
        .flat_map(|z| {
            line.iter()
                .map(move |&(x, y)| DVec3::new(x, y, f64::from(z)))
        })
        .collect();
    let faces: Vec<Face> = (0..rows * n)
        .filter(|v| v % n != n - 1)
        .map(|v| Face {
            vertices: vec![v, v + 1, v + n + 1, v + n],
            uv: None,
            material: "M".into(),
            material_label: None,
            smooth: false,
            part: None,
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// A 90 degree corner at (1, 1) bevelled with three edges, `inset0` along
/// the top and `inset1` down the side, the two middle points out of place:
/// 6 x 4 points, 15 polygons.
fn bevelled(inset0: f64, inset1: f64) -> Mesh {
    let (a, b) = ((1. - inset0, 1.), (1., 1. - inset1));
    sheet(&[(-1., 1.), a, (0.8, 0.8), (0.85, 0.75), b, (1., -1.)], 3)
}

/// The run of edges across row `z` of a sheet `n` points wide.
fn run(n: u32, z: u32) -> Vec<(u32, u32)> {
    (0..n - 1).map(|i| (z * n + i, z * n + i + 1)).collect()
}

fn options(f: impl FnOnce(&mut EdgeRelaxOptions)) -> EdgeRelaxOptions {
    let mut o = EdgeRelaxOptions::default();
    f(&mut o);
    o
}

/// The two middle points of row 1 after a relax.
fn middle(m: &Mesh, offset: f64, o: &EdgeRelaxOptions) -> [DVec3; 2] {
    let out = edge_relax_with(m, &run(6, 1), offset, o).unwrap();
    [out.vertices[8], out.vertices[9]]
}

fn check(got: [DVec3; 2], want: [DVec3; 2]) {
    let near = |i: usize| (got[i] - want[i]).length() < 1e-9;
    assert!(near(0) && near(1), "{got:?} is not {want:?}");
}

#[test]
fn both_off_follows_one_cubic_curve() {
    let off = EdgeRelaxOptions::default();
    for (inset0, inset1, offset) in [(0.5, 0.5, 0.), (0.5, 0.5, 0.1), (0.5, 0.6, 0.)] {
        let got = middle(&bevelled(inset0, inset1), offset, &off);
        // A cubic Bezier at thirds: each handle is 4/3 tan(22.5 degrees)
        // times the OTHER side's inset.
        let (r0, r1) = (inset0 + offset, inset1 + offset);
        let k = 4. / 3. * 22.5f64.to_radians().tan();
        let at = |x: f64, y: f64| DVec3::new(x, y, 1.);
        let (a, b) = (at(1. - r0, 1.), at(1., 1. - r1));
        let (h0, h1) = (a + DVec3::X * (k * r1), b + DVec3::Y * (k * r0));
        let third = (a * 8. + h0 * 12. + h1 * 6. + b) / 27.;
        let two_thirds = (a + h0 * 6. + h1 * 12. + b * 8.) / 27.;
        check(got, [third, two_thirds]);
    }
}

#[test]
fn arc_approximation_is_a_true_arc_where_the_ends_allow_one() {
    let arc = options(|o| o.arc_approximation = true);
    let even = bevelled(0.5, 0.5);
    for offset in [0., 0.1] {
        let r = 0.5 + offset;
        let at = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            DVec3::new(1. - r + r * cos, 1. - r + r * sin, 1.)
        };
        check(middle(&even, offset, &arc), [at(60.), at(30.)]);
    }
    // Tension and Depth do nothing to an arc.
    let slack = options(|o| {
        o.arc_approximation = true;
        o.tension = 0.3;
        o.depth = 2.;
    });
    assert_eq!(middle(&even, 0., &slack), middle(&even, 0., &arc));
    // Unequal insets: the same as with it off, Tension included.
    let uneven = bevelled(0.5, 0.6);
    let off = options(|o| o.tension = 0.3);
    let on = options(|o| {
        o.tension = 0.3;
        o.arc_approximation = true;
    });
    assert_eq!(middle(&uneven, 0., &on), middle(&uneven, 0., &off));
    // A straight run stays straight.
    let flat = sheet(&[(0., 0.), (1., 0.), (2., 0.3), (3., 0.), (4., 0.)], 1);
    let out = edge_relax_with(&flat, &run(5, 0), 0., &arc).unwrap();
    assert!((out.vertices[2] - DVec3::X * 2.).length() < 1e-12);
}

#[test]
fn convergence_welds_the_bevel_into_its_corner() {
    let plain = options(|o| o.convergence = true);
    let shaped = options(|o| {
        o.convergence = true;
        o.arc_approximation = true;
        o.tension = 0.3;
        o.depth = 2.;
    });
    for mesh in [bevelled(0.5, 0.5), bevelled(0.5, 0.6)] {
        for (offset, o) in [(0., &plain), (0.1, &plain), (9., &plain), (0.1, &shaped)] {
            let out = edge_relax_with(&mesh, &run(6, 1), offset, o).unwrap();
            assert_eq!((out.vertices.len(), out.faces.len()), (21, 15));
            let corner = DVec3::new(1., 1., 1.);
            assert!(out.vertices.iter().any(|p| (*p - corner).length() < 1e-9));
        }
    }
}

#[test]
fn convergence_of_parallel_ends_lands_halfway() {
    let step = sheet(&[(0., 0.), (1., 0.), (1.2, 0.9), (2., 1.), (4., 1.)], 1);
    let o = options(|o| o.convergence = true);
    let out = edge_relax_with(&step, &run(5, 0), 0., &o).unwrap();
    let half = DVec3::new(1.5, 0.5, 0.);
    assert!(out.vertices.iter().any(|p| (*p - half).length() < 1e-9));
}

/// A 4 x 4 grid whose middle row zig-zags: every row welds, and the two
/// polygons between two welded points go.
#[test]
fn convergence_welds_propagated_rows_too() {
    let mut m = sheet(&[(0., 0.), (1., 0.), (2., 0.), (3., 0.), (4., 0.)], 4);
    for (v, y) in [(11, 0.3), (12, -0.3), (13, 0.3)] {
        m.vertices[v].y = y;
    }
    let o = options(|o| {
        o.convergence = true;
        o.propagate = 2;
    });
    let out = edge_relax_with(&m, &run(5, 2), 0., &o).unwrap();
    assert_eq!((out.vertices.len(), out.faces.len()), (15, 8));
    for (z, y) in [(0., 0.), (1., 0.), (2., 0.6), (3., 0.), (4., 0.)] {
        let at = DVec3::new(2., y, z);
        assert!(
            out.vertices.iter().any(|p| (*p - at).length() < 1e-9),
            "{at}"
        );
    }
}

/// The measured open runs whose ends turn by different amounts (spec
/// add-loop-options-2026-12-02, ERX2), once known differences.
#[cfg(operandi_specs)]
#[test]
fn erx2_open_runs_match() {
    use serde_json::Value;
    let path = std::path::Path::new(env!("OPERANDI_SPECS_DIR"))
        .join("specifications/add-loop-options-2026-12-02/edge-relax-shapes-cases.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let points = |v: &Value| -> Vec<DVec3> {
        let list: Vec<[f64; 3]> = serde_json::from_value(v["points"].clone()).unwrap();
        list.into_iter().map(DVec3::from_array).collect()
    };
    let mut checked = 0;
    for (id, case) in all["cases"].as_object().unwrap() {
        let edges: Vec<(u32, u32)> =
            serde_json::from_value(case["selected_edges"].clone()).unwrap();
        // ERX2-C is a closed loop, which Operandi relaxes its own way (ER-Q02).
        if id.starts_with("ERX2-C") {
            continue;
        }
        let mut o = EdgeRelaxOptions::default();
        for option in case["options"].as_array().unwrap() {
            let value = option[1].as_f64().unwrap();
            match option[0].as_str().unwrap() {
                "tension" => o.tension = value,
                "depth" => o.depth = value,
                other => panic!("{id}: unknown option {other}"),
            }
        }
        // Only positions matter, so the grid's polygons are left out.
        let mesh = Mesh {
            vertices: points(&case["input"]),
            ..Default::default()
        };
        let out = edge_relax_with(&mesh, &edges, 0., &o).unwrap();
        for (i, want) in points(&case["output"]).iter().enumerate() {
            let got = out.vertices[i];
            assert!((got - *want).length() < 2e-6, "{id} point {i}: {got}");
        }
        checked += 1;
    }
    assert!(checked >= 10, "only {checked} cases");
}

#[test]
fn loops_ignore_both_options() {
    let m = sheet(&[(0., 0.), (1., 0.1), (2., 0.), (3., 0.)], 3);
    let ring = [(1, 2), (2, 6), (6, 10), (9, 10), (5, 9), (1, 5)];
    assert_eq!(selection_shape(&m, &ring), SelectionShape::Other);
    let both = options(|o| {
        o.convergence = true;
        o.arc_approximation = true;
    });
    let on = edge_relax_with(&m, &ring, 0., &both).unwrap();
    let off = edge_relax_with(&m, &ring, 0., &EdgeRelaxOptions::default()).unwrap();
    assert_eq!(on.vertices, off.vertices);
}

#[test]
fn the_tool_welds_drops_the_selection_and_undoes() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = bevelled(0.5, 0.5).into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = run(6, 1).into();
    e.synchronize_identities().unwrap();
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::EdgeRelax)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.edge_relax.convergence = true;
    params.shift = 0.1;
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 21);
    assert!(e.scene.selection.edges.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

/// A plain run of `points`, relaxed; no polygons.
fn relaxed(points: &[DVec3], o: &EdgeRelaxOptions) -> Vec<DVec3> {
    let mesh = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    let out = edge_relax_with(&mesh, &run(points.len() as u32, 0), 0., o).unwrap();
    out.vertices
}

fn flat(points: &[(f64, f64)]) -> Vec<DVec3> {
    points.iter().map(|&(x, z)| DVec3::new(x, 0., z)).collect()
}

/// ESR-11 step 1: an end pointing back along the chord counts as pointing
/// the other way.
#[test]
fn an_end_pointing_back_is_turned_round() {
    // The curve leaves (0, 0) along +X either way; only the end edge's side
    // differs.
    let forward = flat(&[(-1., 0.), (0., 0.), (1., 2.), (2., 2.), (3., 0.), (3., -1.)]);
    let mut backward = forward.clone();
    backward[0] = DVec3::X;
    let off = EdgeRelaxOptions::default();
    let (f, b) = (relaxed(&forward, &off), relaxed(&backward, &off));
    assert!((2..4).all(|i| f[i].distance(b[i]) < 1e-12));
    // Arc Approximation isn't measured there and changes nothing.
    let arc = options(|o| o.arc_approximation = true);
    assert_eq!(relaxed(&backward, &arc), b);
    // Exactly square to the chord isn't back: a half circle's ends.
    let half = flat(&[
        (0., -1.),
        (0., 0.),
        (0.4, 1.),
        (1.6, 1.),
        (2., 0.),
        (2., -1.),
    ]);
    assert!(relaxed(&half, &off)[2].z > 0.5);
}

/// A run whose end lines pass each other: along X at y 0, then along Z at
/// (3, 1).
fn twisted() -> Vec<DVec3> {
    [
        (-1., 0., 0.),
        (0., 0., 0.),
        (1., 0.7, 0.2),
        (2., 0.2, 0.9),
        (3., 1., 2.),
        (3., 1., 3.),
    ]
    .map(DVec3::from)
    .to_vec()
}

/// ESR-11 step 2: the first end aims at the last end's line instead.
#[test]
fn a_twisted_run_aims_at_the_last_ends_line() {
    let points = twisted();
    let off = EdgeRelaxOptions::default();
    let got = relaxed(&points, &off);
    // The last line comes nearest to the first at (3, 1, 0): the same curve
    // as a flat run whose first edge heads there.
    let mut aimed = points.clone();
    aimed[0] = -DVec3::new(3., 1., 0.);
    let want = relaxed(&aimed, &off);
    assert!((2..4).all(|i| got[i].distance(want[i]) < 1e-9));
    // Numbered the other way round, the other end is the last.
    let mut reversed = points.clone();
    reversed.reverse();
    let other = relaxed(&reversed, &off);
    assert!(other[3].distance(got[2]) > 1e-3);

    let arc = options(|o| o.arc_approximation = true);
    assert_eq!(relaxed(&points, &arc), got);
    let weld = options(|o| o.convergence = true);
    let at = DVec3::new(3., 1., 0.);
    assert!(
        relaxed(&points, &weld)
            .iter()
            .any(|p| p.distance(at) < 1e-9)
    );
}

#[test]
fn the_selection_says_what_the_options_can_do() {
    let shape = |points: Vec<DVec3>| {
        let edges = run(points.len() as u32, 0);
        let mesh = Mesh {
            vertices: points,
            ..Default::default()
        };
        selection_shape(&mesh, &edges)
    };
    assert_eq!(shape(twisted()), SelectionShape::OpenRuns { arc: false });
    let m = bevelled(0.5, 0.5);
    let across = selection_shape(&m, &run(6, 1));
    assert_eq!(across, SelectionShape::OpenRuns { arc: true });
}

/// The bevel's long rows: point columns 1 to 4 of the sheet, three edges
/// each.
fn rows(columns: std::ops::RangeInclusive<u32>) -> Vec<(u32, u32)> {
    columns
        .flat_map(|i| (0..3).map(move |z| (z * 6 + i, (z + 1) * 6 + i)))
        .collect()
}

/// ESR-10: a bevel's rows weld along their own length, never across.
#[test]
fn convergence_welds_a_bevels_rows_along_their_length() {
    let m = bevelled(0.5, 0.5);
    let o = options(|o| o.convergence = true);
    for columns in [1..=4, 2..=3] {
        let edges = rows(columns.clone());
        assert_eq!(
            selection_shape(&m, &edges),
            SelectionShape::BevelRows { runs: true }
        );
        for offset in [0., 0.1] {
            let out = edge_relax_with(&m, &edges, offset, &o).unwrap();
            assert_eq!(out.vertices.len(), 24 - columns.clone().count());
            for i in columns.clone() {
                let at = m.vertices[i as usize] + DVec3::Z * 1.5;
                assert!(out.vertices.iter().any(|p| p.distance(at) < 1e-9));
            }
        }
    }
}
