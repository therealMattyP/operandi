//! Chamfer Edit under a falloff (spec tool-recheck-2026-12-22, SSF-06):
//! each border point goes its own weight's share of the way to where the
//! full Offset puts it.
use glam::DVec3;
use operandi_core::*;

/// A right-angle chamfer along Z from 0 to 1, both insets 0.2: outer top,
/// top border, side border, outer side, at z 0 then z 1. Polygon 1 is the
/// strip.
fn chamfered() -> Mesh {
    let section = [(-1., 0.), (-0.2, 0.), (0., -0.2), (0., -1.)];
    let vertices = [0., 1.]
        .iter()
        .flat_map(|&z| section.iter().map(move |&(x, y)| DVec3::new(x, y, z)))
        .collect();
    let faces: Vec<Face> = (0..3u32)
        .map(|i| Face {
            vertices: vec![i, i + 4, i + 5, i + 1],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The tool on the strip, with the falloff at full from z = `full`, fading
/// evenly to nothing at z = `none`.
fn tool(full: f64, none: f64) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = chamfered().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![1].into();
    e.dispatch(Command::SpatialFalloff(Some(
        LinearFalloff {
            start: DVec3::Z * full,
            end: DVec3::Z * none,
            ..Default::default()
        }
        .into(),
    )))
    .unwrap();
    e.dispatch(Command::Activate(Tool::Chamfer)).unwrap();
    e
}

fn preview(e: &mut Editor, chamfer: ChamferParameters) -> Result<Mesh> {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer = chamfer;
    e.dispatch(Command::Preview(p))?;
    let mesh = e.scene.active().unwrap().mesh.to_owned_value();
    mesh.validate()?;
    Ok(mesh)
}

fn close(got: &Mesh, want: impl Fn(usize) -> DVec3) {
    for (v, p) in got.vertices.iter().enumerate() {
        assert!(p.distance(want(v)) < 1e-9, "point {v}: {p}, {}", want(v));
    }
}

/// Weight 1 at z 0 and a half at z 1.
fn half_at_the_far_end() -> Editor {
    tool(0., 2.)
}

#[test]
fn offset_takes_each_points_share_in_every_mode() {
    let flat = chamfered();
    for (width_mode, absolute, swap_side, offset) in [
        (false, false, false, 0.1),
        (false, false, false, -0.1),
        (true, false, false, 0.1),
        (false, true, false, 0.3),
        (true, true, false, 0.3),
        (false, false, true, 0.1),
        (false, true, true, 0.3),
    ] {
        let p = ChamferParameters {
            offset,
            width_mode,
            absolute,
            swap_side,
            ..Default::default()
        };
        let full = chamfer_geometry(&flat, &[1], p).unwrap();
        let got = preview(&mut half_at_the_far_end(), p).unwrap();
        close(&got, |v| {
            let share = if v < 4 { 1. } else { 0.5 };
            flat.vertices[v].lerp(full.vertices[v], share)
        });
    }
}

#[test]
fn half_strength_moves_the_border_half_as_far() {
    // Inset 0.1 on insets of 0.2, with weights 1 and a half.
    let p = ChamferParameters {
        offset: 0.1,
        ..Default::default()
    };
    let got = preview(&mut half_at_the_far_end(), p).unwrap();
    for (v, want) in [
        (1, DVec3::new(-0.3, 0., 0.)),
        (2, DVec3::new(0., -0.3, 0.)),
        (5, DVec3::new(-0.25, 0., 1.)),
        (6, DVec3::new(0., -0.25, 1.)),
    ] {
        assert!(got.vertices[v].distance(want) < 1e-9, "point {v}");
    }
}

#[test]
fn segments_and_depth_ignore_the_falloff() {
    let p = ChamferParameters {
        segments: 3,
        depth: 60.,
        ..Default::default()
    };
    let want = chamfer_geometry(&chamfered(), &[1], p).unwrap();
    assert_eq!(preview(&mut half_at_the_far_end(), p).unwrap(), want);
}

#[test]
fn source_segments_keep_each_points_own_share() {
    // A chamfer of three rows, edited as one: the points are renumbered on
    // the way, and each must still get its own weight.
    let rows = ChamferParameters {
        segments: 3,
        ..Default::default()
    };
    let three = chamfer_geometry(&chamfered(), &[1], rows).unwrap();
    let p = ChamferParameters {
        offset: 0.1,
        source_segments: 3,
        ..Default::default()
    };
    let weights: Vec<f64> = three.vertices.iter().map(|v| 1. - v.z / 2.).collect();
    let got =
        operandi_core::chamfer::chamfer_geometry_weighted(&three, &[1, 2, 3], p, Some(&weights))
            .unwrap();
    for want in [DVec3::new(-0.3, 0., 0.), DVec3::new(-0.25, 0., 1.)] {
        assert!(got.vertices.iter().any(|v| v.distance(want) < 1e-9));
    }
}

#[test]
fn closing_only_one_end_is_refused_and_changes_nothing() {
    // Absolute 0 closes the end at full strength; the other stays open.
    for swap_side in [false, true] {
        let mut e = half_at_the_far_end();
        let before = e.scene.clone();
        let p = ChamferParameters {
            absolute: true,
            swap_side,
            ..Default::default()
        };
        // Swapped, both ends share a side, so one stops at its middle and
        // the other halfway: still open.
        assert_eq!(preview(&mut e, p).is_ok(), swap_side);
        if !swap_side {
            assert_eq!(e.scene, before);
        }
    }
}

#[test]
fn full_strength_everywhere_is_the_plain_tool() {
    for offset in [0.1, 0.] {
        let p = ChamferParameters {
            offset,
            absolute: true,
            ..Default::default()
        };
        let want = chamfer_geometry(&chamfered(), &[1], p).unwrap();
        assert_eq!(preview(&mut tool(5., 9.), p).unwrap(), want);
    }
}
