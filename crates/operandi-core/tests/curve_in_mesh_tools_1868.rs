//! #1868 part 2: what Spike, the vertex tools, Sketch Extrude and Tear do
//! with a curve in the mesh (spec `curve-in-mesh-1868` v2, CM-06..CM-12).
//! Fixture: a closed unit cube centred at (0, 0.5, 0) and an open 4-point
//! curve at (2,0,0), (2.3,0.5,0), (2.6,0.5,0), (3,1,0). In the "shared"
//! fixture the curve's first point is the cube's top corner (0.5, 1, 0.5).
use glam::DVec3;
use operandi_core::*;

const EPS: f64 = 1e-5;
const CURVE: [DVec3; 4] = [
    DVec3::new(2., 0., 0.),
    DVec3::new(2.3, 0.5, 0.),
    DVec3::new(2.6, 0.5, 0.),
    DVec3::new(3., 1., 0.),
];
const SHARED_CORNER: DVec3 = DVec3::new(0.5, 1., 0.5);

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::new(0., 0.5, 0.), DVec3::ONE, 0).unwrap()
}

fn point_at(mesh: &Mesh, p: DVec3) -> u32 {
    mesh.vertices
        .iter()
        .position(|q| q.distance(p) < EPS)
        .unwrap_or_else(|| panic!("no point at {p}")) as u32
}

/// The fixture; returns the mesh and the curve's polygon number.
fn fixture(shared: bool) -> (Mesh, u32) {
    let mut mesh = cube();
    let faces = mesh.faces.len();
    let mut ids = Vec::new();
    for (i, p) in CURVE.iter().enumerate() {
        if shared && i == 0 {
            ids.push(point_at(&mesh, SHARED_CORNER));
            continue;
        }
        ids.push(mesh.vertices.len() as u32);
        mesh.vertices.push(*p);
    }
    let mut curve = mesh.faces[0].clone();
    curve.vertices = ids;
    mesh.attributes.representations = vec![PolygonRepresentation::Face; faces];
    mesh.attributes
        .representations
        .push(PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Curve {
                start_control: false,
                end_control: false,
            },
        });
    mesh.faces.push(curve);
    mesh.validate().unwrap();
    (mesh, faces as u32)
}

/// Every curve's points, as positions.
fn curves(mesh: &Mesh) -> Vec<Vec<DVec3>> {
    (0..mesh.faces.len())
        .filter(|&f| mesh.is_polyline(f))
        .map(|f| {
            mesh.faces[f]
                .vertices
                .iter()
                .map(|&v| mesh.vertices[v as usize])
                .collect()
        })
        .collect()
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < EPS
}

#[test]
fn spike_turns_a_selected_curve_into_three_point_curves_cm06() {
    let (mesh, curve) = fixture(false);
    let r = spike::spike_geometry(&mesh, &[curve], 0.5).unwrap();
    let centre = DVec3::new(2.475, 0.5, 0.);
    let pieces = curves(&r.mesh);
    // One piece per rim segment, the last joining the end back to the start.
    assert_eq!(pieces.len(), 4);
    for (i, piece) in pieces.iter().enumerate() {
        assert!(close(piece[0], CURVE[i]));
        assert!(close(piece[1], CURVE[(i + 1) % 4]));
        assert!(close(piece[2], centre), "{} vs {centre}", piece[2]);
    }
    for &f in &r.descendants[curve as usize] {
        assert_eq!(
            r.mesh.attributes.representations[f as usize],
            mesh.attributes.representations[curve as usize]
        );
    }
    // The cube is untouched.
    assert_eq!(r.mesh.surface_faces().len(), 6);
}

#[test]
fn spike_with_nothing_selected_spikes_faces_and_curve_cm06() {
    let (mesh, _) = fixture(false);
    let r = spike::spike_geometry(&mesh, &[], 0.5).unwrap();
    assert_eq!(r.mesh.surface_faces().len(), 24);
    assert_eq!(curves(&r.mesh).len(), 4);
}

#[test]
fn vertex_bevel_cuts_an_inner_curve_point_cm08() {
    let (mesh, _) = fixture(false);
    let inner = point_at(&mesh, CURVE[1]);
    let (out, selected) = vertex_bevel_geometry(&mesh, &[inner], 0.1).unwrap();
    let c = &curves(&out)[0];
    assert_eq!(c.len(), 5);
    assert!(close(c[0], CURVE[0]));
    assert!(close(c[1], DVec3::new(2.248550, 0.414251, 0.)), "{}", c[1]);
    assert!(close(c[2], DVec3::new(2.4, 0.5, 0.)), "{}", c[2]);
    assert!(close(c[3], CURVE[2]));
    // The old point goes; the two cuts are selected.
    assert!(!out.vertices.iter().any(|&p| close(p, CURVE[1])));
    assert_eq!(selected.len(), 2);
    assert_eq!(out.vertices.len(), mesh.vertices.len() + 1);
    assert_eq!(out.surface_faces().len(), 6);
}

#[test]
fn vertex_bevel_leaves_a_curve_end_alone_cm08() {
    let (mesh, _) = fixture(false);
    let end = point_at(&mesh, CURVE[3]);
    let (out, selected) = vertex_bevel_geometry(&mesh, &[end], 0.1).unwrap();
    assert_eq!(curves(&out), curves(&mesh));
    assert_eq!(out.vertices, mesh.vertices);
    // CM-18: the end point stays selected.
    assert_eq!(selected, vec![end]);
}

#[test]
fn vertex_bevel_with_everything_cuts_every_inner_curve_point_cm08() {
    let (mesh, _) = fixture(false);
    let all: Vec<u32> = (0..mesh.vertices.len() as u32).collect();
    let (out, _) = vertex_bevel_geometry(&mesh, &all, 0.1).unwrap();
    let c = &curves(&out)[0];
    assert_eq!(c.len(), 6);
    assert!(close(c[0], CURVE[0]) && close(c[5], CURVE[3]));
    // CM-18: with nothing selected, only new points are selected after,
    // not the curve's ends.
    let (out, selected) =
        vertex_commands::vertex_bevel_selecting(&mesh, &all, 0.1, 0, None, false).unwrap();
    assert!(
        selected
            .iter()
            .all(|&v| !close(out.vertices[v as usize], CURVE[0])
                && !close(out.vertices[v as usize], CURVE[3]))
    );
    assert_eq!(selected.len(), 8 * 3 + 2 * 2);
}

#[test]
fn vertex_bevel_on_a_shared_point_keeps_it_on_the_curve_cm09() {
    let (mesh, _) = fixture(true);
    let corner = point_at(&mesh, SHARED_CORNER);
    let (out, selected) = vertex_bevel_geometry(&mesh, &[corner], 0.1).unwrap();
    // The curve keeps the original point, still in place.
    assert_eq!(curves(&out), curves(&mesh));
    // The corner is cut: three points 0.1 along the cube's edges, and a
    // cap. The new points and the corner, still on the curve, are selected
    // (CM-18).
    assert_eq!(selected.len(), 4);
    assert!(selected.contains(&point_at(&out, SHARED_CORNER)));
    for &v in selected
        .iter()
        .filter(|&&v| !close(out.vertices[v as usize], SHARED_CORNER))
    {
        assert!((out.vertices[v as usize].distance(SHARED_CORNER) - 0.1).abs() < EPS);
    }
    assert_eq!(out.surface_faces().len(), 7);
    // The corner point is now used only by the curve.
    let users = (0..out.faces.len())
        .filter(|&f| {
            out.faces[f]
                .vertices
                .iter()
                .any(|&v| close(out.vertices[v as usize], SHARED_CORNER))
        })
        .collect::<Vec<_>>();
    assert_eq!(users.len(), 1);
    assert!(out.is_polyline(users[0]));
}

#[test]
fn vertex_extrude_on_a_shared_point_leaves_the_curve_cm10() {
    let (mesh, _) = fixture(true);
    let corner = point_at(&mesh, SHARED_CORNER);
    let (plain, _) =
        vertex_extrude_geometry(&cube(), &[point_at(&cube(), SHARED_CORNER)], 0.2, 0.1).unwrap();
    let (out, tips) = vertex_extrude_geometry(&mesh, &[corner], 0.2, 0.1).unwrap();
    // The curve stays on the original point, in place, with all 4 points.
    assert_eq!(curves(&out), curves(&mesh));
    // The faces extrude as if the curve weren't there.
    assert_eq!(out.surface_faces().len(), plain.faces.len());
    assert_eq!(out.surface_faces().len(), 9);
    let tip = out.vertices[tips[0] as usize];
    let plain_tip = plain.vertices.iter().find(|p| close(**p, tip));
    assert!(
        plain_tip.is_some(),
        "tip {tip} not where it is without a curve"
    );
}

#[test]
fn vertex_extrude_ignores_curve_points_cm10() {
    let (mesh, _) = fixture(false);
    let inner = point_at(&mesh, CURVE[1]);
    let end = point_at(&mesh, CURVE[0]);
    let (out, selected) = vertex_extrude_geometry(&mesh, &[inner, end], 0.2, 0.1).unwrap();
    assert_eq!(out, mesh);
    assert_eq!(selected, vec![inner, end]);
    // With everything, the cube's points extrude and the curve stays.
    let all: Vec<u32> = (0..mesh.vertices.len() as u32).collect();
    let (out, _) = vertex_extrude_geometry(&mesh, &all, 0.2, 0.1).unwrap();
    assert_eq!(curves(&out), curves(&mesh));
}

#[test]
fn sketch_extrude_skips_a_selected_curve_cm11() {
    let (mesh, curve) = fixture(true);
    let top = (0..6u32)
        .find(|&f| mesh.normal(f as usize).y > 0.9)
        .unwrap();
    let path = [
        DVec3::new(0., 1., 0.),
        DVec3::new(0., 1.5, 0.3),
        DVec3::new(0., 2., 0.8),
    ];
    let (alone, alone_caps) = sketch_extrude_geometry(&mesh, &[top], &path).unwrap();
    let (both, both_caps) = sketch_extrude_geometry(&mesh, &[top, curve], &path).unwrap();
    assert_eq!(both, alone);
    assert_eq!(both_caps, [alone_caps, vec![curve]].concat());
    // The curve is unchanged and still on the original corner.
    assert!(both.is_polyline(curve as usize));
    assert_eq!(curves(&both), curves(&mesh));
}

#[test]
fn tear_gives_a_selected_curve_its_own_point_cm12() {
    let (mesh, curve) = fixture(true);
    let corner = point_at(&mesh, SHARED_CORNER);
    let (out, torn) =
        vertex_tear_geometry(&mesh, &[corner], &[curve], DVec3::ZERO + DVec3::X * 1e-9).unwrap();
    assert_eq!(torn.len(), 1);
    // The curve takes the new point; the cube keeps the original one.
    assert_eq!(out.faces[curve as usize].vertices[0], torn[0]);
    assert!(
        (0..6).all(|f| !out.faces[f].vertices.contains(&torn[0])),
        "the cube must keep the original corner"
    );
    assert!(
        (0..6)
            .filter(|&f| out.faces[f].vertices.contains(&corner))
            .count()
            == 3
    );
}

#[test]
fn tear_on_the_top_face_leaves_the_curve_with_the_sides_cm12() {
    let (mesh, curve) = fixture(true);
    let corner = point_at(&mesh, SHARED_CORNER);
    let top = (0..6u32)
        .find(|&f| mesh.normal(f as usize).y > 0.9)
        .unwrap();
    let (out, torn) = vertex_tear_geometry(&mesh, &[corner], &[top], DVec3::X * 1e-9).unwrap();
    assert!(out.faces[top as usize].vertices.contains(&torn[0]));
    assert_eq!(out.faces[curve as usize].vertices[0], corner);
}

#[test]
fn vertex_bevel_longer_than_a_curve_segment_stops_on_the_neighbour_cm20() {
    let (mesh, _) = fixture(false);
    let inner = point_at(&mesh, CURVE[1]);
    let (out, selected) = vertex_bevel_geometry(&mesh, &[inner], 0.4).unwrap();
    let c = &curves(&out)[0];
    // Spec gives three decimals.
    assert!(
        c[1].distance(DVec3::new(2.094, 0.157, 0.)) < 1e-3,
        "{}",
        c[1]
    );
    assert!(close(c[2], CURVE[2]));
    // A separate point on top of the neighbour, not merged.
    let f = &out.faces[out.faces.len() - 1].vertices;
    assert_ne!(f[2], f[3]);
    assert_eq!(selected.len(), 2);
}

#[test]
fn vertex_bevel_on_a_shared_inner_curve_point_cuts_both_cm21() {
    // Curve (1.5, 1, 1.5) -> cube corner (0.5, 1, 0.5) -> (1.5, 1.5, 0).
    let (mut mesh, curve) = fixture(true);
    let corner = point_at(&mesh, SHARED_CORNER);
    let a = mesh.faces[curve as usize].vertices[1];
    let b = mesh.faces[curve as usize].vertices[2];
    mesh.vertices[a as usize] = DVec3::new(1.5, 1., 1.5);
    mesh.vertices[b as usize] = DVec3::new(1.5, 1.5, 0.);
    mesh.faces[curve as usize].vertices = vec![a, corner, b];
    let (out, selected) = vertex_bevel_geometry(&mesh, &[corner], 0.1).unwrap();
    // The corner point is gone; five new points are selected.
    assert!(!out.vertices.iter().any(|&p| close(p, SHARED_CORNER)));
    assert_eq!(selected.len(), 5);
    // The curve gets two new points 0.1 along its segments.
    let c = &curves(&out)[0];
    assert_eq!(c.len(), 4);
    assert!((c[1].distance(SHARED_CORNER) - 0.1).abs() < EPS);
    assert!((c[2].distance(SHARED_CORNER) - 0.1).abs() < EPS);
    // The cube's corner is capped by a face (Jason's call on CM-09/21, 2026-12-21).
    assert_eq!(out.surface_faces().len(), 7);
}

#[test]
fn vertex_bevel_refuses_a_closed_curve_point_cm_q8() {
    let (mut closed, curve) = fixture(false);
    let inner = point_at(&closed, CURVE[1]);
    closed.attributes.representations[curve as usize] = PolygonRepresentation::Polyline {
        closed: true,
        curve: CurveKind::Curve {
            start_control: false,
            end_control: false,
        },
    };
    assert!(vertex_bevel_geometry(&closed, &[inner], 0.1).is_err());
}

#[test]
fn vertex_extrude_selection_with_a_cube_corner_and_a_curve_point_cm19() {
    let (mesh, _) = fixture(false);
    let corner = point_at(&mesh, SHARED_CORNER);
    let inner = point_at(&mesh, CURVE[1]);
    let (out, selected) = vertex_extrude_geometry(&mesh, &[corner, inner], 0.2, 0.1).unwrap();
    // The corner's tip and the unchanged curve point.
    assert_eq!(selected.len(), 2);
    assert!(
        selected
            .iter()
            .any(|&v| close(out.vertices[v as usize], CURVE[1]))
    );
    assert_eq!(curves(&out), curves(&mesh));
}
