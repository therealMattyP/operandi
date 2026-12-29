//! Edge Bevel where the chain bends from a cube's edge onto an inset's
//! diagonal (a tester's Y-shaped outline, 2026-12-03; EB-CB-01..03). The
//! surface is flat across the diagonal, so there is no round to mitre
//! with: at the bend the rows lie in the face's plane, the two rails move
//! the full Inset along the bend's two unselected edges, and the rows
//! between are equal angle steps on a quarter circle of radius Inset about
//! the bend + Inset along both rails. The old rule bunched them, the
//! middle gaps nearly twice the outer ones.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.0744;
/// Half the size of the inset square on the cube's -X face.
const HALF: f64 = 0.3;

/// A unit cube centred on the origin with its -X face inset to a square
/// of half-size [`HALF`]: corners 0–7, inset square 8–11.
fn cube() -> Mesh {
    let mut points: Vec<DVec3> = (0..8)
        .map(|k| {
            let s = |bit: u32| if k & bit != 0 { 0.5 } else { -0.5 };
            DVec3::new(s(1), s(2), s(4))
        })
        .collect();
    // The -X face's corners (x bit clear) in order around it, and the
    // inset square inside them.
    let outer = [0u32, 2, 6, 4];
    for &o in &outer {
        let c = points[o as usize];
        points.push(DVec3::new(-0.5, c.y.signum() * HALF, c.z.signum() * HALF));
    }
    let mut faces = vec![
        vec![1, 3, 7, 5],
        vec![0, 1, 5, 4],
        vec![2, 6, 7, 3],
        vec![0, 2, 3, 1],
        vec![4, 5, 7, 6],
        vec![8, 9, 10, 11],
    ];
    for k in 0..4 {
        let j = (k + 1) % 4;
        faces.push(vec![outer[k], outer[j], 8 + j as u32, 8 + k as u32]);
    }
    // Every face faces away from the centre (the cube is convex).
    for f in &mut faces {
        let p = |i: u32| points[i as usize];
        let normal: DVec3 = (0..f.len())
            .map(|k| p(f[k]).cross(p(f[(k + 1) % f.len()])))
            .sum();
        let centre: DVec3 = f.iter().map(|&i| p(i)).sum::<DVec3>() / f.len() as f64;
        if normal.dot(centre) < 0. {
            f.reverse();
        }
    }
    let m = Mesh {
        vertices: points,
        faces: faces
            .into_iter()
            .map(|vertices| Face {
                vertices,
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    };
    m.validate().unwrap();
    m
}

/// The cube's bottom edge along X at the back, then the inset's diagonal
/// from its -X end: a chain that bends at corner 0.
const CHAIN: [(u32, u32); 2] = [(0, 1), (0, 8)];

fn bevel(rows: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions::default(),
    };
    let out = edge_bevel_with(&cube(), &CHAIN, &settings, None)
        .unwrap()
        .mesh;
    out.validate().unwrap();
    out
}

/// EB-CB-01..03: at the bend the rows are the quarter circle of radius
/// Inset about the bend + Inset along both rails (+Y and +Z), at equal
/// angles, in the face's plane.
#[test]
fn the_rows_at_a_bend_onto_a_diagonal_are_an_even_quarter_circle() {
    let bend = DVec3::splat(-0.5);
    for rows in [2, 4, 6] {
        let out = bevel(rows);
        for k in 0..=rows {
            let theta = std::f64::consts::FRAC_PI_2 * k as f64 / rows as f64;
            let q = bend
                + DVec3::Y * INSET * (1. - theta.cos())
                + DVec3::Z * INSET * (1. - theta.sin());
            assert!(
                out.vertices.iter().any(|p| p.distance(q) < 1e-9),
                "{rows} rows, row {k}: no point at {q}"
            );
        }
    }
}
