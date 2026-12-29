//! Smooth's Curvature Flow method (beyond Modo, after Taz's laplacian kit):
//! implicit cotangent smoothing that holds unselected points, keeps a
//! closed piece's size, and stays stable at a high Strength.
use glam::DVec3;
use operandi_core::*;
use std::collections::BTreeSet;

fn quad(v: [u32; 4]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// An n × n grid of unit quads in XZ, point (x, z) = z·(n+1) + x.
fn grid(n: usize) -> Mesh {
    let mut vertices = Vec::new();
    for z in 0..=n {
        for x in 0..=n {
            vertices.push(DVec3::new(x as f64, 0., z as f64));
        }
    }
    let at = |x: usize, z: usize| (z * (n + 1) + x) as u32;
    let mut faces = Vec::new();
    for z in 0..n {
        for x in 0..n {
            faces.push(quad([
                at(x, z),
                at(x + 1, z),
                at(x + 1, z + 1),
                at(x, z + 1),
            ]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn flow(strength: f64) -> SmoothOptions {
    SmoothOptions {
        method: SmoothMethod::CurvatureFlow,
        strength,
        lock_corner: false,
        ..Default::default()
    }
}

/// A spike in the middle of a grid flattens toward its neighbours while
/// the unselected border holds the sheet in place.
#[test]
fn a_spike_flattens_and_the_unselected_border_holds() {
    let mut mesh = grid(4);
    mesh.vertices[12].y = 1.;
    // The inner 3 × 3 points.
    let inner: BTreeSet<u32> = [6, 7, 8, 11, 12, 13, 16, 17, 18].into_iter().collect();
    let out = deform::smooth_geometry(&mesh, &inner, &flow(1.), None).unwrap();
    assert!(out.vertices[12].y < 0.6, "spike {}", out.vertices[12].y);
    for (v, (&a, &b)) in mesh.vertices.iter().zip(&out.vertices).enumerate() {
        if !inner.contains(&(v as u32)) {
            assert_eq!(a, b, "border point {v}");
        }
        assert!(b.is_finite());
    }
}

/// A huge Strength is one stable implicit step: the sheet comes out flat,
/// not blown up.
#[test]
fn a_high_strength_stays_stable() {
    let mut mesh = grid(4);
    mesh.vertices[12].y = 1.;
    mesh.vertices[7].y = -0.5;
    let inner: BTreeSet<u32> = [6, 7, 8, 11, 12, 13, 16, 17, 18].into_iter().collect();
    let out = deform::smooth_geometry(&mesh, &inner, &flow(100.), None).unwrap();
    for &v in &inner {
        let y = out.vertices[v as usize].y;
        assert!(y.abs() < 0.05, "point {v} at y {y}");
    }
}

/// A closed piece with every point moving has nothing to hold it: it keeps
/// its size (radius) instead of shrinking to a point, and its noise goes.
#[test]
fn a_whole_closed_piece_keeps_its_size() {
    // A noisy sphere: an octahedron Loop-subdivided three times, pushed
    // onto the unit sphere, every point then nudged in or out.
    let mut mesh = octahedron();
    let loop_once = SubdivideOptions {
        method: SubdivideMethod::Loop,
        ..Default::default()
    };
    for _ in 0..3 {
        mesh = polygon_subdivide::subdivide_polygons(&mesh, &[], &loop_once, 0)
            .unwrap()
            .mesh;
    }
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let bump = if i % 3 == 0 { 1.08 } else { 0.97 };
        *v = v.normalize() * bump;
    }
    let n = mesh.vertices.len();
    let all: BTreeSet<u32> = (0..n as u32).collect();
    let radius = |m: &Mesh| {
        let c = box_centre(m.vertices.iter().copied());
        m.vertices
            .iter()
            .map(|p| (*p - c).length())
            .fold(0.0, f64::max)
    };
    // How unevenly far the points are from their average.
    let spread = |m: &Mesh| {
        let c = m.vertices.iter().copied().sum::<DVec3>() / n as f64;
        let d: Vec<f64> = m.vertices.iter().map(|p| (*p - c).length()).collect();
        let mean = d.iter().sum::<f64>() / n as f64;
        d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64
    };
    let out = deform::smooth_geometry(&mesh, &all, &flow(1.), None).unwrap();
    assert!((radius(&out) - radius(&mesh)).abs() < 1e-9);
    assert!(
        spread(&out) < spread(&mesh) * 0.5,
        "{} vs {}",
        spread(&out),
        spread(&mesh)
    );
}

/// A regular octahedron of radius 1.
fn octahedron() -> Mesh {
    let tri = |v: [u32; 3]| Face {
        vertices: v.to_vec(),
        ..quad([0, 0, 0, 0])
    };
    Mesh {
        vertices: vec![
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ],
        faces: vec![
            tri([0, 2, 4]),
            tri([2, 1, 4]),
            tri([1, 3, 4]),
            tri([3, 0, 4]),
            tri([2, 0, 5]),
            tri([1, 2, 5]),
            tri([3, 1, 5]),
            tri([0, 3, 5]),
        ]
        .into(),
        ..Default::default()
    }
}

/// Falloff weights blend: weight 0 holds a point, weight 0.5 moves it half
/// as far as weight 1.
#[test]
fn weights_blend_the_result() {
    let mut mesh = grid(2);
    mesh.vertices[4].y = 1.;
    let only: BTreeSet<u32> = [4].into_iter().collect();
    let full = deform::smooth_geometry(&mesh, &only, &flow(1.), None).unwrap();
    let mut weights = vec![0.; 9];
    weights[4] = 0.5;
    let half = deform::smooth_geometry(&mesh, &only, &flow(1.), Some(&weights)).unwrap();
    let moved = 1. - full.vertices[4].y;
    assert!(moved > 0.1);
    assert!(((1. - half.vertices[4].y) - moved * 0.5).abs() < 1e-9);
    let held = deform::smooth_geometry(&mesh, &only, &flow(1.), Some(&[0.; 9])).unwrap();
    assert_eq!(held.vertices, mesh.vertices);
}

/// Strength 0 changes nothing; locks still apply.
#[test]
fn zero_strength_and_locks() {
    let mut mesh = grid(2);
    mesh.vertices[4].y = 1.;
    let all: BTreeSet<u32> = (0..9).collect();
    let zero = deform::smooth_geometry(&mesh, &all, &flow(0.), None).unwrap();
    assert_eq!(zero.vertices, mesh.vertices);
    let locked = SmoothOptions {
        lock_boundary: true,
        ..flow(1.)
    };
    let out = deform::smooth_geometry(&mesh, &all, &locked, None).unwrap();
    for v in [0, 1, 2, 3, 5, 6, 7, 8] {
        assert_eq!(out.vertices[v], mesh.vertices[v], "border point {v}");
    }
    assert!(out.vertices[4].y < 1.);
}

/// The live Smooth tool runs Curvature Flow; Drop and Undo agree.
#[test]
fn the_smooth_tool_runs_it_and_undo_restores() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = grid(4);
    mesh.vertices[12].y = 1.;
    e.scene.active_mut().unwrap().mesh = mesh.clone().into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![12].into();
    e.dispatch(Command::Activate(Tool::Smooth)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.smooth.method = SmoothMethod::CurvatureFlow;
    p.smooth.strength = 3.;
    e.dispatch(Command::Preview(p)).unwrap();
    let during = e.scene.active().unwrap().mesh.vertices.clone();
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.active().unwrap().mesh.vertices.clone();
    assert_eq!(during, after);
    assert!(after[12].y < 0.5);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices, mesh.vertices);
}
