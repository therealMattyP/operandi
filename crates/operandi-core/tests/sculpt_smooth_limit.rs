//! The limit on how far Smooth moves a point (spec
//! sculpt-smooth-limit-2027-01-01, SML-01..12), against the spec's numbers.
use glam::DVec3;
use operandi_core::sculpt::{Dab, Stroke, StrokeSetup};
use operandi_core::*;

const SIZE: f64 = 2.;
const HEIGHT: f64 = 0.3;
const RADIUS: f64 = 0.2494;

fn bump(x: f64, z: f64, height: f64) -> f64 {
    height * (-(x * x + z * z) / 0.16).exp()
}

/// `n` × `n` quads over 2 m in XZ with a smooth bump in the middle,
/// normals +Y.
fn bumpy(n: u32, height: f64) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |k: u32| k as f64 * SIZE / n as f64 - SIZE / 2.;
    for j in 0..=n {
        for i in 0..=n {
            let (x, z) = (at(i), at(j));
            mesh.vertices.push(DVec3::new(x, bump(x, z, height), z));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + n + 1, a + n + 2, a + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn smooth_setup() -> StrokeSetup {
    StrokeSetup {
        brush: SculptBrush::Smooth,
        settings: SculptBrush::Smooth.defaults(),
        ctrl: false,
        shift: false,
        symmetry: Symmetry::OFF,
        falloff: None,
        lock_borders: false,
        lock_corners: true,
        radius: RADIUS,
        weight_map: None,
    }
}

/// The points before and after a press at the first of `path` (x, z) and a
/// pointer move to each of the rest, seen from the top, each at the surface
/// under the pointer.
fn stroke(mesh: Mesh, setup: StrokeSetup, path: &[(f64, f64)]) -> (Vec<DVec3>, Vec<DVec3>) {
    pressed(mesh, setup, path, 1.)
}

fn pressed(
    mesh: Mesh,
    setup: StrokeSetup,
    path: &[(f64, f64)],
    pressure: f64,
) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    let id = e.scene.active().unwrap().id;
    let before = e.scene.item(id).unwrap().mesh.vertices.clone();
    let radius = setup.radius;
    let mut s = Stroke::begin(&e.scene, &[id], setup).unwrap().unwrap();
    for (k, &(x, z)) in path.iter().enumerate() {
        let hit = s.pick(DVec3::new(x, 5., z), -DVec3::Y).unwrap();
        let dab = Dab {
            center: hit.point,
            radius,
            view: DVec3::Y,
            normal: hit.normal,
            pressure,
        };
        if k == 0 {
            s.press(dab);
        } else {
            s.dab(dab);
        }
        s.flush(&mut e.scene);
    }
    let after = e.scene.item(id).unwrap().mesh.vertices.clone();
    (before, after)
}

/// How far the point `right` columns from the middle went down.
fn drop_at((before, after): &(Vec<DVec3>, Vec<DVec3>), n: u32, right: u32) -> f64 {
    let v = (n / 2 * (n + 1) + n / 2 + right) as usize;
    before[v].y - after[v].y
}

/// A press at `from` and `moves` evenly spaced moves to `to`, along z = 0.
fn line(from: f64, to: f64, moves: usize) -> Vec<(f64, f64)> {
    (0..=moves)
        .map(|k| (from + (to - from) * k as f64 / moves.max(1) as f64, 0.))
        .collect()
}

fn close(got: f64, want: f64, tolerance: f64, case: &str) {
    assert!(
        (got / want - 1.).abs() <= tolerance,
        "{case}: {got:.5}, want {want:.5}"
    );
}

/// SML-03, SML-07: one press lowers the middle by 0.1 × Amount × R, on any
/// mesh density and height.
#[test]
fn one_press_moves_the_middle_by_the_limit() {
    let press = |n: u32, height: f64, amount: f64, radius: f64, bias: f64| {
        let mut st = smooth_setup();
        st.radius = radius;
        st.settings.offset_amount = amount;
        st.settings.tip.bias = bias;
        drop_at(&stroke(bumpy(n, height), st, &[(0., 0.)]), n, 0)
    };
    for (n, height, amount, radius, bias, want) in [
        (8, HEIGHT, 0.25, RADIUS, 0.5, 0.00623),
        (16, HEIGHT, 0.25, RADIUS, 0.5, 0.00623),
        (32, HEIGHT, 0.25, RADIUS, 0.5, 0.00623),
        (16, 0.15, 0.25, RADIUS, 0.5, 0.00623),
        (16, 0.6, 0.25, RADIUS, 0.5, 0.00623),
        (16, HEIGHT, 0.1, RADIUS, 0.5, 0.00249),
        (16, HEIGHT, 0.5, RADIUS, 0.5, 0.01247),
        (16, HEIGHT, 1., RADIUS, 0.5, 0.02493),
        (16, HEIGHT, 0.25, 0.1256, 0.5, 0.00314),
        (16, HEIGHT, 0.25, 0.5006, 0.5, 0.01251),
        (16, HEIGHT, 0.25, RADIUS, 0.24, 0.00623),
    ] {
        let case = format!("N {n}, height {height}, Amount {amount}, R {radius}, Bias {bias}");
        close(press(n, height, amount, radius, bias), want, 0.01, &case);
    }
}

/// SML-05: the limit fades with the tip, Bias included.
#[test]
fn the_limit_fades_with_the_tip() {
    for (bias, quarter, half) in [(0.5, 0.89, 0.47), (0.24, 0.72, 0.22)] {
        let mut st = smooth_setup();
        st.settings.tip.bias = bias;
        let out = stroke(bumpy(32, HEIGHT), st, &[(0., 0.)]);
        let middle = drop_at(&out, 32, 0);
        for (right, want) in [(1, quarter), (2, half)] {
            let got = drop_at(&out, 32, right) / middle;
            assert!(
                (got - want).abs() <= 0.02,
                "Bias {bias}, {right} points out: {got:.3}, want {want}"
            );
        }
    }
}

/// Jason's report: a click, hold and drag over a coarse bump.
#[test]
fn a_drag_matches_the_measured_drops() {
    for (n, moves, want) in [
        (8, 5, 0.0058),
        (8, 20, 0.0242),
        (8, 40, 0.0483),
        (16, 5, 0.0064),
        (16, 20, 0.0250),
        (16, 40, 0.0500),
        (16, 80, 0.0798),
        (32, 20, 0.0252),
        (32, 40, 0.0484),
        (64, 5, 0.0057),
        (64, 20, 0.0167),
        (64, 40, 0.0306),
        (64, 80, 0.0510),
        (128, 20, 0.0057),
        (128, 40, 0.0112),
    ] {
        let out = stroke(bumpy(n, HEIGHT), smooth_setup(), &line(-0.6, 0.6, moves));
        let case = format!("N {n}, {moves} moves");
        close(drop_at(&out, n, 0), want, 0.08, &case);
    }
    let mut st = smooth_setup();
    st.settings.tip.bias = 0.24;
    let out = stroke(bumpy(16, HEIGHT), st, &line(-0.6, 0.6, 40));
    close(
        HEIGHT - drop_at(&out, 16, 0),
        HEIGHT * 0.874,
        0.08,
        "Bias 24 %",
    );
}

/// SML-01: every pointer move smooths once more, however short.
#[test]
fn every_pointer_move_smooths_once() {
    for (moves, want) in [(1, 0.0123), (2, 0.0185), (4, 0.0309), (16, 0.0731)] {
        let out = stroke(bumpy(16, HEIGHT), smooth_setup(), &line(0., 0.03, moves));
        close(drop_at(&out, 16, 0), want, 0.05, &format!("{moves} moves"));
    }
}

/// SML-04: Shift with another brush reads that brush's Smooth Amount and
/// not its Offset Amount; the Smooth brush the other way round.
#[test]
fn shift_smooths_by_smooth_amount() {
    let run = |brush: SculptBrush, offset: f64, smooth: f64| {
        let mut st = smooth_setup();
        st.brush = brush;
        st.shift = brush != SculptBrush::Smooth;
        st.settings.offset_amount = offset;
        st.settings.smooth_amount = smooth;
        stroke(bumpy(16, HEIGHT), st, &line(-0.3, 0.3, 10)).1
    };
    let full = run(SculptBrush::Smooth, 1., 0.5);
    assert_eq!(full, run(SculptBrush::Smooth, 1., 0.1));
    assert_eq!(full, run(SculptBrush::Push, 0.3, 1.));
    assert_eq!(full, run(SculptBrush::Push, 0.7, 1.));
    assert_ne!(full, run(SculptBrush::Push, 0.3, 0.5));
    // No amount, no move.
    assert_eq!(
        run(SculptBrush::Smooth, 0., 0.5),
        bumpy(16, HEIGHT).vertices
    );
}

/// SML-06: under the limit a point goes all the way to its neighbours'
/// average, also near the rim where the tip is weak.
#[test]
fn gentle_shapes_average_fully_near_the_rim() {
    let n = 32;
    let mut mesh = bumpy(n, 0.);
    // One point three columns out (0.75 R) stands a hair proud.
    let v = (n / 2 * (n + 1) + n / 2 + 3) as usize;
    mesh.vertices[v].y = 1e-5;
    let (_, after) = stroke(mesh, smooth_setup(), &[(0., 0.)]);
    // Two averaging steps leave a quarter of it at the point (each of its
    // four neighbours took a quarter and gives a quarter of that back).
    assert!(after[v].y < 0.3e-5, "{}", after[v].y);
}

/// SML-08: pen pressure scales the move after the limit.
#[test]
fn pressure_scales_the_limited_move() {
    let run = |pressure: f64| {
        let out = pressed(bumpy(16, HEIGHT), smooth_setup(), &[(0., 0.)], pressure);
        drop_at(&out, 16, 0)
    };
    close(run(0.5), run(1.) * 0.5, 0.01, "half pressure");
    assert_eq!(run(0.), 0.);
}

/// SML-11: Ctrl wasn't measured with the limit, so neither amount changes
/// it.
#[test]
fn ctrl_keeps_its_unlimited_sample() {
    let run = |amount: f64| {
        let mut st = smooth_setup();
        st.ctrl = true;
        st.settings.offset_amount = amount;
        stroke(bumpy(16, HEIGHT), st, &line(-0.3, 0.3, 10)).1
    };
    assert_eq!(run(0.1), run(1.));
    assert_ne!(run(1.), bumpy(16, HEIGHT).vertices);
}
