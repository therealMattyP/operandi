//! Filling a closed surface with tetrahedra (`solid_fill.rs`): the
//! tetrahedra fill the body's volume and no more, keep the surface's
//! points as corners, have no inside-out or flat ones, and are the same
//! every time.

use crate::cloth_tests::volume;
use crate::solid_fill::fill;
use crate::*;

/// A box of `size` around `centre`, each face split into `n` × `n`
/// squares, triangles facing out.
pub(crate) fn boxed(n: u32, size: [f32; 3], centre: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points: Vec<Vec3> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let mut at = |p: [i64; 3], points: &mut Vec<Vec3>| -> u32 {
        *index.entry(p).or_insert_with(|| {
            let q = |k: usize| centre[k] + size[k] * (p[k] as f32 / n as f32 - 0.5);
            points.push([q(0), q(1), q(2)]);
            (points.len() - 1) as u32
        })
    };
    let mut triangles = Vec::new();
    let n = i64::from(n);
    // Each face: the axis it faces along, which end, and its two in-plane axes
    // in the order that makes the triangles face out.
    for (axis, end, u, v) in [
        (0, n, 1, 2),
        (0, 0, 2, 1),
        (1, n, 2, 0),
        (1, 0, 0, 2),
        (2, n, 0, 1),
        (2, 0, 1, 0),
    ] {
        for j in 0..n {
            for i in 0..n {
                let corner = |di: i64, dj: i64| {
                    let mut p = [0i64; 3];
                    p[axis] = end;
                    p[u] = i + di;
                    p[v] = j + dj;
                    p
                };
                let [a, b, c, d] = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)]
                    .map(|p| at(p, &mut points));
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }
    }
    (points, triangles)
}

/// A ring (torus) of radii `big` and `small` around the Y axis,
/// `around` × `across` quads, triangles facing out.
pub(crate) fn ring(big: f32, small: f32, around: u32, across: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let tau = std::f32::consts::TAU;
    let mut points = Vec::new();
    for i in 0..around {
        let a = tau * i as f32 / around as f32;
        for j in 0..across {
            let b = tau * j as f32 / across as f32;
            let r = big + small * b.cos();
            points.push([r * a.cos(), small * b.sin(), r * a.sin()]);
        }
    }
    let id = |i: u32, j: u32| (i % around) * across + (j % across);
    let mut triangles = Vec::new();
    for i in 0..around {
        for j in 0..across {
            let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
            triangles.push([a, c, b]);
            triangles.push([a, d, c]);
        }
    }
    (points, triangles)
}

fn tet_volume(p: &[Vec3], t: &[u32; 4]) -> f32 {
    let [a, b, c, d] = t.map(|v| p[v as usize]);
    let s = |u: Vec3, w: Vec3| [u[0] - w[0], u[1] - w[1], u[2] - w[2]];
    let (u, v, w) = (s(b, a), s(c, a), s(d, a));
    let cross = [
        v[1] * w[2] - v[2] * w[1],
        v[2] * w[0] - v[0] * w[2],
        v[0] * w[1] - v[1] * w[0],
    ];
    (u[0] * cross[0] + u[1] * cross[1] + u[2] * cross[2]).abs() / 6.0
}

/// The filled volume against the surface's, and every point used.
fn check(points: &[Vec3], triangles: &[[u32; 3]], cell: f32, tolerance: f32) {
    let f = fill(points, triangles, cell).unwrap();
    let all: Vec<Vec3> = points.iter().chain(&f.interior).copied().collect();
    let filled: f32 = f.tets.iter().map(|t| tet_volume(&all, t)).sum();
    let surface = volume(points, triangles);
    assert!(
        (filled / surface - 1.0).abs() < tolerance,
        "filled {filled} m³ of {surface} m³"
    );
    let mut used = vec![false; all.len()];
    for t in &f.tets {
        for &v in t {
            used[v as usize] = true;
        }
    }
    let interior_used = used[points.len()..].iter().all(|&u| u);
    assert!(interior_used, "every interior point is a corner");
    let surface_used = used[..points.len()].iter().filter(|&&u| u).count();
    assert!(
        surface_used * 100 >= points.len() * 95,
        "nearly every surface point is a corner: {surface_used} of {}",
        points.len()
    );
    assert!(!f.interior.is_empty(), "the body has points inside");
}

#[test]
fn a_box_is_filled_to_its_volume() {
    let (points, triangles) = boxed(4, [1.0, 0.6, 0.8], [0.0, 1.0, 0.0]);
    check(&points, &triangles, 0.15, 0.01);
}

/// A ring is concave and has a hole: tetrahedra across the hole are
/// dropped, so the filled volume matches the ring's.
#[test]
fn a_ring_is_filled_but_not_its_hole() {
    let (points, triangles) = ring(0.5, 0.2, 32, 12);
    check(&points, &triangles, 0.06, 0.05);
}

#[test]
fn the_same_surface_fills_the_same_way() {
    let (points, triangles) = ring(0.5, 0.2, 24, 10);
    let a = fill(&points, &triangles, 0.08).unwrap();
    let b = fill(&points, &triangles, 0.08).unwrap();
    assert_eq!(a.tets, b.tets);
    assert_eq!(a.interior, b.interior);
}

#[test]
fn a_coarse_cube_still_fills() {
    // Only 8 points on the surface, many inside: the big faces are
    // spanned by tetrahedra from the corners.
    let (points, triangles) = crate::cloth_tests::cube(1.0, [0.0, 0.0, 0.0]);
    check(&points, &triangles, 0.2, 0.01);
}

#[test]
fn a_cell_too_small_for_the_body_is_refused() {
    let (points, triangles) = boxed(2, [10.0, 10.0, 10.0], [0.0; 3]);
    assert!(fill(&points, &triangles, 0.01).is_err());
}

#[test]
fn a_solid_needs_a_closed_mesh() {
    let (points, mut triangles) = boxed(2, [1.0, 1.0, 1.0], [0.0; 3]);
    triangles.pop();
    let mut desc = ClothDesc::new(ClothId(1), points, triangles);
    let e = crate::solid_fill::fill_cloth(&mut desc, &mut SolidDesc::new(0.2))
        .err()
        .unwrap();
    assert!(e.to_string().contains("closed"), "{e}");
}

/// An icosphere of radius `r` round `centre`, `level` subdivisions,
/// triangles facing out.
pub(crate) fn ball(r: f32, centre: Vec3, level: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v: Vec<[f32; 3]> = vec![
        [-1., t, 0.],
        [1., t, 0.],
        [-1., -t, 0.],
        [1., -t, 0.],
        [0., -1., t],
        [0., 1., t],
        [0., -1., -t],
        [0., 1., -t],
        [t, 0., -1.],
        [t, 0., 1.],
        [-t, 0., -1.],
        [-t, 0., 1.],
    ];
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let unit = |p: [f32; 3]| {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        p.map(|x| x / l)
    };
    v = v.into_iter().map(unit).collect();
    for _ in 0..level {
        let mut mid = std::collections::HashMap::new();
        let mut next = Vec::new();
        for [a, b, c] in f {
            let mut m = |i: u32, j: u32| {
                *mid.entry((i.min(j), i.max(j))).or_insert_with(|| {
                    let (p, q) = (v[i as usize], v[j as usize]);
                    v.push(unit([p[0] + q[0], p[1] + q[1], p[2] + q[2]]));
                    (v.len() - 1) as u32
                })
            };
            let (ab, bc, ca) = (m(a, b), m(b, c), m(c, a));
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        f = next;
    }
    let points = v
        .iter()
        .map(|p| {
            [
                centre[0] + r * p[0],
                centre[1] + r * p[1],
                centre[2] + r * p[2],
            ]
        })
        .collect();
    (points, f)
}

/// A cage covers a detailed ball with far fewer points than its own,
/// every surface point inside one of its tetrahedra, and weighs as the
/// ball would.
#[test]
fn a_cage_holds_every_point_of_a_detailed_ball() {
    let (points, triangles) = ball(0.25, [0.0, 1.0, 0.0], 4);
    let f = crate::solid_fill::cage(&points, &triangles, 0.1).unwrap();
    assert!(
        f.interior.len() < points.len() / 4,
        "{} nodes",
        f.interior.len()
    );
    let all: Vec<Vec3> = points.iter().chain(&f.interior).copied().collect();
    let caged: f32 = f.tets.iter().map(|t| tet_volume(&all, t)).sum();
    let body = volume(&points, &triangles);
    assert!(caged > body, "the cage covers the ball");
    assert!((f.mass_share * caged / body - 1.0).abs() < 1.0e-3);
    let v: Vec<rapier3d::math::Vector> = all.iter().map(|p| (*p).into()).collect();
    let mut desc = SolidDesc::new(0.1);
    desc.tets = f.tets.clone();
    let solid = crate::solid_tets::SolidTets::new(&v, &triangles, &desc);
    let followers: Vec<u32> = solid.follower_points().collect();
    assert_eq!(followers.len(), points.len(), "every surface point rides");
    let mut moved = v.clone();
    for (p, by, w) in solid.riders() {
        moved[p] = (0..4).map(|k| v[by[k]] * w[k]).sum();
    }
    for p in 0..points.len() {
        assert!(
            (moved[p] - v[p]).length() < 1.0e-5,
            "point {p} stays where it is at rest"
        );
    }
}

/// The cage of a body that is the same left and right, front and back is
/// so too, whatever number of cubes the body needs. Otherwise it gives
/// more to one side, and a ball bounces off sideways.
#[test]
fn a_cage_of_a_symmetric_body_is_symmetric() {
    let (points, triangles) = ball(0.15, [0.0, 0.3, 0.0], 2);
    for cell in [0.05, 0.06, 0.07] {
        let f = crate::solid_fill::cage(&points, &triangles, cell).unwrap();
        // Each tetrahedron as its corners' places in thousandths of a cell.
        let tets = |flip: [f32; 3]| -> std::collections::BTreeSet<Vec<[i32; 3]>> {
            (f.tets.iter())
                .map(|t| {
                    let mut corners: Vec<[i32; 3]> = (t.iter())
                        .map(|&v| {
                            let p = f.interior[v as usize - points.len()];
                            std::array::from_fn(|a| (p[a] * flip[a] / cell * 1000.0).round() as i32)
                        })
                        .collect();
                    corners.sort_unstable();
                    corners
                })
                .collect()
        };
        assert!(
            tets([1.0; 3]) == tets([-1.0, 1.0, 1.0]),
            "left and right, cell {cell}"
        );
        assert!(
            tets([1.0; 3]) == tets([1.0, 1.0, -1.0]),
            "front and back, cell {cell}"
        );
    }
}
