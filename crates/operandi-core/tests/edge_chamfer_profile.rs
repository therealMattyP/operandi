//! Edge Chamfer with a profile (CPF-01..30, measured 2026-12-28; #2652).
use glam::{DVec2, DVec3};
use operandi_core::*;
use std::sync::Arc;

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A strip of wall two polygons high, `bend` degrees apart at the edge (0,
/// 1) that runs along Z; seen along Z the edge is at the origin.
fn wall(bend: f64) -> Mesh {
    let half = (bend / 2.).to_radians();
    let (left, right) = (
        DVec3::new(-half.cos(), -half.sin(), 0.),
        DVec3::new(half.cos(), -half.sin(), 0.),
    );
    let z = DVec3::Z;
    Mesh {
        vertices: vec![DVec3::ZERO, z, left, left + z, right, right + z],
        faces: vec![face(vec![0, 2, 3, 1]), face(vec![4, 0, 1, 5])].into(),
        ..Default::default()
    }
}

/// An open tube of radius 1 around Y with a loop of points at y = 0.
fn tube(sides: u32) -> Mesh {
    let ring = |y: f64| {
        (0..sides).map(move |i| {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(sides);
            DVec3::new(a.cos(), y, a.sin())
        })
    };
    let n = sides;
    Mesh {
        vertices: ring(-1.).chain(ring(0.)).chain(ring(1.)).collect(),
        faces: (0..2)
            .flat_map(|r| (0..n).map(move |i| (r * n + i, r * n + (i + 1) % n)))
            .map(|(a, b)| face(vec![a, a + n, b + n, b]))
            .collect(),
        ..Default::default()
    }
}
fn tube_loop(n: u32) -> Vec<(u32, u32)> {
    (0..n).map(|i| (n + i, n + (i + 1) % n)).collect()
}

fn drawn(points: &[(f64, f64)]) -> Profile {
    Profile::Custom(Arc::new(CustomProfile {
        name: "Mine".into(),
        label: String::new(),
        caption: String::new(),
        dimension: ProfileDimension::OneD,
        axis: ProfileAxis::Z,
        closed: false,
        points: points.iter().map(|&(x, y)| DVec2::new(x, y)).collect(),
        size: DVec2::ONE,
        source: None,
    }))
}
/// A half circle with a point at its top.
fn half_circle() -> Profile {
    let points: Vec<_> = (0..=8)
        .map(|k| (180. - 22.5 * f64::from(k)).to_radians())
        .map(|a| (0.5 + 0.5 * a.cos(), 0.5 * a.sin()))
        .collect();
    drawn(&points)
}

fn settings(shape: Profile, width: f64) -> EdgeBevelSettings {
    let mut s = EdgeBevelSettings {
        width,
        rows: 1,
        depth: 100.,
        chamfer: true,
        options: EdgeBevelOptions::default(),
    };
    s.options.profile.shape = Some(shape);
    s
}
fn chamfer(m: &Mesh, edges: &[(u32, u32)], s: &EdgeBevelSettings) -> Mesh {
    let made = edge_bevel_with(m, edges, s, None).unwrap().mesh;
    made.validate().unwrap();
    made
}
/// The new points of a chamfered [`wall`]'s end at Z 0, from -X to +X, by
/// their place along the strip and their height over it, for a strip
/// `width` wide.
fn section(made: &Mesh, bend: f64, offset: f64) -> (f64, Vec<DVec2>) {
    let half = (bend / 2.).to_radians();
    let width = 2. * offset * half.cos();
    let base = -offset * half.sin();
    let mut points: Vec<DVec2> = made
        .vertices
        .iter()
        .filter(|p| p.z.abs() < 1e-9 && p.x.abs() < 0.6)
        .map(|p| DVec2::new((p.x + width / 2.) / width, p.y - base))
        .collect();
    points.sort_by(|p, q| p.x.total_cmp(&q.x));
    (width, points)
}
fn top(points: &[DVec2]) -> f64 {
    points.iter().map(|q| q.y).fold(f64::MIN, f64::max)
}
fn bottom(points: &[DVec2]) -> f64 {
    points.iter().map(|q| q.y).fold(f64::MAX, f64::min)
}

#[test]
fn the_height_goes_by_the_strips_width_at_every_bend() {
    // CPF-01..03: the same share of the width, flat or bent, in or out.
    for bend in [0., 1., 10., 45., 90., -10., -90.] {
        for offset in [0.05, 0.1, 0.2] {
            let made = chamfer(&wall(bend), &[(0, 1)], &settings(half_circle(), offset));
            let (width, points) = section(&made, bend, offset);
            assert_eq!(points.len(), 9, "{bend}: {points:?}");
            assert!((top(&points) - width / 2.).abs() < 1e-9, "{bend} {offset}");
            // CPF-05: the borders stay on the surface.
            assert!(points[0].length() < 1e-9 && (points[8] - DVec2::X).length() < 1e-9);
        }
    }
}

#[test]
fn a_loop_round_a_plain_wall_stands_out_by_the_height() {
    // #2652: the points stand H out, straight out (CPF-06).
    for sides in [3, 4, 6, 8, 24] {
        for offset in [0.1, 0.2] {
            let made = chamfer(
                &tube(sides),
                &tube_loop(sides),
                &settings(half_circle(), offset),
            );
            let tops = made
                .vertices
                .iter()
                .filter(|p| p.y.abs() < 1e-9)
                .map(|p| p.length() - 1.)
                .collect::<Vec<_>>();
            assert_eq!(tops.len(), sides as usize);
            assert!(tops.iter().all(|h| (h - offset).abs() < 1e-9), "{tops:?}");
        }
    }
}

#[test]
fn the_bump_goes_where_the_polygons_face() {
    // CPF-04: turned polygons turn the bump.
    let mut m = wall(0.);
    for f in &mut m.faces {
        f.vertices.reverse();
    }
    let made = chamfer(&m, &[(0, 1)], &settings(half_circle(), 0.1));
    assert!((bottom(&section(&made, 0., 0.1).1) + 0.1).abs() < 1e-9);
}

#[test]
fn depth_and_reverse_depth_scale_the_bump() {
    // CPF-10, CPF-11.
    for (depth, flip, high) in [
        (0., false, 0.),
        (50., false, 0.05),
        (200., false, 0.2),
        (-100., false, -0.1),
        (100., true, -0.1),
    ] {
        let mut s = settings(half_circle(), 0.1);
        s.depth = depth;
        s.options.profile.reverse_inset = flip;
        let points = section(&chamfer(&wall(0.), &[(0, 1)], &s), 0., 0.1).1;
        assert_eq!(points.len(), 9, "{depth}");
        assert!((points[4].y - high).abs() < 1e-9, "{depth} {flip}");
    }
}

#[test]
fn the_profile_sets_the_rows_and_only_round_uses_it() {
    // CPF-12, CPF-13.
    let mut s = settings(half_circle(), 0.1);
    let one = chamfer(&wall(90.), &[(0, 1)], &s);
    s.rows = 8;
    assert_eq!(chamfer(&wall(90.), &[(0, 1)], &s), one);
    s.options.shape = EdgeBevelShape::Square;
    let square = chamfer(&wall(90.), &[(0, 1)], &s);
    s.options.profile.shape = None;
    assert_eq!(chamfer(&wall(90.), &[(0, 1)], &s), square);
}

#[test]
fn each_loop_starts_away_from_the_first_polygon_on_its_edges() {
    // CPF-30, CPF-31: two loops with one row of polygons between them, the
    // rows numbered bottom, top, middle. The lower loop's first polygon is
    // below it, the upper loop's above it.
    let n = 8;
    let mut m = tube(n);
    let top = 3 * n;
    let lowest: Vec<DVec3> = m.vertices[..n as usize].to_vec();
    m.vertices
        .extend(lowest.iter().map(|p| DVec3::new(p.x, 2., p.z)));
    let row = |r: u32| {
        (0..n)
            .map(move |i| (r * n + i, r * n + (i + 1) % n))
            .map(|(a, b)| face(vec![a, a + n, b + n, b]))
    };
    assert_eq!(m.vertices.len() as u32, top + n);
    m.faces = row(0).chain(row(2)).chain(row(1)).collect();
    let mut edges = tube_loop(n);
    edges.extend((0..n).map(|i| (2 * n + i, 2 * n + (i + 1) % n)));
    let made = chamfer(
        &m,
        &edges,
        &settings(drawn(&[(0., 0.), (0.25, 0.25), (1., 0.)]), 0.1),
    );
    for y in [0.05, 0.95] {
        let tops = made
            .vertices
            .iter()
            .filter(|p| (p.y - y).abs() < 1e-9)
            .count();
        assert_eq!(tops, 8, "{y}");
    }
}

/// The section of `points` on a flat wall with a strip 0.2 wide.
fn on_flat(points: &[(f64, f64)]) -> Vec<DVec2> {
    let made = chamfer(&wall(0.), &[(0, 1)], &settings(drawn(points), 0.1));
    section(&made, 0., 0.1).1
}

#[test]
fn the_curve_is_read_by_its_proportions() {
    // CPF-20: size and place don't matter.
    let small = on_flat(&[(0., 0.), (0.5, 0.25), (1., 0.)]);
    let large = on_flat(&[(3., 7.), (5., 8.), (7., 7.)]);
    assert!((small[1].y - 0.05).abs() < 1e-9 && (large[1].y - 0.05).abs() < 1e-9);
    // CPF-22: drawn from right to left it goes in.
    assert!((on_flat(&[(1., 0.), (0.5, 0.25), (0., 0.)])[1].y + 0.05).abs() < 1e-9);
    // CPF-24: level ends keep a dip, also a hair off level.
    for end in [0., -3e-8] {
        assert!((on_flat(&[(0., 0.), (0.5, -0.25), (1., end)])[1].y + 0.05).abs() < 1e-6);
    }
    // CPF-23: a clearly lower end turns the curve round, in to out.
    assert!(on_flat(&[(0., 0.), (0.5, -0.25), (1., -0.01)])[1].y > 0.04);
    // CPF-21: a ramp is tilted. In its box of 1 x 1 the middle point is
    // sqrt(1/8) from the slanted line; the box is half as high as long.
    let ramp = on_flat(&[(0., 0.), (0.25, 0.375), (1., 0.5)]);
    let away = (0.75 - 0.25) / 2f64.sqrt();
    assert!((ramp[1].y - away * 0.5 * 0.2).abs() < 1e-9, "{ramp:?}");
}

#[test]
fn a_lopsided_profile_runs_the_same_way_round_a_loop() {
    // CPF-30: also over the edge whose point numbers run the other way, and
    // starting on the side away from the first polygon (below the loop).
    let shape = drawn(&[(0., 0.), (0.25, 0.25), (1., 0.)]);
    for reverse in [false, true] {
        let mut s = settings(shape.clone(), 0.1);
        s.options.profile.reverse_direction = reverse;
        let made = chamfer(&tube(8), &tube_loop(8), &s);
        let at = if reverse { -0.05 } else { 0.05 };
        let tops = made
            .vertices
            .iter()
            .filter(|p| (p.y - at).abs() < 1e-9)
            .count();
        assert_eq!(tops, 8, "{reverse}");
    }
}

#[test]
fn every_library_shape_makes_a_sound_mesh() {
    // One edge, a whole loop, and a run that ends inside the wall.
    for shape in ProfileShape::ALL {
        for bend in [0., 60.] {
            let made = chamfer(&wall(bend), &[(0, 1)], &settings(shape.into(), 0.1));
            let rows = shape.points().len() - 1;
            assert_eq!(made.faces.len(), 2 + rows, "{shape:?}");
        }
        let edges = tube_loop(8);
        chamfer(&tube(8), &edges, &settings(shape.into(), 0.1));
        chamfer(&tube(8), &edges[..3], &settings(shape.into(), 0.1));
    }
}

/// Edge Bevel across a flat wall: the profile stands out as Edge Chamfer's
/// does (the maintainer, 2027-01-02). It used to come out flat there.
#[test]
fn edge_bevel_stands_out_on_a_flat_wall_too() {
    for (m, edges) in [(wall(0.), vec![(0, 1)]), (tube(16), tube_loop(16))] {
        for shape in [half_circle(), Profile::Shape(ProfileShape::Step)] {
            let chamfered = settings(shape, 0.1);
            let mut bevelled = EdgeBevelSettings {
                chamfer: false,
                ..chamfered.clone()
            };
            // The profile's own points set the rows, and it replaces the
            // Edge Shape.
            bevelled.rows = 5;
            bevelled.options.shape = EdgeBevelShape::Square;
            let bevel = |s: &EdgeBevelSettings| edge_bevel_with(&m, &edges, s, None).unwrap().mesh;
            let (a, b) = (bevel(&bevelled), bevel(&chamfered));
            a.validate().unwrap();
            assert_eq!(a.faces, b.faces);
            let apart = (a.vertices.iter().zip(b.vertices.iter())).map(|(p, q)| p.distance(*q));
            assert!(apart.fold(0., f64::max) < 1e-12);
            // A saved Mesh Stack step keeps its look.
            bevelled.options.stack_step = true;
            assert_ne!(bevel(&bevelled).vertices, b.vertices);
        }
    }
}

/// At a corner Edge Bevel keeps its own layout, also beside a flat edge.
#[test]
fn edge_bevel_keeps_its_layout_at_corners() {
    let chamfered = settings(half_circle(), 0.1);
    let bevelled = EdgeBevelSettings {
        chamfer: false,
        ..chamfered.clone()
    };
    let bevel = |s| {
        edge_bevel_with(&wall(90.), &[(0, 1)], s, None)
            .unwrap()
            .mesh
    };
    assert_ne!(bevel(&bevelled).vertices, bevel(&chamfered).vertices);
}
