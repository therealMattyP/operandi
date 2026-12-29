//! #1868 part 3: Extrude sweeps a curve into a strip (CM-05, CM-13) and
//! Bridge joins a curve to a face (CM-07, CM-14, CM-15). Where the extra
//! Extrude samples go and which corner each Bridge point joins are our own
//! rule (Jason, 2026-12-24; CM-Q5, CM-Q6), so those tests check our rule.
use glam::DVec3;
use operandi_core::curve_tool_samples::{BRIDGE_STEPS, bridge_samples, extrude_samples};
use operandi_core::*;

const EPS: f64 = 1e-6;
const SMOOTH: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};
/// The spec's 4-point fixture curve.
const CURVE: [DVec3; 4] = [
    DVec3::new(2., 0., 0.),
    DVec3::new(2.3, 0.5, 0.),
    DVec3::new(2.6, 0.5, 0.),
    DVec3::new(3., 1., 0.),
];

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// `mesh` with an open curve through `points` added last; returns its index.
fn add_curve(mesh: &mut Mesh, points: &[DVec3], kind: CurveKind) -> u32 {
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(points);
    if mesh.attributes.representations.is_empty() {
        mesh.attributes.representations = vec![PolygonRepresentation::Face; mesh.faces.len()];
    }
    mesh.attributes
        .representations
        .push(PolygonRepresentation::Polyline {
            closed: false,
            curve: kind,
        });
    mesh.faces
        .push(face((first..first + points.len() as u32).collect()));
    mesh.validate().unwrap();
    (mesh.faces.len() - 1) as u32
}

/// A unit square face on z = 0 and the fixture curve 1 above it.
fn square_and_curve(points: &[DVec3], kind: CurveKind) -> (Mesh, u32) {
    let mut mesh = Mesh {
        vertices: vec![
            DVec3::new(2., 0., 0.),
            DVec3::new(3., 0., 0.),
            DVec3::new(3., 1., 0.),
            DVec3::new(2., 1., 0.),
        ],
        faces: vec![face(vec![0, 1, 2, 3])].into(),
        ..Default::default()
    };
    let lifted: Vec<DVec3> = points.iter().map(|p| *p + DVec3::Z).collect();
    let curve = add_curve(&mut mesh, &lifted, kind);
    (mesh, curve)
}

fn segments(samples: &[DVec3]) -> usize {
    samples.len() - 1
}

#[test]
fn extrude_samples_start_and_end_on_the_curve_cm13() {
    let s = extrude_samples(&CURVE, SMOOTH);
    assert!(s[0].distance(CURVE[0]) < EPS);
    assert!(s[s.len() - 1].distance(CURVE[3]) < EPS);
    // 3 spans: at least 7 segments each (CM-13).
    assert!(segments(&s) >= 21, "{}", segments(&s));
}

#[test]
fn a_gently_bent_curve_gets_seven_segments_per_span_cm13() {
    // A wide, shallow arc: no 1/7 step turns by 10 degrees.
    let arc = |n: usize| -> Vec<DVec3> {
        (0..=n)
            .map(|i| {
                let a = 0.3 * (i as f64 / n as f64 - 0.5);
                DVec3::new(a.sin() * 10., a.cos() * 10., 0.)
            })
            .collect()
    };
    assert_eq!(segments(&extrude_samples(&arc(2), SMOOTH)), 14);
    assert_eq!(segments(&extrude_samples(&arc(4), SMOOTH)), 28);
}

#[test]
fn a_sharp_bend_gets_extra_samples_our_rule_cm_q5() {
    let bend = [DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.)];
    let s = extrude_samples(&bend, SMOOTH);
    assert!(segments(&s) > 14, "{}", segments(&s));
    // Every step then turns by at most 10 degrees from the next.
    for w in s.windows(3) {
        let (a, b) = ((w[1] - w[0]).normalize(), (w[2] - w[1]).normalize());
        assert!(a.dot(b).clamp(-1., 1.).acos() <= 10.5f64.to_radians());
    }
}

#[test]
fn a_straight_curve_is_one_segment_cm13() {
    let line = [DVec3::ZERO, DVec3::X, DVec3::X * 2.];
    let s = extrude_samples(&line, SMOOTH);
    assert_eq!(s.len(), 2);
}

#[test]
fn extrude_sampling_does_not_depend_on_size_cm13() {
    let small = extrude_samples(&CURVE, SMOOTH);
    let big: Vec<DVec3> = CURVE.iter().map(|p| *p * 10.).collect();
    let big = extrude_samples(&big, SMOOTH);
    assert_eq!(small.len(), big.len());
    for (a, b) in small.iter().zip(&big) {
        assert!((*a * 10.).distance(*b) < 1e-6);
    }
}

#[test]
fn a_line_keeps_its_own_points_cm13_cm14() {
    assert_eq!(extrude_samples(&CURVE, CurveKind::Line), CURVE.to_vec());
    assert_eq!(bridge_samples(&CURVE, CurveKind::Line, 10), CURVE.to_vec());
}

#[test]
fn bridge_cuts_a_curve_into_steps_plus_one_equal_lengths_cm14() {
    for steps in [5, BRIDGE_STEPS, 20] {
        let s = bridge_samples(&CURVE, SMOOTH, steps);
        assert_eq!(segments(&s), steps + 1);
        assert!(s[0].distance(CURVE[0]) < EPS && s[s.len() - 1].distance(CURVE[3]) < EPS);
        // Equal lengths along the curve: measure each piece densely.
        let dense = curves::sample(&CURVE, SMOOTH, false, 2048);
        let along = |q: DVec3| {
            let i = (0..dense.len())
                .min_by(|&a, &b| dense[a].distance(q).total_cmp(&dense[b].distance(q)))
                .unwrap();
            dense[..=i]
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum::<f64>()
        };
        let total = along(CURVE[3]);
        for (k, q) in s.iter().enumerate() {
            let want = total * k as f64 / (steps + 1) as f64;
            assert!((along(*q) - want).abs() < total * 2e-3, "{steps}: {k}");
        }
    }
}

fn kinds(mesh: &Mesh, faces: &[u32]) -> (usize, usize) {
    let quads = faces
        .iter()
        .filter(|&&f| mesh.faces[f as usize].vertices.len() == 4)
        .count();
    (quads, faces.len() - quads)
}

#[test]
fn bridge_joins_a_face_to_a_curve_cm07_cm15() {
    let (mesh, curve) = square_and_curve(&CURVE, SMOOTH);
    let r = bridge_geometry(&mesh, &[0, curve], BridgeParameters::default()).unwrap();
    r.mesh.validate().unwrap();
    // The face and the curve are removed; one new face per curve segment.
    assert!(!r.mesh.has_polylines());
    let all: Vec<u32> = (0..r.mesh.faces.len() as u32).collect();
    assert_eq!(all.len(), BRIDGE_STEPS + 1);
    // 4 quads (one per face edge), the rest triangles (CM-15).
    assert_eq!(kinds(&r.mesh, &all), (4, 7));
    // Nothing selected afterwards.
    assert!(r.selected.is_empty());
    // No loose points: the curve's inner points went with it.
    assert_eq!(r.mesh.vertices.len(), 4 + BRIDGE_STEPS + 2);
    // Both curve ends join the same corner of the face.
    let first = point(&r.mesh, CURVE[0] + DVec3::Z);
    let last = point(&r.mesh, CURVE[3] + DVec3::Z);
    let corner_of = |v: u32| -> Vec<u32> {
        r.mesh
            .faces
            .iter()
            .filter(|f| f.vertices.contains(&v))
            .flat_map(|f| f.vertices.iter().copied().filter(|&q| q < 4))
            .collect()
    };
    let shared: Vec<u32> = corner_of(first)
        .into_iter()
        .filter(|q| corner_of(last).contains(q))
        .collect();
    assert!(!shared.is_empty());
}

#[test]
fn bridge_with_a_short_line_makes_one_face_per_face_edge_cm15() {
    let (mesh, curve) = square_and_curve(&CURVE, CurveKind::Line);
    let r = bridge_geometry(&mesh, &[0, curve], BridgeParameters::default()).unwrap();
    r.mesh.validate().unwrap();
    let all: Vec<u32> = (0..r.mesh.faces.len() as u32).collect();
    assert_eq!(kinds(&r.mesh, &all), (3, 1));
    // A Line's own points are used: nothing new.
    assert_eq!(r.mesh.vertices.len(), 8);
}

#[test]
fn bridge_refuses_what_is_not_measured_cm_q8() {
    let (mut mesh, curve) = square_and_curve(&CURVE, SMOOTH);
    let before = mesh.clone();
    // A second curve: one curve at a time.
    let other = add_curve(&mut mesh, &[DVec3::Z * 5., DVec3::new(1., 0., 5.)], SMOOTH);
    assert!(bridge_geometry(&mesh, &[0, curve, other], BridgeParameters::default()).is_err());
    // A closed curve isn't measured.
    let mut closed = before.clone();
    closed.attributes.representations[curve as usize] = PolygonRepresentation::Polyline {
        closed: true,
        curve: SMOOTH,
    };
    assert!(bridge_geometry(&closed, &[0, curve], BridgeParameters::default()).is_err());
    // With only faces selected a curve in the mesh changes nothing (CM-07).
    let r = bridge_geometry(&before, &[0], BridgeParameters::default()).unwrap();
    assert_eq!(r.mesh, before);
}

fn point(mesh: &Mesh, p: DVec3) -> u32 {
    mesh.vertices
        .iter()
        .position(|q| q.distance(p) < 1e-5)
        .unwrap_or_else(|| panic!("no point at {p}")) as u32
}

/// The cube of the spec's fixture with the curve stored after its faces.
fn cube_and_curve() -> (Mesh, u32) {
    let mut mesh = Mesh::box_mesh(DVec3::new(0., 0.5, 0.), DVec3::ONE, 0).unwrap();
    let curve = add_curve(&mut mesh, &CURVE, SMOOTH);
    (mesh, curve)
}

/// Extrude through the tool, by `offset`, with `selected` picked.
fn extrude(mesh: &Mesh, selected: &[u32], offset: DVec3, sides: u32) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.clone().into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = selected.to_vec().into();
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.extent = offset;
    p.extrude_sides = sides;
    p.extrude_mode = ExtrudeMode::Shift;
    p.extrude_uvs = ExtrudeUvs::None;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.scene.active().unwrap().mesh.validate().unwrap();
    e
}

#[test]
fn extrude_sweeps_a_selected_curve_into_a_strip_cm05() {
    let (mesh, curve) = cube_and_curve();
    let samples = extrude_samples(&CURVE, SMOOTH);
    let e = extrude(&mesh, &[curve], DVec3::Y * 0.3, 1);
    let out = &e.scene.active().unwrap().mesh;
    // The curve is gone, the cube is as it was, one quad per segment.
    assert!(!out.has_polylines());
    assert_eq!(out.faces.len(), 6 + segments(&samples));
    assert_eq!(&out.faces[..6], &mesh.faces[..6]);
    // Every sample and its copy 0.3 up are points of the strip.
    for s in &samples {
        point(out, *s);
        point(out, *s + DVec3::Y * 0.3);
    }
    // The curve's inner points went with it: cube + two rows of samples.
    assert_eq!(out.vertices.len(), 8 + 2 * samples.len());
    // Curve alone selected: nothing selected afterwards.
    assert!(e.scene.selection.faces.is_empty());
}

#[test]
fn extrude_with_nothing_selected_selects_the_strip_cm05() {
    let (mesh, _) = cube_and_curve();
    let samples = extrude_samples(&CURVE, SMOOTH);
    let e = extrude(&mesh, &[], DVec3::Y * 0.3, 1);
    let out = &e.scene.active().unwrap().mesh;
    assert!(!out.has_polylines());
    let strip: Vec<u32> = e
        .scene
        .selection
        .faces
        .iter()
        .copied()
        .filter(|&f| {
            out.faces[f as usize]
                .vertices
                .iter()
                .all(|&v| out.vertices[v as usize].x >= 2. - EPS)
        })
        .collect();
    assert_eq!(strip.len(), segments(&samples));
}

#[test]
fn extrude_segments_make_rows_of_the_same_samples_cm13() {
    let (mesh, curve) = cube_and_curve();
    let samples = extrude_samples(&CURVE, SMOOTH);
    let e = extrude(&mesh, &[curve], DVec3::Y * 0.3, 3);
    let out = &e.scene.active().unwrap().mesh;
    assert_eq!(out.faces.len(), 6 + 3 * segments(&samples));
    for s in &samples {
        point(out, *s + DVec3::Y * 0.1);
        point(out, *s + DVec3::Y * 0.2);
    }
}

#[test]
fn extrude_of_a_face_and_a_curve_does_both_and_undoes_cm05() {
    let (mesh, curve) = cube_and_curve();
    let top = (0..6)
        .find(|&f| {
            mesh.faces[f]
                .vertices
                .iter()
                .all(|&v| (mesh.vertices[v as usize].y - 1.).abs() < EPS)
        })
        .unwrap() as u32;
    let samples = extrude_samples(&CURVE, SMOOTH);
    let mut e = extrude(&mesh, &[top, curve], DVec3::Y * 0.3, 1);
    let out = e.scene.active().unwrap().mesh.clone();
    // Top face extruded (4 walls, the cap kept in place) plus the strip.
    assert_eq!(out.faces.len(), 6 + 4 + segments(&samples));
    assert!(!out.has_polylines());
    // The face's cap stays selected; the strip isn't (our rule).
    assert_eq!(e.scene.selection.faces.len(), 1);
    let cap = &out.faces[e.scene.selection.faces[0] as usize];
    assert!(
        cap.vertices
            .iter()
            .all(|&v| (out.vertices[v as usize].y - 1.3).abs() < EPS)
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(*e.scene.active().unwrap().mesh, mesh);
}

#[test]
fn extrude_refuses_a_closed_curve_cm_q8() {
    let (mut mesh, curve) = cube_and_curve();
    mesh.attributes.representations[curve as usize] = PolygonRepresentation::Polyline {
        closed: true,
        curve: SMOOTH,
    };
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![curve].into();
    assert!(e.dispatch(Command::Activate(Tool::Extrude)).is_err());
}
