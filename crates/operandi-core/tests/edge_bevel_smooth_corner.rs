//! The corner where three or more rounded strips meet swells smoothly from
//! the strips to its middle, with no dent behind the rim and no spike in the
//! middle (EBK-10..13, issue #2838). Only the points inside the corner
//! moved: No Mitering still has the old surface, in the same layout.
//! The measured cases themselves are in `edge_bevel_corner_measured.rs`.
use glam::{DVec2, DVec3};
use operandi_core::*;

const INSET: f64 = 0.1;

/// How far, in Insets, a point may lie below the strips: the surface between
/// the measured lines is our approximation (EBK-12). The dent was 0.03 deep.
const SLACK: f64 = 0.005;

fn cube() -> Mesh {
    primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap()
}

fn mesh_of(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let polygon = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(polygon).collect();
    Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    }
}

fn edges_at(m: &Mesh, at: DVec3) -> Vec<(u32, u32)> {
    let corner = m.vertices.iter().position(|p| p.distance(at) < 1e-9);
    let corner = corner.unwrap() as u32;
    let mut edges = m.edges();
    edges.retain(|&(a, b)| a == corner || b == corner);
    edges
}

fn settings(rows: u32, chamfer: bool, corner: CornerPattern) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions {
            corner,
            ..Default::default()
        },
    }
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], settings: &EdgeBevelSettings) -> Mesh {
    let out = edge_bevel_with(m, edges, settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

/// A pyramid with `n` sides, its tip at (0, 0, 1).
fn pyramid(n: u32) -> Mesh {
    let rim = |i: u32| {
        let turn = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        DVec3::new(turn.cos(), turn.sin(), 0.)
    };
    let mut vertices: Vec<DVec3> = (0..n).map(rim).collect();
    vertices.push(DVec3::Z);
    let mut faces: Vec<Vec<u32>> = (0..n).map(|i| vec![i, (i + 1) % n, n]).collect();
    faces.push((0..n).rev().collect());
    mesh_of(vertices, faces)
}

/// The points inside the cube's rounded corner: past all three strips.
fn inside_cube_corner(m: &Mesh) -> Vec<DVec3> {
    let start = 1. - INSET + 1e-9;
    let mut inside = m.vertices.to_vec();
    inside.retain(|p| p.min_element() > start);
    inside
}

/// How many times the Inset each point lies from the round's center.
fn heights(points: &[DVec3]) -> Vec<f64> {
    let center = DVec3::splat(1. - INSET);
    points.iter().map(|p| p.distance(center) / INSET).collect()
}

#[test]
fn a_cube_corner_swells_from_the_strips_to_its_middle() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for chamfer in [false, true] {
        for rows in 3..=9 {
            let what = format!("chamfer {chamfer}, {rows} segments");
            let out = bevel(
                &m,
                &edges,
                &settings(rows, chamfer, CornerPattern::Balanced),
            );
            let mut points = inside_cube_corner(&out);
            // From the middle outward.
            let off_axis = |p: &DVec3| p.distance(DVec3::splat(p.element_sum() / 3.));
            points.sort_by(|a, b| off_axis(a).total_cmp(&off_axis(b)));
            let heights = heights(&points);
            let top = heights[0];
            assert!(top > 1.02, "{what}: the middle is at {top}");
            for h in heights {
                assert!(h > 1. - SLACK, "{what}: a dent, {h}");
                assert!(h < top + SLACK, "{what}: {h} is above the middle, {top}");
            }
        }
    }
}

/// The largest turn, in degrees, between neighboring polygons whose points
/// all lie within `reach` of `tip`.
fn sharpest_turn(m: &Mesh, tip: DVec3, reach: f64) -> f64 {
    use std::collections::BTreeMap;
    let normal = |f: &Face| {
        let p = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
        let sum: DVec3 = (0..f.vertices.len()).map(|i| p(i).cross(p(i + 1))).sum();
        sum.normalize()
    };
    let mut sides: BTreeMap<(u32, u32), DVec3> = BTreeMap::new();
    let mut sharpest = 0f64;
    let near = |f: &&Face| {
        let mut points = f.vertices.iter();
        points.all(|&v| m.vertices[v as usize].distance(tip) < reach)
    };
    for f in m.faces.iter().filter(near) {
        let (n, len) = (normal(f), f.vertices.len());
        for i in 0..len {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % len]);
            if let Some(other) = sides.insert((a.min(b), a.max(b)), n) {
                sharpest = sharpest.max(n.angle_between(other).to_degrees());
            }
        }
    }
    sharpest
}

#[test]
fn no_spike_is_left_in_the_middle() {
    let shapes = [
        ("cube", cube(), DVec3::ONE),
        ("five sides", pyramid(5), DVec3::Z),
    ];
    for (name, m, tip) in shapes {
        let edges = edges_at(&m, tip);
        let turn = |corner| {
            let out = bevel(&m, &edges, &settings(16, false, corner));
            let nearest = out.vertices.iter().map(|p| p.distance(tip));
            let nearest = nearest.fold(f64::MAX, f64::min);
            sharpest_turn(&out, tip, nearest + 0.4 * INSET)
        };
        let (smooth, old) = (
            turn(CornerPattern::Balanced),
            turn(CornerPattern::NoMitering),
        );
        assert!(smooth < 0.6 * old, "{name}: turns {smooth}, was {old}");
    }
}

#[test]
fn only_points_inside_the_corner_move() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in 2..=7 {
        let new = bevel(&m, &edges, &settings(rows, false, CornerPattern::Balanced));
        let patch = bevel(&m, &edges, &settings(rows, false, CornerPattern::Patch));
        let old = bevel(
            &m,
            &edges,
            &settings(rows, false, CornerPattern::NoMitering),
        );
        assert_eq!(new.vertices, patch.vertices, "Default and Patch agree");
        let polygons =
            |m: &Mesh| -> Vec<Vec<u32>> { m.faces.iter().map(|f| f.vertices.to_vec()).collect() };
        assert_eq!(polygons(&new), polygons(&old), "{rows} segments");
        let mut moved = 0;
        for (a, b) in new.vertices.iter().zip(old.vertices.iter()) {
            let step = a.distance(*b);
            if step > 1e-9 {
                moved += 1;
                assert!(a.min_element() > 1. - INSET, "{a} isn't inside the corner");
                assert!(step < 0.15 * INSET, "{a} moved {step}");
            }
        }
        // Two segments have only the middle point, which was right.
        assert_eq!(moved > 0, rows > 2, "{rows} segments: {moved} moved");
    }
}

#[test]
fn an_inner_corner_mirrors_the_outer_one() {
    // The same cube seen from inside: every strip bends the other way.
    let m = cube();
    let mut hollow = m.clone();
    for f in hollow.faces.iter_mut() {
        f.vertices.reverse();
    }
    let edges = edges_at(&m, DVec3::ONE);
    let settings = settings(6, false, CornerPattern::Balanced);
    let sorted = |m: &Mesh| {
        let mut at: Vec<[i64; 3]> = m
            .vertices
            .iter()
            .map(|p| p.to_array().map(|x| (x * 1e8).round() as i64))
            .collect();
        at.sort_unstable();
        at
    };
    let (out, inner) = (
        bevel(&m, &edges, &settings),
        bevel(&hollow, &edges, &settings),
    );
    assert_eq!(sorted(&out), sorted(&inner));
}

#[test]
fn depth_zero_leaves_the_corner_flat() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in [3, 4, 5, 6] {
        let mut settings = settings(rows, false, CornerPattern::Balanced);
        settings.depth = 0.;
        let out = bevel(&m, &edges, &settings);
        // The plane through the three strip corners.
        let level = 3. - INSET * 2.;
        let mut inside = out.vertices.to_vec();
        inside.retain(|p| p.min_element() > 1. - INSET - 1e-9 && p.element_sum() < 3. - 1e-9);
        assert!(inside.len() > 3);
        for p in inside {
            assert!((p.element_sum() - level).abs() < 1e-9, "{rows}: {p}");
        }
    }
}

/// A box corner at (1, 1, 1) with the top (y = 1) in one piece, or split by
/// lines from that corner to `far` points on the top's back side. One side
/// leans, so the top's corner isn't square.
fn box_split_to(far: &[DVec3]) -> Mesh {
    // Bottom 0..4, top 4..8; the corner is 6. The z side leans.
    let mut points = vec![
        DVec3::new(-1., -1., -1.),
        DVec3::new(1., -1., -1.),
        DVec3::new(1., -1., 1.),
        DVec3::new(-1., -1., 1.4),
        DVec3::new(-1., 1., -1.),
        DVec3::new(1., 1., -1.),
        DVec3::new(1., 1., 1.),
        DVec3::new(-1., 1., 1.4),
    ];
    // Around the top from the corner: the corner's x neighbor, the far
    // sides with the split points on them, its z neighbor.
    let mut around = vec![5];
    let mut back = vec![5];
    for &p in far {
        points.push(p);
        let id = points.len() as u32 - 1;
        around.push(id);
        back.push(id);
    }
    around.extend([4, 7]);
    let mut polygons = vec![
        vec![0, 1, 2, 3],
        vec![1, 5, 6, 2],
        vec![2, 6, 7, 3],
        vec![3, 7, 4, 0],
    ];
    let mut wall = vec![1, 0, 4];
    wall.extend(back.iter().rev());
    polygons.push(wall);
    // One top polygon per gap between split lines.
    let mut start = 0;
    for end in (1..=far.len()).chain([around.len() - 1]) {
        let mut top = vec![6];
        top.extend(&around[start..=end]);
        polygons.push(top);
        start = end;
    }
    mesh_of(points, polygons)
}

/// The three edges of the box corner, not the split lines.
const BOX_EDGES: [(u32, u32); 3] = [(5, 6), (6, 7), (2, 6)];

fn split_line() -> DVec3 {
    DVec3::new(0.2, 1., -1.)
}

/// EBK-15: an unselected edge that only splits a flat side changes nothing.
#[test]
fn a_split_side_gives_the_same_corner_as_a_whole_one() {
    let (whole, split) = (box_split_to(&[]), box_split_to(&[split_line()]));
    for corner in [CornerPattern::Balanced, CornerPattern::Patch] {
        for rows in 1..=7 {
            let settings = settings(rows, false, corner);
            let a = bevel(&whole, &BOX_EDGES, &settings);
            let b = bevel(&split, &BOX_EDGES, &settings);
            let what = format!("{corner:?}, {rows} segments");
            assert_eq!(b.vertices.len(), a.vertices.len() + 1, "{what}");
            assert_eq!(b.faces.len(), a.faces.len() + 1, "{what}");
            for p in b.vertices.iter() {
                let same = a.vertices.iter().any(|q| p.distance(*q) < 1e-9);
                assert!(same || *p == split_line(), "{what}: {p} is new");
            }
        }
    }
}

/// Where the split line ends at the bevel.
fn split_end(out: &Mesh) -> DVec3 {
    let far = out.vertices.iter().position(|p| *p == split_line());
    let far = far.unwrap() as u32;
    let others = out.edges().into_iter().filter_map(|(a, b)| match far {
        f if f == a => Some(b),
        f if f == b => Some(a),
        _ => None,
    });
    let mut ends: Vec<DVec3> = others.map(|o| out.vertices[o as usize]).collect();
    ends.retain(|p| p.z > 0.);
    assert_eq!(ends.len(), 1, "{ends:?}");
    ends[0]
}

fn on_its_line(p: DVec3) -> bool {
    let line = (split_line() - DVec3::ONE).normalize();
    (p - DVec3::ONE).cross(line).length() < 1e-9 && (p.distance(DVec3::ONE) - INSET).abs() < 1e-9
}

/// The point still slides the Inset along the split line everywhere the
/// unsplit corner wasn't measured, and where only two strips meet (EB-CB-02).
#[test]
fn other_split_corners_stay_as_they_were() {
    let split = box_split_to(&[split_line()]);
    let default = settings(4, false, CornerPattern::Balanced);
    assert!(!on_its_line(split_end(&bevel(
        &split, &BOX_EDGES, &default
    ))));

    let two = bevel(&split, &[(5, 6), (6, 7)], &default);
    assert!(on_its_line(split_end(&two)), "two strips");

    for corner in [CornerPattern::NoMitering, CornerPattern::Pinch] {
        let out = bevel(&split, &BOX_EDGES, &settings(4, false, corner));
        assert!(on_its_line(split_end(&out)), "{corner:?}");
    }

    let mut square = default.clone();
    square.options.shape = EdgeBevelShape::Square;
    let out = bevel(&split, &BOX_EDGES, &square);
    assert!(on_its_line(split_end(&out)), "Square");

    let lines = box_split_to(&[split_line(), DVec3::new(-0.6, 1., -1.)]);
    let out = bevel(&lines, &BOX_EDGES, &default);
    assert!(on_its_line(split_end(&out)), "two split lines");
}

/// The point that leaves the split line takes the UV of where it now lies.
#[test]
fn the_moved_point_keeps_the_uvs_in_place() {
    let mut split = box_split_to(&[split_line()]);
    let flat = |p: DVec3| DVec2::new(p.x, p.z);
    let points = &split.vertices;
    let uvs_of = |f: &Face| {
        let corners = f.vertices.iter();
        corners.map(|&v| Some(flat(points[v as usize]))).collect()
    };
    let uvs: Vec<Vec<Option<DVec2>>> = split.faces.iter().map(uvs_of).collect();
    split.uv_maps.insert("Texture".into(), uvs);
    for chamfer in [false, true] {
        let settings = settings(4, chamfer, CornerPattern::Balanced);
        let out = bevel(&split, &BOX_EDGES, &settings);
        let mut top = 0;
        for (f, uvs) in out.faces.iter().zip(out.uv_maps["Texture"].iter()) {
            let at = |v: &u32| out.vertices[*v as usize];
            if !f.vertices.iter().all(|v| (at(v).y - 1.).abs() < 1e-9) {
                continue;
            }
            top += 1;
            for (v, uv) in f.vertices.iter().zip(uvs) {
                let p = at(v);
                let uv = uv.unwrap_or_else(|| panic!("{p} has no UV, chamfer {chamfer}"));
                assert!(uv.distance(flat(p)) < 1e-9, "{p} has {uv}");
            }
        }
        assert_eq!(top, 2, "the top's two polygons");
    }
}

/// Every new point gets its weight, also on the strips' rows and inside the
/// corner, with the side whole or split.
#[test]
fn the_corner_keeps_the_point_weights() {
    for lines in [&[][..], &[split_line()][..]] {
        let mut m = box_split_to(lines);
        let weights = (0..m.vertices.len() as u32).map(|v| (v, 0.5)).collect();
        m.attributes.point_weights.insert("Weight".into(), weights);
        for chamfer in [false, true] {
            let settings = settings(4, chamfer, CornerPattern::Balanced);
            let out = bevel(&m, &BOX_EDGES, &settings);
            let weights = &out.attributes.point_weights["Weight"];
            let missing: Vec<u32> = (0..out.vertices.len() as u32)
                .filter(|v| weights.get(v).is_none_or(|w| (w - 0.5).abs() > 1e-9))
                .collect();
            assert!(missing.is_empty(), "chamfer {chamfer}: {missing:?}");
        }
    }
}

/// A flat top with a square hole (or block) whose rim corner 7 is at
/// (-0.3, 1, 0.3). With `far`, unselected lines run from there to the top's
/// corner 2 at `far`, and from rim corner 5 to corner 0, opposite.
fn outline(far: DVec2, split: bool, floor: f64) -> Mesh {
    // The top's rim 0..4, the outline 4..8, its floor 8..12, bottom 12..16.
    let outer = [[-far.x, -far.y], [1., -1.], [far.x, far.y], [-1., 1.]];
    let inner = [[-0.3, -0.3], [0.3, -0.3], [0.3, 0.3], [-0.3, 0.3]];
    let rings = [(outer, 1.), (inner, 1.), (inner, floor), (outer, -1.)];
    let ring = |(ring, y): ([[f64; 2]; 4], f64)| ring.map(|[x, z]| DVec3::new(x, y, z));
    let points: Vec<DVec3> = rings.into_iter().flat_map(ring).collect();
    // Unsplit, the lines run from the two other outline corners.
    let mut polygons = if split {
        vec![vec![5, 6, 7, 2, 1, 0], vec![7, 4, 5, 0, 3, 2]]
    } else {
        vec![vec![4, 5, 6, 2, 1, 0], vec![6, 7, 4, 0, 3, 2]]
    };
    for k in 0..4 {
        let j = (k + 1) % 4;
        polygons.push(vec![4 + j, 4 + k, 8 + k, 8 + j]);
        polygons.push(vec![k, j, 12 + j, 12 + k]);
    }
    polygons.extend([vec![11, 10, 9, 8], vec![12, 13, 14, 15]]);
    let m = mesh_of(points, polygons);
    m.validate().unwrap();
    m
}

/// The new points on the flat top around `corner`, in Insets from it.
fn on_the_top_near(m: &Mesh, corner: DVec3, inset: f64) -> Vec<[i64; 2]> {
    let mut near: Vec<[i64; 2]> = m
        .vertices
        .iter()
        .filter(|p| (p.y - 1.).abs() < 1e-9 && p.distance(corner) < 3. * inset)
        .map(|p| {
            let x = (*p - corner) / inset;
            [x.x, x.z].map(|x| (x * 1e6).round() as i64)
        })
        .collect();
    near.sort_unstable();
    near
}

/// How many four-sided polygons have two sides that cross, from above.
fn folded(m: &Mesh) -> usize {
    let folds = |f: &&Face| {
        let at = |i: usize| {
            let p = m.vertices[f.vertices[i] as usize];
            DVec2::new(p.x, p.z)
        };
        let side = |a: usize, b: usize, c: usize| (at(b) - at(a)).perp_dot(at(c) - at(a));
        let cross = |a, b, c, d| {
            side(a, b, c) * side(a, b, d) < -1e-14 && side(c, d, a) * side(c, d, b) < -1e-14
        };
        f.vertices.len() == 4 && (cross(0, 1, 2, 3) || cross(1, 2, 3, 0))
    };
    m.faces.iter().filter(folds).count()
}

/// A tester's die: a sunk outline on a flat top, its rim and its upright
/// edges beveled, with an unselected edge from a corner of the rim running
/// out close to one of its sides. The corner's point slid along that edge to
/// the wrong side of the other strip, and the strip folded over itself. It
/// gets the whole side's round now.
#[test]
fn a_split_that_would_fold_keeps_the_whole_corner() {
    let inset = 0.02;
    let edges = outline_edges();
    let corner = DVec3::new(-0.3, 1., 0.3);
    // Close to the bottom side, 45 degrees off it, and steep. The outline
    // alone has one point there on a whole side.
    for far in [[1., 0.95], [0.9, 1.5], [-0.2, 1.6]].map(DVec2::from) {
        for floor in [0., 1.4] {
            for rows in [2, 3, 4] {
                let mut settings = settings(rows, false, CornerPattern::Balanced);
                settings.width = inset;
                let split = bevel(&outline(far, true, floor), &edges, &settings);
                let whole = bevel(&outline(far, false, floor), &edges, &settings);
                let what = format!("to {far}, floor {floor}, {rows} segments");
                assert_eq!(folded(&split), 0, "{what}");
                let round = on_the_top_near(&split, corner, inset);
                assert_eq!(round, on_the_top_near(&whole, corner, inset), "{what}");
                assert_eq!(round.len() as u32, rows + 1, "{what}");
                // A quarter circle of twice the Inset about (1, -1) (EBF-01).
                for [x, z] in round {
                    let from = DVec2::new(x as f64, z as f64) / 1e6 - DVec2::new(1., -1.);
                    assert!((from.length() - 2.).abs() < 1e-5, "{what}: {from}");
                }
                let split = bevel(&outline(far, true, floor), &edges[..4], &settings);
                assert_eq!(folded(&split), 0, "{what}, outline only");
                let point = on_the_top_near(&split, corner, inset);
                assert_eq!(point, [[-1_000_000, 1_000_000]], "{what}");
            }
        }
    }
}

/// The outline's four edges, then the four upright ones.
fn outline_edges() -> Vec<(u32, u32)> {
    let rim = (4..8).map(|k| (k, 4 + (k + 1) % 4));
    rim.chain((4..8).map(|k| (k, k + 4))).collect()
}

/// Where the edge leads away from both sides nothing folds, and the one
/// point stays on it as measured (EB-CB-02, EBF-02).
#[test]
fn a_split_that_folds_nothing_keeps_its_point_on_the_edge() {
    // Exactly in line with the left side, then up to 160 degrees off the
    // bottom one.
    for far in [[-0.3, 1.6], [-0.4, 1.6], [-0.9, 0.95], [-1.4, 0.7]].map(DVec2::from) {
        // The hole's corner 7 to the top's corner 3, here at `far`.
        let mut m = outline(DVec2::new(1., 1.), false, 0.);
        m.vertices[3] = DVec3::new(far.x, 1., far.y);
        m.vertices[1] = DVec3::new(-far.x, 1., -far.y);
        let tops: [Vec<u32>; 2] = [vec![5, 6, 7, 3, 2, 1], vec![7, 4, 5, 1, 0, 3]];
        for (f, vertices) in m.faces.iter_mut().zip(tops) {
            f.vertices = vertices;
        }
        m.validate().unwrap();
        for edges in [&outline_edges()[..], &outline_edges()[..4]] {
            for rows in [2, 4] {
                let mut settings = settings(rows, false, CornerPattern::Balanced);
                settings.width = 0.02;
                let out = bevel(&m, edges, &settings);
                let near = on_the_top_near(&out, DVec3::new(-0.3, 1., 0.3), 0.02);
                let way = (far - DVec2::new(-0.3, 0.3)).normalize();
                let want = way.to_array().map(|x| (x * 1e6).round() as i64);
                assert_eq!(near, [want], "to {far}, {rows} segments");
                assert_eq!(folded(&out), 0);
            }
        }
    }
}

/// The split edge ends at the round's point nearest to its direction, and
/// both polygons beside it keep a UV on every corner.
#[test]
fn the_split_edge_ends_on_the_round() {
    let far = DVec2::new(1., 0.95);
    let mut m = outline(far, true, 0.);
    let uv = |v: &u32| Some(DVec2::new(m.vertices[*v as usize].x, 0.5));
    let uvs = m.faces.iter().map(|f| f.vertices.iter().map(uv).collect());
    let uvs: Vec<Vec<Option<DVec2>>> = uvs.collect();
    m.uv_maps.insert("Texture".into(), uvs);
    let edges = outline_edges();
    let mut settings = settings(4, false, CornerPattern::Balanced);
    settings.width = 0.02;
    let out = bevel(&m, &edges, &settings);
    let at = |p: DVec3| {
        let found = out.vertices.iter().position(|q| q.distance(p) < 1e-9);
        found.unwrap_or_else(|| panic!("no point at {p}")) as u32
    };
    let (end, outer) = (
        at(DVec3::new(-0.28, 1., 0.32)),
        at(DVec3::new(1., 1., 0.95)),
    );
    let edge = (end.min(outer), end.max(outer));
    assert!(out.edges().contains(&edge));
    for uvs in out.uv_maps["Texture"].iter() {
        assert!(uvs.iter().all(Option::is_some));
    }
}

/// A die a few millimeters across bevels like one a thousand times larger.
#[test]
fn a_tiny_outline_bevels_the_same() {
    let large = outline(DVec2::new(1., 0.95), true, 0.);
    let mut tiny = large.clone();
    for p in tiny.vertices.iter_mut() {
        *p *= 0.001;
    }
    let mut at = settings(4, false, CornerPattern::Balanced);
    at.width = 0.002;
    let large = bevel(&large, &outline_edges(), &at);
    at.width *= 0.001;
    let tiny = bevel(&tiny, &outline_edges(), &at);
    assert_eq!(tiny.vertices.len(), large.vertices.len());
    for (t, l) in tiny.vertices.iter().zip(large.vertices.iter()) {
        assert!((*t * 1000.).distance(*l) < 1e-9, "{t} and {l}");
    }
    for (t, l) in tiny.faces.iter().zip(large.faces.iter()) {
        assert_eq!(t.vertices, l.vertices);
    }
}

/// A cube whose top is scaled by `top`, so its four walls lean.
fn leaning_box(top: f64) -> Mesh {
    let mut m = cube();
    for p in m.vertices.iter_mut().filter(|p| p.z > 0.) {
        p.x *= top;
        p.y *= top;
    }
    m
}

/// The measured numbers are rounded to five decimals.
const MEASURED_ROUNDING: f64 = 2e-5;

/// EBK-19, measured (corner-cases.json, "pyramid top, 4 edges"): on a corner
/// that isn't square, each strip's round turns about the point of its own
/// edge that lies the Inset from the corner.
#[test]
fn rounds_at_a_slanted_corner_are_the_measured_ones() {
    let tip = DVec3::new(0., 0.5, 0.);
    let rim = [(0.5, 0.5), (-0.5, 0.5), (-0.5, -0.5), (0.5, -0.5)];
    let mut points: Vec<DVec3> = rim.map(|(x, z)| DVec3::new(x, 0., z)).to_vec();
    points.push(tip);
    let mut polygons: Vec<Vec<u32>> = (0..4).map(|i| vec![(i + 1) % 4, i, 4]).collect();
    polygons.push(vec![0, 1, 2, 3]);
    let m = mesh_of(points, polygons);
    let out = bevel(
        &m,
        &edges_at(&m, tip),
        &settings(2, false, CornerPattern::Balanced),
    );
    for (x, z) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)] {
        let middle = DVec3::new(0.05774 * x, 0.41048, 0.05774 * z);
        let nearest = (out.vertices.iter())
            .map(|p| p.distance(middle))
            .fold(f64::MAX, f64::min);
        assert!(nearest < MEASURED_ROUNDING, "{middle} is {nearest} away");
    }
}

/// A wall leaning by a hair used to switch every corner to a pinched round
/// (the maintainer's bevel check, 2027-01-01).
#[test]
fn a_wall_leaning_a_little_changes_the_corner_a_little() {
    const LEAN: f64 = 1e-4;
    let bevelled = |top: f64| {
        let m = leaning_box(top);
        let edges = edges_at(&m, DVec3::new(top, top, 1.));
        bevel(&m, &edges, &settings(4, false, CornerPattern::Balanced))
    };
    let (upright, leaning) = (bevelled(1.), bevelled(1. - LEAN));
    assert_eq!(upright.vertices.len(), leaning.vertices.len());
    for (a, b) in upright.vertices.iter().zip(leaning.vertices.iter()) {
        assert!(a.distance(*b) < 4. * LEAN, "{a} jumped to {b}");
    }
}
