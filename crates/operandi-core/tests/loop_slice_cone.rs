//! Loop Slice on cones and triangle fans (spec loop-slice-cone-2026-12-22,
//! LSC-01..14, measured on the default 24-sided Cone). Settings: Count 1,
//! Position 50%, Slice Selected, Keep Quads and Slice N-gon off.
//!
//! 1. A one-segment cone's side edge cuts a closed loop round the tip
//!    (LSC-03), whichever way round the edge is stored (LSC-12).
//! 2. A three-segment cone's edge to the tip loops round the tip; the quad
//!    rows are untouched (LSC-03).
//! 3. A side edge in a quad row cuts the usual closed ring (LSC-04).
//! 4. A ring across two quads stops at the tip triangle and the base cap,
//!    which only gain a point (LSC-05).
//! 5. A one-segment cone's rim edge loops round its first point: three new
//!    points, the base cap loses a corner (LSC-06, LSC-13).
//! 6. A loop round a border point is open (LSC-11).
//! 7. Strips: triangle + quad + triangle loops round a point; triangle + two
//!    quads + triangle is a plain cut (LSC-10).
use glam::DVec3;
use operandi_core::*;

const SIDES: u32 = 24;
const EPS: f64 = 1e-9;

fn cone(segments: u32, bottom_cap: ConeCap) -> Mesh {
    cone_geometry(&ConeParameters {
        sides: SIDES,
        segments,
        bottom_cap,
        ..Default::default()
    })
    .unwrap()
}

fn slice(mesh: &Mesh, ring: (u32, u32)) -> slice::SliceResult {
    let o = LoopSlice {
        positions: vec![0.5],
        rings: vec![ring],
        ..Default::default()
    };
    slice::loop_slice_geometry(mesh, &o, &[]).unwrap()
}

fn mid(mesh: &Mesh, a: u32, b: u32) -> DVec3 {
    mesh.vertices[a as usize].lerp(mesh.vertices[b as usize], 0.5)
}

/// The new points (after the original ones).
fn added(before: &Mesh, after: &Mesh) -> Vec<DVec3> {
    after.vertices[before.vertices.len()..].to_vec()
}

fn has_point(points: &[DVec3], p: DVec3) -> bool {
    points.iter().any(|q| q.distance(p) < EPS)
}

fn sides_count(mesh: &Mesh, n: usize) -> usize {
    mesh.faces.iter().filter(|f| f.vertices.len() == n).count()
}

#[test]
fn one_segment_side_edge_loops_round_the_tip() {
    let base = cone(1, ConeCap::Single);
    let tip = SIDES;
    for ring in [(0, tip), (tip, 0)] {
        let (out, edges, _) = slice(&base, ring);
        assert_eq!((out.vertices.len(), out.faces.len()), (49, 49), "{ring:?}");
        assert_eq!(edges.len(), SIDES as usize);
        let new = added(&base, &out);
        assert!(new.iter().all(|p| p.y.abs() < EPS), "ring at y = 0");
        assert_eq!(sides_count(&out, SIDES as usize), 1, "base untouched");
        assert_eq!(sides_count(&out, 4), SIDES as usize);
    }
}

#[test]
fn three_segment_tip_edge_loops_round_the_tip() {
    let base = cone(3, ConeCap::Single);
    let (out, edges, _) = slice(&base, (2 * SIDES, 3 * SIDES));
    assert_eq!((out.vertices.len(), out.faces.len()), (97, 97));
    assert_eq!(edges.len(), SIDES as usize);
    assert!(added(&base, &out).iter().all(|p| (p.y - 0.5).abs() < EPS));
}

#[test]
fn quad_row_side_edge_cuts_a_ring() {
    let base = cone(3, ConeCap::Single);
    let (out, _, _) = slice(&base, (0, SIDES));
    assert_eq!((out.vertices.len(), out.faces.len()), (97, 97));
}

#[test]
fn ring_across_two_quads_stops_at_tip_and_cap() {
    let base = cone(3, ConeCap::Single);
    for ring in [(2 * SIDES, 2 * SIDES + 1), (0, 1)] {
        let (out, edges, _) = slice(&base, ring);
        assert_eq!((out.vertices.len(), out.faces.len()), (76, 75), "{ring:?}");
        assert_eq!(edges.len(), 2);
        assert_eq!(
            sides_count(&out, SIDES as usize + 1),
            1,
            "cap gains a point"
        );
    }
}

#[test]
fn one_segment_rim_edge_loops_round_its_first_point() {
    let base = cone(1, ConeCap::Single);
    let (out, edges, _) = slice(&base, (0, 1));
    assert_eq!((out.vertices.len(), out.faces.len()), (28, 28));
    assert_eq!(edges.len(), 3);
    let new = added(&base, &out);
    for p in [
        mid(&base, 0, 1),
        mid(&base, 0, SIDES - 1),
        mid(&base, 0, SIDES),
    ] {
        assert!(has_point(&new, p), "corner of point 0 cut at {p}");
    }
    assert_eq!(
        sides_count(&out, SIDES as usize + 1),
        1,
        "cap keeps the rest"
    );
}

#[test]
fn border_point_loop_is_open() {
    let base = cone(1, ConeCap::None);
    let (out, edges, _) = slice(&base, (0, 1));
    assert_eq!(out.vertices.len(), base.vertices.len() + 3);
    assert_eq!(out.faces.len(), base.faces.len() + 2);
    assert_eq!(edges.len(), 2, "open: two triangles cut");
}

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

/// A strip along X, 1 m tall: a triangle at each end and `quads` quads
/// between. Bottom points 0..=quads, top points quads+1..=2*quads+1, the
/// end tips after them.
fn strip(quads: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for y in [0., 1.] {
        for i in 0..=quads {
            mesh.vertices.push(DVec3::new(f64::from(i), y, 0.));
        }
    }
    let top = quads + 1;
    mesh.vertices.push(DVec3::new(-1., 0.5, 0.));
    mesh.vertices
        .push(DVec3::new(f64::from(quads) + 1., 0.5, 0.));
    let (left, right) = (2 * top, 2 * top + 1);
    mesh.faces.push(face(vec![left, 0, top]));
    for i in 0..quads {
        mesh.faces.push(face(vec![i, i + 1, top + i + 1, top + i]));
    }
    mesh.faces.push(face(vec![quads, right, top + quads]));
    mesh
}

#[test]
fn strip_with_one_quad_loops_round_a_point() {
    let base = strip(1);
    // The left triangle's side shared with the quad: the walk crosses one
    // quad and meets the right triangle, so it loops round point 0 (a tie,
    // its first point). Point 0 is on the border: an open loop through the
    // triangle and the quad there.
    let (out, edges, _) = slice(&base, (0, 2));
    assert_eq!(out.vertices.len(), base.vertices.len() + 3);
    assert_eq!(out.faces.len(), base.faces.len() + 2);
    assert_eq!(edges.len(), 2);
    let new = added(&base, &out);
    for p in [mid(&base, 0, 1), mid(&base, 0, 2), mid(&base, 0, 4)] {
        assert!(has_point(&new, p), "corner of point 0 cut at {p}");
    }
}

#[test]
fn strip_with_two_quads_cuts_a_plain_ring() {
    let base = strip(2);
    // Across both quads; the end triangles only gain points.
    let (out, edges, _) = slice(&base, (0, 3));
    assert_eq!(out.vertices.len(), base.vertices.len() + 3);
    assert_eq!(out.faces.len(), base.faces.len() + 2);
    assert_eq!(edges.len(), 2);
    assert!(added(&base, &out).iter().all(|p| (p.y - 0.5).abs() < EPS));
}

/// Loop Slice with `faces` selected (Polygon mode), its ring started from
/// the first polygon's first side as the tool does.
fn slice_selected(mesh: &Mesh, faces: &[u32], selected_only: bool) -> slice::SliceResult {
    let f = &mesh.faces[faces[0] as usize].vertices;
    let o = LoopSlice {
        positions: vec![0.5],
        rings: vec![(f[0].min(f[1]), f[0].max(f[1]))],
        slice_selected: selected_only,
        ..Default::default()
    };
    slice::loop_slice_geometry(mesh, &o, faces).unwrap()
}

/// LSC-D2 (Jason 2026-12-22, departure from the measured LSC-27): selected
/// side triangles are cut straight across, a triangle above and a quad
/// below; the unselected neighbours take the end points. Same with Slice
/// Selected on or off.
#[test]
fn selected_tip_triangles_are_cut_straight_across() {
    let base = cone(1, ConeCap::Single);
    let tip = SIDES;
    for selected_only in [false, true] {
        let (out, _, _) = slice_selected(&base, &[12, 11], selected_only);
        assert_eq!((out.vertices.len(), out.faces.len()), (28, 27));
        let new = added(&base, &out);
        for p in [
            mid(&base, 11, tip),
            mid(&base, 12, tip),
            mid(&base, 13, tip),
        ] {
            assert!(has_point(&new, p), "point at {p}");
        }
        assert!(new.iter().all(|p| p.y.abs() < EPS), "level cut");
    }
}

/// LSC-D2: one triangle, runs of three and four, the whole fan, and the
/// cap selected too (left uncut).
#[test]
fn tip_triangle_selections_cut_level() {
    let base = cone(1, ConeCap::Single);
    for (faces, points, polys) in [
        (vec![12], 27, 26),
        (vec![10, 11, 12], 29, 28),
        (vec![9, 10, 11, 12], 30, 29),
        (vec![3, 12], 29, 27),
        ((0..SIDES).collect(), 49, 49),
        ((0..=SIDES).collect(), 49, 49),
        (vec![SIDES, 12, 11], 28, 27),
    ] {
        let (out, _, _) = slice_selected(&base, &faces, false);
        assert_eq!(
            (out.vertices.len(), out.faces.len()),
            (points, polys),
            "{faces:?}"
        );
        assert!(
            added(&base, &out).iter().all(|p| p.y.abs() < EPS),
            "{faces:?}"
        );
        assert_eq!(sides_count(&out, SIDES as usize + 2), 0, "cap uncut");
    }
}

/// LSC-D2 with Count 2: two rows of quads, the triangles stay at the tip.
#[test]
fn two_loops_make_two_rows_of_quads() {
    let base = cone(1, ConeCap::Single);
    let o = LoopSlice {
        positions: vec![1. / 3., 2. / 3.],
        rings: vec![(11, 12)],
        ..Default::default()
    };
    let (out, _, _) =
        slice::loop_slice_geometry(&base, &o, &(0..SIDES).collect::<Vec<_>>()).unwrap();
    assert_eq!(out.vertices.len(), 25 + 2 * SIDES as usize);
    assert_eq!(sides_count(&out, 3), SIDES as usize, "one row of triangles");
    assert_eq!(
        sides_count(&out, 4),
        2 * SIDES as usize,
        "two rows of quads"
    );
}

/// LSC-28: the cap alone is cut from the middle of its side 0 (points 0-23)
/// to the middle of side 12 (12-11): two 14-gons.
#[test]
fn cap_alone_is_cut_across_its_own_list() {
    let base = cone(1, ConeCap::Single);
    let cap = SIDES;
    for selected_only in [false, true] {
        let (out, _, _) = slice_selected(&base, &[cap], selected_only);
        assert_eq!((out.vertices.len(), out.faces.len()), (27, 26));
        let new = added(&base, &out);
        assert!(has_point(&new, mid(&base, 0, 23)));
        assert!(has_point(&new, mid(&base, 11, 12)));
        assert_eq!(sides_count(&out, 14), 2);
    }
}

/// LSC-D1 (Jason 2026-12-22): on a tie, a click stores the nearer end first
/// and the loop goes round it; elsewhere the lower point goes first.
#[test]
fn a_click_picks_the_nearer_end_on_a_tie() {
    let base = cone(1, ConeCap::Single);
    assert_eq!(point_loop::picked_ring(&base, 0, 1, true, false), (0, 1));
    assert_eq!(point_loop::picked_ring(&base, 0, 1, false, false), (1, 0));
    let (out, _, _) = slice(&base, (1, 0));
    let new = added(&base, &out);
    for p in [mid(&base, 1, 0), mid(&base, 1, 2), mid(&base, 1, SIDES)] {
        assert!(has_point(&new, p), "corner of point 1 cut at {p}");
    }
    // Not a tie (the tip has more edges): stored as usual.
    assert_eq!(
        point_loop::picked_ring(&base, SIDES, 0, true, false),
        (0, SIDES)
    );
    // A plain ring: stored as usual.
    let tall = cone(3, ConeCap::Single);
    assert_eq!(
        point_loop::picked_ring(&tall, SIDES, 0, true, false),
        (0, SIDES)
    );
}
