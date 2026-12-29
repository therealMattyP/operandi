//! #1868: polygon tools work on a mesh that also holds a curve, as long as
//! the polygons they change don't touch it; the curve stays as it was.
use glam::DVec3;
use operandi_core::*;

const W: u32 = 5;
const H: u32 = 4;

/// Open W×H quad grid. Face (x, y) is `y * W + x`.
fn grid() -> Mesh {
    let mut mesh = Mesh::default();
    for y in 0..=H {
        for x in 0..=W {
            mesh.vertices.push(DVec3::new(x as f64, y as f64, 0.));
        }
    }
    for y in 0..H {
        for x in 0..W {
            let v = |x: u32, y: u32| y * (W + 1) + x;
            mesh.faces.push(Face {
                vertices: vec![v(x, y), v(x + 1, y), v(x + 1, y + 1), v(x, y + 1)],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

/// The grid with an open curve of its own points added last. With
/// `welded`, the curve starts at grid point 0 (a corner of face 0).
fn with_curve(welded: bool) -> Mesh {
    let mut mesh = grid();
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend([
        DVec3::new(0., 0., 2.),
        DVec3::new(1., 1., 3.),
        DVec3::new(2., 0., 3.),
    ]);
    let mut curve = mesh.faces[0].clone();
    curve.vertices = if welded {
        vec![0, first, first + 1]
    } else {
        (first..first + 3).collect()
    };
    mesh.attributes.representations = vec![PolygonRepresentation::Face; mesh.faces.len()];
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
    mesh
}

/// The curve's points, in order, as positions.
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

/// The tool's result next to a curve matches its result without one, and
/// the curve is unchanged.
fn same_as_without_curve(run: impl Fn(&Mesh) -> Result<Mesh>) {
    let mixed = with_curve(false);
    let plain = run(&grid()).unwrap();
    let out = run(&mixed).unwrap();
    out.validate().unwrap();
    assert_eq!(curves(&out), curves(&mixed));
    assert_eq!(out.surface_faces().len(), plain.faces.len());
}

const MIDDLE: u32 = 7; // face (2, 1)

#[test]
fn polygon_bevel_next_to_a_curve() {
    same_as_without_curve(|m| {
        bevel_geometry(m, &[MIDDLE], 0.2, 0.1, true, &BevelOptions::default(), None).map(|r| r.mesh)
    });
}

#[test]
fn extrude_next_to_a_curve() {
    same_as_without_curve(|m| {
        extrude_geometry(
            m,
            &[MIDDLE],
            DVec3::Z * 0.2,
            1,
            ExtrudeMode::Shift,
            ExtrudeUvs::None,
            None,
            None,
        )
        .map(|r| r.mesh)
    });
}

#[test]
fn smooth_shift_next_to_a_curve() {
    let p = SmoothShiftParameters {
        offset: 0.2,
        ..Default::default()
    };
    same_as_without_curve(|m| smooth_shift_geometry(m, &[MIDDLE], p, None).map(|r| r.mesh));
}

#[test]
fn smooth_shift_with_nothing_selected_leaves_the_curve() {
    let p = SmoothShiftParameters {
        offset: 0.2,
        ..Default::default()
    };
    same_as_without_curve(|m| smooth_shift_geometry(m, &[], p, None).map(|r| r.mesh));
}

#[test]
fn twist_bevel_next_to_a_curve() {
    let o = TwistBevelOptions {
        shift: 0.3,
        ..Default::default()
    };
    same_as_without_curve(|m| {
        twist_bevel_geometry(m, &[MIDDLE], &o, &TwistBevelPipe::default()).map(|r| r.mesh)
    });
}

#[test]
fn surface_faces_leave_out_curves() {
    let mixed = with_curve(false);
    assert_eq!(mixed.surface_faces(), (0..W * H).collect::<Vec<_>>());
}

#[test]
fn bevel_skips_a_selected_curve_and_keeps_it_selected() {
    let mixed = with_curve(false);
    let curve = W * H;
    let r = bevel_geometry(
        &mixed,
        &[MIDDLE, curve],
        0.2,
        0.1,
        true,
        &BevelOptions::default(),
        None,
    )
    .unwrap();
    assert_eq!(curves(&r.mesh), curves(&mixed));
    assert!(r.selected.contains(&curve));
    assert!(r.mesh.is_polyline(curve as usize));
    // The curve alone: nothing to bevel, the curve stays selected.
    let alone = bevel_geometry(
        &mixed,
        &[curve],
        0.2,
        0.1,
        true,
        &BevelOptions::default(),
        None,
    )
    .unwrap();
    assert_eq!(alone.mesh, mixed);
    assert_eq!(alone.selected, vec![curve]);
}

#[test]
fn smooth_shift_and_twist_bevel_skip_a_selected_curve() {
    let curve = W * H;
    let p = SmoothShiftParameters {
        offset: 0.2,
        ..Default::default()
    };
    same_as_without_curve(|m| {
        let sel = if m.has_polylines() {
            vec![MIDDLE, curve]
        } else {
            vec![MIDDLE]
        };
        smooth_shift_geometry(m, &sel, p, None).map(|r| r.mesh)
    });
    let o = TwistBevelOptions {
        shift: 0.3,
        ..Default::default()
    };
    same_as_without_curve(|m| {
        let sel = if m.has_polylines() {
            vec![MIDDLE, curve]
        } else {
            vec![MIDDLE]
        };
        twist_bevel_geometry(m, &sel, &o, &TwistBevelPipe::default()).map(|r| r.mesh)
    });
}

/// CM-04: bevelling a polygon gives its cap new points, so a curve sharing
/// one of its old points stays where it was.
#[test]
fn a_curve_on_a_bevelled_polygons_point_stays_put() {
    let welded = with_curve(true);
    let r = bevel_geometry(
        &welded,
        &[0],
        0.2,
        0.1,
        true,
        &BevelOptions::default(),
        None,
    )
    .unwrap();
    r.mesh.validate().unwrap();
    assert_eq!(curves(&r.mesh), curves(&welded));
    let x = extrude_geometry(
        &welded,
        &[0],
        DVec3::Z * 0.2,
        1,
        ExtrudeMode::Shift,
        ExtrudeUvs::None,
        None,
        None,
    )
    .unwrap();
    x.mesh.validate().unwrap();
    assert_eq!(curves(&x.mesh), curves(&welded));
}

/// Extrude's face part takes polygons only: the tool sweeps a selected
/// curve separately (CM-05, `curve_extrude_bridge_1868.rs`).
#[test]
fn extrude_refuses_a_selected_curve_for_now() {
    let mixed = with_curve(false);
    let curve = W * H;
    assert!(mixed.require_no_curves_in(&[MIDDLE]).is_ok());
    assert!(mixed.require_no_curves_in(&[curve]).is_err());
    assert!(
        extrude_geometry(
            &mixed,
            &[MIDDLE, curve],
            DVec3::Z * 0.2,
            1,
            ExtrudeMode::Shift,
            ExtrudeUvs::None,
            None,
            None,
        )
        .is_err()
    );
}
