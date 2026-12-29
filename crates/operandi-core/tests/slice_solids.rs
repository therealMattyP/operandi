//! Union, Intersect, Subtract and Add of the path slices (SSF-01, SSF-02,
//! SB-Q1..Q8). Counts are the measured ones; where a hole sits inside one
//! polygon ours has one polygon more, because Operandi bridges a hole with
//! two pieces instead of a keyhole.
use glam::{DMat4, DVec3};
use operandi_core::path_slice::{CutPath, PathCutter, SliceOperation, path_cut};
use operandi_core::slice_solid::{
    ENCLOSES_NOTHING, NO_THICKNESS, NOTHING_LEFT, SolidSlice, Sweep, slice_solid,
};
use operandi_core::{Face, Mesh, Result};
use std::collections::BTreeMap;

use SliceOperation::{Add, Intersect, Subtract, Union};
const FOUR: [SliceOperation; 4] = [Union, Intersect, Subtract, Add];

fn face(vertices: &[u32]) -> Face {
    Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: "Clay".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A closed 2 m cube; polygon 0 is the top.
fn cube() -> Mesh {
    let mut mesh = Mesh::default();
    for y in [-1., 1.] {
        for (x, z) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            mesh.vertices.push(DVec3::new(x, y, z));
        }
    }
    mesh.faces.push(face(&[7, 6, 5, 4]));
    mesh.faces.push(face(&[0, 1, 2, 3]));
    for i in 0..4 {
        let j = (i + 1) % 4;
        mesh.faces.push(face(&[i, i + 4, j + 4, j]));
    }
    mesh.validate().unwrap();
    mesh
}

/// An open sheet of `n` x `n` squares, 2 m wide, facing up.
fn grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |i: u32| -1. + 2. * f64::from(i) / f64::from(n);
    for z in 0..=n {
        for x in 0..=n {
            mesh.vertices.push(DVec3::new(at(x), 0., at(z)));
        }
    }
    for z in 0..n {
        for x in 0..n {
            let a = z * (n + 1) + x;
            mesh.faces.push(face(&[a, a + n + 1, a + n + 2, a + 1]));
        }
    }
    mesh.validate().unwrap();
    mesh
}

fn rectangle(x: [f64; 2], z: [f64; 2], y: f64) -> CutPath {
    CutPath {
        points: [(x[0], z[0]), (x[1], z[0]), (x[1], z[1]), (x[0], z[1])]
            .map(|(x, z)| DVec3::new(x, y, z))
            .to_vec(),
        closed: true,
    }
}
/// The measured outline: 1 x 1 m.
fn square(y: f64) -> CutPath {
    rectangle([-0.5, 0.5], [-0.5, 0.5], y)
}

fn cutter(operation: SliceOperation, negative: f64, positive: f64) -> PathCutter {
    PathCutter {
        operation,
        negative_depth: negative,
        positive_depth: positive,
        material: "Cut".into(),
        ..PathCutter::default()
    }
}

fn run(mesh: &Mesh, path: &CutPath, o: &PathCutter, selected: &[u32]) -> Result<SolidSlice> {
    let sweep = Sweep {
        paths: vec![path.clone()],
        direction: DVec3::Y,
    };
    let r = slice_solid(mesh, DMat4::IDENTITY, &[sweep], o, selected)?;
    r.result.mesh.validate()?;
    Ok(r)
}

fn counts(mesh: &Mesh) -> (usize, usize) {
    (mesh.vertices.len(), mesh.faces.len())
}

fn volume(mesh: &Mesh) -> f64 {
    let at = |v: u32| mesh.vertices[v as usize];
    let fan = |f: &Face| {
        let v = &f.vertices;
        (1..v.len() - 1)
            .map(|i| at(v[0]).dot(at(v[i]).cross(at(v[i + 1]))))
            .sum::<f64>()
    };
    mesh.faces.iter().map(fan).sum::<f64>() / 6.
}

/// Every edge is used as often one way as the other.
fn closed(mesh: &Mesh) -> bool {
    let mut balance: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for f in &mesh.faces {
        for i in 0..f.vertices.len() {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % f.vertices.len()]);
            *balance.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    balance.values().all(|&n| n == 0)
}

/// Check the four operations' (points, polygons, volume) on the cube.
fn check_cube(path: &CutPath, depths: [f64; 2], want: [(usize, usize, f64); 4]) {
    for (op, (points, faces, size)) in FOUR.into_iter().zip(want) {
        let r = run(&cube(), path, &cutter(op, depths[0], depths[1]), &[]).unwrap();
        let mesh = &r.result.mesh;
        assert_eq!(counts(mesh), (points, faces), "{op:?} {depths:?}");
        assert!(
            (volume(mesh) - size).abs() < 1e-9,
            "{op:?} {}",
            volume(mesh)
        );
        assert!(closed(mesh), "{op:?} has gaps");
        assert!(r.result.selected.is_empty() && r.note.is_none());
    }
}

#[test]
fn closed_cube_outline_inside_the_top() {
    check_cube(
        &square(1.),
        [0., 1.],
        [(12, 8, 8.), (8, 6, 1.), (16, 12, 7.), (16, 14, 9.)],
    );
    check_cube(
        &square(1.),
        [0.3, 0.6],
        [(16, 12, 8.3), (8, 6, 0.6), (16, 12, 7.4), (20, 18, 8.9)],
    );
}

#[test]
fn closed_cube_outline_over_the_sides() {
    check_cube(
        &rectangle([0.5, 1.5], [-0.5, 0.5], 1.),
        [0., 1.],
        [(18, 12, 8.5), (8, 6, 0.5), (16, 10, 7.5), (20, 18, 9.)],
    );
    check_cube(
        &rectangle([-2., 2.], [-0.5, 0.5], 1.),
        [0., 1.],
        [(24, 18, 10.), (8, 6, 2.), (16, 10, 6.), (24, 24, 12.)],
    );
}

#[test]
fn solid_wholly_inside_the_cube() {
    check_cube(
        &square(0.4),
        [0., 0.75],
        [(8, 6, 8.), (8, 6, 0.75), (16, 12, 7.25), (16, 12, 8.75)],
    );
}

#[test]
fn a_negative_depth_below_zero_starts_the_solid_lower() {
    let r = run(&cube(), &square(1.), &cutter(Intersect, -0.2, 0.6), &[]).unwrap();
    let y: Vec<f64> = r.result.mesh.vertices.iter().map(|v| v.y).collect();
    let (lo, hi) = (
        y.iter().copied().fold(f64::MAX, f64::min),
        y.iter().copied().fold(f64::MIN, f64::max),
    );
    assert!((lo - 0.4).abs() < 1e-9 && (hi - 0.8).abs() < 1e-9);
}

fn check_open(
    mesh: &Mesh,
    path: &CutPath,
    o: [f64; 2],
    selected: &[u32],
    want: [(usize, usize); 4],
) {
    for (op, want) in FOUR.into_iter().zip(want) {
        let r = run(mesh, path, &cutter(op, o[0], o[1]), selected).unwrap();
        assert_eq!(counts(&r.result.mesh), want, "{op:?} {o:?}");
    }
}

#[test]
fn an_open_grid_is_a_surface() {
    let over = rectangle([0.5, 1.5], [-0.5, 0.5], 0.);
    check_open(
        &grid(2),
        &square(0.),
        [0.3, 0.6],
        &[],
        [(24, 14), (9, 4), (16, 4), (25, 18)],
    );
    check_open(
        &grid(2),
        &over,
        [0.3, 0.6],
        &[],
        [(21, 11), (6, 2), (13, 4), (22, 13)],
    );
    // The solid's top exactly on the grid (SB-Q3).
    check_open(
        &grid(2),
        &square(0.),
        [0., 1.],
        &[],
        [(21, 13), (9, 4), (16, 4), (21, 17)],
    );
}

#[test]
fn a_solid_beside_the_grid() {
    let away = square(3.);
    check_open(
        &grid(2),
        &away,
        [0., 1.],
        &[],
        [(17, 10), (0, 0), (9, 4), (17, 10)],
    );
    let r = run(&grid(2), &away, &cutter(Intersect, 0., 1.), &[]).unwrap();
    assert_eq!(r.note, Some(NOTHING_LEFT));
}

#[test]
fn only_selected_polygons_are_used_and_judged_by_themselves() {
    check_open(
        &cube(),
        &square(1.),
        [0., 1.],
        &[0],
        [(16, 13), (12, 6), (12, 7), (16, 14)],
    );
    check_open(
        &cube(),
        &square(1.),
        [0.3, 0.6],
        &[0],
        [(20, 17), (12, 6), (12, 7), (20, 18)],
    );
    check_open(
        &grid(2),
        &square(0.),
        [0., 1.],
        &[0],
        [(19, 11), (11, 4), (12, 4), (19, 12)],
    );
    check_open(
        &grid(2),
        &square(0.),
        [0.3, 0.6],
        &[0],
        [(20, 10), (11, 4), (12, 4), (20, 11)],
    );
    // All six sides are a solid again; the ones that weren't cut stay
    // selected.
    let all: Vec<u32> = (0..6).collect();
    let r = run(&cube(), &square(1.), &cutter(Subtract, 0.3, 0.6), &all).unwrap();
    assert_eq!(counts(&r.result.mesh), (16, 12));
    assert!((volume(&r.result.mesh) - 7.4).abs() < 1e-9);
    assert_eq!(r.result.selected.len(), 5);
}

#[test]
fn an_unselected_neighbour_shares_the_new_points() {
    let r = run(&grid(2), &square(0.), &cutter(Subtract, 0.3, 0.6), &[0]).unwrap();
    let mesh = &r.result.mesh;
    // Points on the two edges the hole crosses: used by the neighbours too.
    for p in [DVec3::new(0., 0., -0.5), DVec3::new(-0.5, 0., 0.)] {
        let v = mesh
            .vertices
            .iter()
            .position(|q| q.distance(p) < 1e-9)
            .unwrap() as u32;
        let users = mesh
            .faces
            .iter()
            .filter(|f| f.vertices.contains(&v))
            .count();
        assert_eq!(users, 2);
    }
}

#[test]
fn a_closed_and_an_open_piece_each_follow_their_kind() {
    let mut mesh = cube();
    let mut sheet = grid(2);
    sheet
        .vertices
        .iter_mut()
        .for_each(|v| *v += DVec3::new(3., 1., 0.));
    operandi_core::append_mesh(&mut mesh, sheet.clone()).unwrap();
    let path = rectangle([0.5, 2.5], [-0.5, 0.5], 1.);
    let of = |mesh: &Mesh, op| {
        run(mesh, &path, &cutter(op, 0.3, 0.6), &[])
            .unwrap()
            .result
            .mesh
    };
    for op in [Intersect, Subtract] {
        let (both, a, b) = (of(&mesh, op), of(&cube(), op), of(&sheet, op));
        let (a, b) = (counts(&a), counts(&b));
        assert_eq!(counts(&both), (a.0 + b.0, a.1 + b.1), "{op:?}");
    }
}

#[test]
fn new_polygons_get_the_tools_material() {
    for op in FOUR {
        let r = run(&cube(), &square(1.), &cutter(op, 0.3, 0.6), &[]).unwrap();
        for f in &r.result.mesh.faces {
            let points: Vec<DVec3> = f
                .vertices
                .iter()
                .map(|&v| r.result.mesh.vertices[v as usize])
                .collect();
            let on_cube = (0..3).any(|k| {
                [-1., 1.]
                    .iter()
                    .any(|s| points.iter().all(|p| (p[k] - s).abs() < 1e-9))
            });
            assert_eq!(f.material, if on_cube { "Clay" } else { "Cut" }, "{op:?}");
        }
    }
    let empty = PathCutter {
        material: String::new(),
        ..cutter(Subtract, 0., 1.)
    };
    let r = run(&cube(), &square(1.), &empty, &[]).unwrap();
    assert!(r.result.mesh.faces.iter().any(|f| f.material == "Default"));
}

#[test]
fn sliced_edges_are_the_crossing_with_the_old_surface() {
    for op in FOUR {
        for depths in [[0., 1.], [0.3, 0.6]] {
            let r = run(&cube(), &square(1.), &cutter(op, depths[0], depths[1]), &[]).unwrap();
            assert_eq!(r.result.new_edges.len(), 4, "{op:?} {depths:?}");
        }
    }
    let half = rectangle([0.5, 1.5], [-0.5, 0.5], 1.);
    let r = run(&cube(), &half, &cutter(Subtract, 0.3, 0.6), &[]).unwrap();
    assert_eq!(r.result.new_edges.len(), 6);
    let r = run(&cube(), &square(0.4), &cutter(Subtract, 0., 0.75), &[]).unwrap();
    assert!(r.result.new_edges.is_empty());
}

#[test]
fn no_thickness_only_cuts_the_polygon_it_lies_on() {
    for op in FOUR {
        let r = run(&cube(), &square(1.), &cutter(op, 0., 0.), &[]).unwrap();
        assert_eq!(counts(&r.result.mesh), (12, 8), "{op:?}");
        for y in [1.5, 0.] {
            let r = run(&cube(), &square(y), &cutter(op, 0., 0.), &[]).unwrap();
            assert_eq!(r.result.mesh, cube());
            assert_eq!(r.note, Some(NO_THICKNESS));
        }
    }
}

#[test]
fn an_open_curve_is_closed_and_a_straight_one_refused() {
    let bent = CutPath {
        points: vec![
            DVec3::new(-0.5, 1., -0.5),
            DVec3::new(0.5, 1., -0.5),
            DVec3::new(0.5, 1., 0.5),
        ],
        closed: false,
    };
    let r = run(&cube(), &bent, &cutter(Subtract, 0., 1.), &[]).unwrap();
    assert!((volume(&r.result.mesh) - 7.5).abs() < 1e-9);
    let straight = CutPath {
        points: vec![
            DVec3::new(-2., 1., 0.),
            DVec3::ZERO.with_y(1.),
            DVec3::new(2., 1., 0.),
        ],
        closed: false,
    };
    for op in FOUR {
        let r = run(&cube(), &straight, &cutter(op, 0., 1.), &[]).unwrap();
        assert_eq!(r.result.mesh, cube());
        assert_eq!(r.note, Some(ENCLOSES_NOTHING));
    }
}

#[test]
fn a_self_crossing_outline_is_refused() {
    let mut bow = square(1.);
    bow.points = vec![
        DVec3::new(-0.5, 1., -0.5),
        DVec3::new(0.5, 1., 0.6),
        DVec3::new(0.5, 1., -0.5),
        DVec3::new(-0.5, 1., 0.5),
    ];
    assert!(run(&cube(), &bow, &cutter(Subtract, 0., 1.), &[]).is_err());
}

/// Solids from several outlines, a turned mesh and a fine one stay closed.
#[test]
fn awkward_solids_keep_the_mesh_closed() {
    let world = DMat4::from_scale_rotation_translation(
        DVec3::new(1.3, 0.8, 1.1),
        glam::DQuat::from_euler(glam::EulerRot::YXZ, 0.7, 0.4, 0.2),
        DVec3::new(3., -2., 5.),
    );
    let circle = |c: DVec3, r: f64, n: usize| CutPath {
        points: (0..n)
            .map(|i| std::f64::consts::TAU * i as f64 / n as f64)
            .map(|a| world.transform_point3(c + DVec3::new(a.cos() * r, 0., a.sin() * r)))
            .collect(),
        closed: true,
    };
    let direction = world.transform_vector3(DVec3::Y).normalize();
    for op in FOUR {
        // Two circles that overlap, a third apart, half over the side.
        let sweep = Sweep {
            paths: vec![
                circle(DVec3::new(0., 1., 0.), 0.5, 24),
                circle(DVec3::new(0.4, 1., 0.1), 0.5, 24),
                circle(DVec3::new(-1., 1., 0.3), 0.3, 17),
            ],
            direction,
        };
        for depths in [[0., 0.7], [0.3, 0.6], [0.2, 5.]] {
            let o = cutter(op, depths[0], depths[1]);
            let r = slice_solid(&cube(), world, std::slice::from_ref(&sweep), &o, &[]).unwrap();
            r.result.mesh.validate().unwrap();
            assert!(closed(&r.result.mesh), "{op:?} {depths:?}");
        }
    }
}

/// Dragging over a dense mesh: only the polygons near the solid are cut.
/// Run it with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a timing, not a check"]
fn time_a_cut_in_a_dense_grid() {
    let mesh = grid(128);
    let path = square(0.);
    for op in FOUR {
        let start = std::time::Instant::now();
        for _ in 0..10 {
            run(&mesh, &path, &cutter(op, 0.3, 0.6), &[]).unwrap();
        }
        println!("{op:?}: {:?} a cut", start.elapsed() / 10);
    }
    let start = std::time::Instant::now();
    for _ in 0..10 {
        let o = PathCutter::default();
        path_cut(
            &mesh,
            DMat4::IDENTITY,
            std::slice::from_ref(&path),
            DVec3::Y,
            &o,
            &[],
        )
        .unwrap();
    }
    println!("plain Slice: {:?} a cut", start.elapsed() / 10);
}

#[test]
fn volumes_add_up() {
    let ring = |n: usize| CutPath {
        points: (0..n)
            .map(|i| std::f64::consts::TAU * i as f64 / n as f64)
            .map(|a| DVec3::new(0.9 + 0.6 * a.cos(), 1., 0.6 * a.sin()))
            .collect(),
        closed: true,
    };
    for n in [3, 8, 24, 64] {
        let v = |op| {
            volume(
                &run(&cube(), &ring(n), &cutter(op, 0.2, 0.7), &[])
                    .unwrap()
                    .result
                    .mesh,
            )
        };
        assert!((v(Union) + v(Intersect) - v(Add)).abs() < 1e-9);
        assert!((v(Subtract) + v(Intersect) - 8.).abs() < 1e-9);
    }
}
