//! Edge Bevel of one wall edge of a box whose top was bevelled into a
//! sloped cap (Jason's report, 2026-12-02; reference EBS-01..06). The
//! cap's slope corner edge runs up from the strip's end and misses its end
//! profile. The old point used to be kept, and a flat polygon facing down
//! closed the gap under the cap (a dark notch). Now the strip ends flat at
//! the rim, a new point sits the Inset up the slope corner edge, the old
//! point goes, and one triangle closes the gap.
//!
//! That end is only Round's at one segment in Inset mode (EBS-07). More
//! segments and Width mode keep the old point and close the end with one
//! flat polygon at the rim (EBS-08/09); Square and Sharp keep it and add
//! no end polygon (EBS-10).
use glam::DVec3;
use operandi_core::*;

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

/// A 1 m cube centred on the origin (Y up) whose top was Polygon Bevelled
/// by each (inset, shift) in turn. Points come in rings of four, bottom
/// first; ring 1 is the old top rim.
fn capped_box(bevels: &[(f64, f64)]) -> Mesh {
    let mut m = Mesh::default();
    let mut ring = |h: f64, y: f64| {
        for (x, z) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
            m.vertices.push(DVec3::new(x, y, z));
        }
    };
    ring(0.5, -0.5);
    ring(0.5, 0.5);
    let (mut h, mut y) = (0.5, 0.5);
    for &(inset, shift) in bevels {
        (h, y) = (h - inset, y + shift);
        ring(h, y);
    }
    let top = 4 * (bevels.len() as u32 + 1);
    // Rings run counterclockwise seen from below, so walls are (i, j, up).
    let mut faces = vec![
        polygon(vec![0, 1, 2, 3]),
        polygon(vec![top + 3, top + 2, top + 1, top]),
    ];
    for r in 0..=bevels.len() as u32 {
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push(polygon(vec![
                4 * r + j,
                4 * r + i,
                4 * r + 4 + i,
                4 * r + 4 + j,
            ]));
        }
    }
    m.faces = faces.into();
    m.validate().unwrap();
    m
}

/// The wall edge from (0.5, -0.5, 0.5) up to the rim corner R.
const EDGE: (u32, u32) = (2, 6);
const R: DVec3 = DVec3::new(0.5, 0.5, 0.5);

fn settings(width: f64, rows: u32, shape: EdgeBevelShape) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            shape,
            ..Default::default()
        },
    }
}

fn bevel(m: &Mesh, width: f64, rows: u32) -> Mesh {
    let r = edge_bevel_with(
        m,
        &[EDGE],
        &settings(width, rows, EdgeBevelShape::Round),
        None,
    )
    .unwrap();
    r.mesh.validate().unwrap();
    assert_closed(&r.mesh);
    r.mesh
}

fn has(m: &Mesh, q: DVec3) -> Option<u32> {
    m.vertices
        .iter()
        .position(|p| p.distance(q) < 1e-4)
        .map(|i| i as u32)
}

fn polygon_points(m: &Mesh, f: &Face) -> Vec<DVec3> {
    f.vertices.iter().map(|&i| m.vertices[i as usize]).collect()
}

/// Every edge is shared by exactly two polygons, once each way: the solid
/// is closed, with no gap and no folded-over sliver.
fn assert_closed(m: &Mesh) {
    let mut uses = std::collections::BTreeMap::new();
    for f in m.faces.iter() {
        let n = f.vertices.len();
        for i in 0..n {
            *uses
                .entry((f.vertices[i], f.vertices[(i + 1) % n]))
                .or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &uses {
        assert_eq!(n, 1, "edge {a}-{b} used {n} times one way");
        assert!(uses.contains_key(&(b, a)), "edge {a}-{b} is open");
    }
}

/// The new point on the slope corner edge, `inset` up it from R toward the
/// cap corner `c`.
fn slope_point(c: DVec3, inset: f64) -> DVec3 {
    R + (c - R).normalize() * inset
}

#[test]
fn the_reference_capped_cube() {
    let before = capped_box(&[(0.2, 0.2)]);
    let m = bevel(&before, 0.1, 1);
    // EBS-06: 12 → 15 points, 10 → 12 polygons.
    assert_eq!((m.vertices.len(), m.faces.len()), (15, 12));
    let mut sizes: Vec<usize> = m.faces.iter().map(|f| f.vertices.len()).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [3, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5]);
    // EBS-02: R is gone; P is the Inset up the slope corner edge.
    assert_eq!(has(&m, R), None, "the old rim corner goes");
    let p = slope_point(DVec3::new(0.3, 0.7, 0.3), 0.1);
    assert!(p.distance(DVec3::new(0.4423, 0.5577, 0.4423)) < 1e-4);
    let pi = has(&m, p).expect("P on the slope corner edge");
    // EBS-01: the strip is a quad ending flat at the rim.
    let strip = [
        DVec3::new(0.5, -0.5, 0.4),
        DVec3::new(0.4, -0.5, 0.5),
        DVec3::new(0.5, 0.5, 0.4),
        DVec3::new(0.4, 0.5, 0.5),
    ];
    assert!(m.faces.iter().any(|f| {
        let q = polygon_points(&m, f);
        q.len() == 4
            && strip
                .iter()
                .all(|s| q.iter().any(|x| x.distance(*s) < 1e-9))
    }));
    // EBS-03: one triangle, the strip's top and P.
    let tri: Vec<_> = m.faces.iter().filter(|f| f.vertices.len() == 3).collect();
    assert_eq!(tri.len(), 1);
    let t = polygon_points(&m, tri[0]);
    for q in [strip[2], strip[3], p] {
        assert!(t.iter().any(|x| x.distance(q) < 1e-9), "{t:?}");
    }
    // EBS-04: the two slope faces at R each take P and become 5-sided;
    // the top cap is untouched.
    let fives_with_p = m
        .faces
        .iter()
        .filter(|f| f.vertices.len() == 5 && f.vertices.contains(&pi))
        .count();
    assert_eq!(fives_with_p, 2);
    // EBS-05: the bottom is 5-sided, no triangle there.
    assert!(
        m.faces.iter().any(|f| {
            f.vertices.len() == 5 && polygon_points(&m, f).iter().all(|q| q.y == -0.5)
        })
    );
}

/// EBS-02 with other widths and a steeper cap: always the Inset along the
/// slope corner edge.
#[test]
fn the_slope_point_is_the_inset_up_the_slope_edge() {
    for (cap, width) in [((0.2, 0.2), 0.05), ((0.2, 0.2), 0.3), ((0.1, 0.5), 0.1)] {
        let before = capped_box(&[cap]);
        let m = bevel(&before, width, 1);
        let c = DVec3::new(0.5 - cap.0, 0.5 + cap.1, 0.5 - cap.0);
        assert!(has(&m, slope_point(c, width)).is_some(), "{cap:?} {width}");
        assert_eq!(has(&m, R), None, "{cap:?} {width}");
        assert_eq!(m.faces.len(), before.faces.len() + 2, "{cap:?} {width}");
    }
}

/// Jason's own scene (the top bevelled twice) at one Round segment: the
/// same sliding end, closed with no fold.
#[test]
fn a_twice_bevelled_cap_slides_too() {
    let before = capped_box(&[(0.1, 0.2), (0.1, 0.1)]);
    let m = bevel(&before, 0.1, 1);
    assert_eq!(has(&m, R), None);
    assert_eq!(m.faces.len(), before.faces.len() + 2);
}

fn bevel_with(m: &Mesh, settings: &EdgeBevelSettings) -> Mesh {
    let r = edge_bevel_with(m, &[EDGE], settings, None).unwrap();
    r.mesh.validate().unwrap();
    assert_closed(&r.mesh);
    r.mesh
}

/// The polygons that use point `v`, by size.
fn sizes_at(m: &Mesh, v: u32) -> Vec<usize> {
    let mut sizes: Vec<usize> = m
        .faces
        .iter()
        .filter(|f| f.vertices.contains(&v))
        .map(|f| f.vertices.len())
        .collect();
    sizes.sort_unstable();
    sizes
}

/// EBS-08: Round with more segments keeps R. The rows end on the rim and
/// one flat polygon at rim height (the rows' ends plus R, Segments + 2
/// sides) closes the end; the two slope faces keep R and gain the strip's
/// end point. No point sits on the slope edge (the reference's stray one,
/// EBS-11, is left out on purpose).
#[test]
fn more_round_segments_keep_the_corner_under_one_flat_end() {
    let before = capped_box(&[(0.2, 0.2)]);
    // Segments 2, 4, 6 are the reference's Levels 1, 2, 3: its counts less
    // the stray point.
    for (rows, points, polygons) in [(2, 17, 13), (4, 21, 15), (6, 25, 17)] {
        let m = bevel(&before, 0.1, rows);
        assert_eq!(
            (m.vertices.len(), m.faces.len()),
            (points, polygons),
            "rows {rows}"
        );
        let r = has(&m, R).expect("R is kept");
        let end: Vec<&Face> = m
            .faces
            .iter()
            .filter(|f| {
                polygon_points(&m, f)
                    .iter()
                    .all(|q| (q.y - 0.5).abs() < 1e-9)
            })
            .collect();
        assert_eq!(end.len(), 1, "rows {rows}: one flat end polygon");
        assert_eq!(end[0].vertices.len(), rows as usize + 2, "rows {rows}");
        assert!(end[0].vertices.contains(&r));
        // R: the end polygon and the two 5-sided slope faces.
        let mut around = vec![5, 5, rows as usize + 2];
        around.sort_unstable();
        assert_eq!(sizes_at(&m, r), around, "rows {rows}");
        assert!(m.faces.iter().all(|f| f.vertices.len() != 3), "no triangle");
        let slope = slope_point(DVec3::new(0.3, 0.7, 0.3), 0.1);
        assert_eq!(has(&m, slope), None, "no point on the slope edge");
    }
    // The middle row of two segments lies on the circle about (0.4, 0.4).
    let m = bevel(&before, 0.1, 2);
    assert!(has(&m, DVec3::new(0.470711, 0.5, 0.470711)).is_some());
    // The twice-bevelled cap closes the same way.
    let twice = capped_box(&[(0.1, 0.2), (0.1, 0.1)]);
    assert!(has(&bevel(&twice, 0.1, 3), R).is_some());
}

/// EBS-09: Width mode ends as EBS-08 does. Width 0.1 on a square corner
/// moves each side 0.1 x sqrt 2.
#[test]
fn width_mode_keeps_the_corner() {
    let before = capped_box(&[(0.2, 0.2)]);
    let mut s = settings(0.1, 2, EdgeBevelShape::Round);
    s.options.mode = EdgeBevelMode::Width;
    let m = bevel_with(&before, &s);
    assert_eq!((m.vertices.len(), m.faces.len()), (17, 13));
    let r = has(&m, R).expect("R is kept");
    assert_eq!(sizes_at(&m, r), [4, 5, 5]);
    let side = 0.1 * std::f64::consts::SQRT_2;
    assert!(has(&m, DVec3::new(0.5, 0.5, 0.5 - side)).is_some());
    assert!(has(&m, DVec3::new(0.5 - side, 0.5, 0.5)).is_some());
    assert!(has(&m, DVec3::new(0.458579, 0.5, 0.458579)).is_some());
}

/// EBS-10: Square and Sharp keep R and add no end polygon. The strip is
/// two quads meeting along the original edge, ending on R, and the two
/// slope faces become 5-sided. Welded at every segment count (EBS-12: the
/// reference's open seam at Level 2 is not copied).
#[test]
fn square_and_sharp_end_on_the_corner_with_no_end_polygon() {
    let before = capped_box(&[(0.2, 0.2)]);
    for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
        for rows in [1, 2, 4] {
            let m = bevel_with(&before, &settings(0.1, rows, shape));
            assert_eq!(
                (m.vertices.len(), m.faces.len()),
                (16, 12),
                "{shape:?} rows {rows}"
            );
            let r = has(&m, R).expect("R is kept");
            // Two strip quads and the two slope faces; nothing else.
            assert_eq!(sizes_at(&m, r), [4, 4, 5, 5], "{shape:?} rows {rows}");
            // One point at R: the strip and the slopes share it.
            let at_r = m.vertices.iter().filter(|p| p.distance(R) < 1e-9).count();
            assert_eq!(at_r, 1, "{shape:?} rows {rows}");
            // The original edge is still there, between the strip quads;
            // at its foot the bottom polygon takes all three end points.
            let foot = has(&m, DVec3::new(0.5, -0.5, 0.5)).expect("the edge's foot");
            assert_eq!(sizes_at(&m, foot), [4, 4, 6], "{shape:?} rows {rows}");
        }
    }
}
