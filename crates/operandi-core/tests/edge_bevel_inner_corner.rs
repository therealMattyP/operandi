//! Issue #220 "Bevel Issues": a stepped block with Edge Bevel, Round, the
//! end faces' outlines and the long edges across the width all selected.
//! At each inside step corner the long edge bevels into a cove, and the end
//! face's two strips meeting there used to share one mitre point on the end
//! face while their other ends sat a cove's width apart: the strips ran
//! slantwise and the round pinched to a point at the corner. They now sweep
//! around the cove as one even band, the end face's corner rounded.
use glam::DVec3;
use operandi_core::*;

/// A three-step stair profile in x, y (counterclockwise); its inside
/// corners are (2, 1) and (1, 2).
const PROFILE: [(f64, f64); 8] = [
    (0., 0.),
    (3., 0.),
    (3., 1.),
    (2., 1.),
    (2., 2.),
    (1., 2.),
    (1., 3.),
    (0., 3.),
];
const N: u32 = PROFILE.len() as u32;
const W: f64 = 0.2;

fn polygon(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// The profile extruded from z = 0 to z = 1 in two slices, each end face
/// one polygon.
fn stairs() -> Mesh {
    let mut m = Mesh::default();
    for s in 0..=2 {
        for &(x, y) in &PROFILE {
            m.vertices.push(DVec3::new(x, y, s as f64 / 2.));
        }
    }
    let at = |s: u32, i: u32| s * N + i % N;
    let mut faces = vec![
        polygon((0..N).map(|i| at(2, i)).collect()),
        polygon((0..N).rev().map(|i| at(0, i)).collect()),
    ];
    for s in 0..2 {
        for i in 0..N {
            faces.push(polygon(vec![
                at(s, i),
                at(s, i + 1),
                at(s + 1, i + 1),
                at(s + 1, i),
            ]));
        }
    }
    m.faces = faces.into();
    m
}

/// Both end faces' outlines and every long edge: all the block's hard edges.
fn hard_edges() -> Vec<(u32, u32)> {
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut e = Vec::new();
    for i in 0..N {
        e.push(key(2 * N + i, 2 * N + (i + 1) % N));
        e.push(key(i, (i + 1) % N));
        e.push(key(i, N + i));
        e.push(key(N + i, 2 * N + i));
    }
    e
}

fn bevel(rows: u32, corner: CornerPattern) -> Mesh {
    let settings = EdgeBevelSettings {
        width: W,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            shape: EdgeBevelShape::Round,
            mode: EdgeBevelMode::Inset,
            support: 0.,
            corner,
            ..Default::default()
        },
    };
    let out = edge_bevel_with(&stairs(), &hard_edges(), &settings, None).unwrap();
    out.mesh.validate().unwrap();
    out.mesh
}

#[test]
fn the_end_face_sweeps_around_each_inside_corner() {
    for rows in [2u32, 3, 4, 6] {
        let m = bevel(rows, CornerPattern::Balanced);
        let what = format!("rows {rows}");
        // The front end face: the polygon flat at z = 1 with the most
        // corners.
        let cap = m
            .faces
            .iter()
            .filter(|f| f.vertices.iter().all(|&v| m.vertices[v as usize].z == 1.))
            .max_by_key(|f| f.vertices.len())
            .unwrap();
        for (cx, cy) in [(2., 1.), (1., 2.)] {
            // The cove's axis is a width out from each wall; the end
            // face's corner is rounded about it at twice the width
            // (the cove's outline, offset by the strips' width).
            let axis = DVec3::new(cx + W, cy + W, 1.);
            let near: Vec<DVec3> = cap
                .vertices
                .iter()
                .map(|&v| m.vertices[v as usize])
                .filter(|p| p.distance(DVec3::new(cx, cy, 1.)) < 3. * W)
                .collect();
            assert_eq!(
                near.len(),
                rows as usize + 1,
                "{what}: the end face's corner at ({cx}, {cy}) isn't a round of {rows} segments: {near:?}"
            );
            for p in &near {
                assert!(
                    (p.distance(axis) - 2. * W).abs() < 1e-9,
                    "{what}: {p} is off the round about {axis}"
                );
            }
            // The old mitre point (where the pinch was) is gone.
            let mitre = DVec3::new(cx - W, cy - W, 1.);
            assert!(
                m.vertices.iter().all(|p| p.distance(mitre) > 1e-6),
                "{what}: the end face still meets at the mitre point {mitre}"
            );
        }
        // Each strip keeps its width to its end: along the tread at
        // y = 1, the end face's side and the tread's side end level
        // with the cove (x = 2 + W).
        for p in [
            DVec3::new(2. + W, 1. - W, 1.),
            DVec3::new(2. + W, 1., 1. - W),
        ] {
            assert!(
                m.vertices.iter().any(|q| q.distance(p) < 1e-9),
                "{what}: no strip end at {p}"
            );
        }
        // The corner between the end face, the tread and the riser is
        // filled with quads only.
        let corner = DVec3::new(2., 1., 1.);
        for f in m.faces.iter().filter(|f| {
            f.vertices
                .iter()
                .all(|&v| m.vertices[v as usize].distance(corner) < 2.5 * W)
        }) {
            assert_eq!(
                f.vertices.len(),
                4,
                "{what}: a {}-sided polygon at the corner",
                f.vertices.len()
            );
        }
    }
}

/// The end face's outline alone (no cove): the inside corners keep their
/// picture-frame mitre, the end face's corner one point.
#[test]
fn the_outline_alone_keeps_its_mitre() {
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let front: Vec<_> = (0..N)
        .map(|i| key(2 * N + i, 2 * N + (i + 1) % N))
        .collect();
    let settings = EdgeBevelSettings {
        width: W,
        rows: 4,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions::default(),
    };
    let m = edge_bevel_with(&stairs(), &front, &settings, None)
        .unwrap()
        .mesh;
    m.validate().unwrap();
    for (cx, cy) in [(2., 1.), (1., 2.)] {
        let mitre = DVec3::new(cx - W, cy - W, 1.);
        assert!(
            m.vertices.iter().any(|p| p.distance(mitre) < 1e-9),
            "no mitre point at {mitre}"
        );
    }
}

/// Every Mitering Style and row count still closes the block.
#[test]
fn every_pattern_closes_the_stairs() {
    for rows in [1u32, 2, 3, 4] {
        for corner in [
            CornerPattern::NoMitering,
            CornerPattern::Balanced,
            CornerPattern::Patch,
            CornerPattern::Uniform,
            CornerPattern::Pinch,
            CornerPattern::Radial,
        ] {
            bevel(rows, corner);
        }
    }
}
