//! The shared profile library (BEHAVIOR-PROFILES PR-10, PR-20, PR-21,
//! PR-41, PR-43): Polygon Bevel and Edge Bevel read the same shapes, user
//! profiles included.
use glam::{DVec2, DVec3};
use operandi_core::*;
use std::sync::Arc;

fn cube() -> Mesh {
    let v = [
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [0.5, -0.5, 0.5],
        [-0.5, -0.5, 0.5],
        [-0.5, 0.5, -0.5],
        [0.5, 0.5, -0.5],
        [0.5, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
    ];
    let f = [
        [0, 1, 2, 3],
        [7, 6, 5, 4],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    Mesh {
        vertices: v.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: f
            .iter()
            .map(|r| Face {
                vertices: r.to_vec(),
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// Edge Bevel of the cube's top +X edge, 0.2 wide, with `profile`.
fn edge_bevel(profile: ProfilePick, rows: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: 0.2,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            profile,
            ..Default::default()
        },
    };
    let r = edge_bevel::edge_bevel_with(&cube(), &[(5, 6)], &settings, None).unwrap();
    r.mesh.validate().unwrap();
    r.mesh
}

/// The strip's middle points (off both cube faces), seen down Z.
fn strip_points(m: &Mesh) -> Vec<DVec2> {
    m.vertices
        .iter()
        .filter(|p| p.x < 0.5 - 1e-9 && p.y < 0.5 - 1e-9 && p.x > 0.29 && p.y > 0.29)
        .map(|p| DVec2::new(p.x, p.y))
        .collect()
}

fn pick(shape: impl Into<Profile>) -> ProfilePick {
    ProfilePick {
        shape: Some(shape.into()),
        ..Default::default()
    }
}

#[test]
fn edge_bevel_round_profile_bulges_toward_the_edge_and_reverse_depth_coves() {
    // Segments 1 follows the profile's own 9 points: 8 rows, 7 inside.
    let round = strip_points(&edge_bevel(pick(ProfileShape::Round), 1));
    assert_eq!(round.len(), 2 * 7, "{round:?}");
    let far = DVec2::new(0.3, 0.3);
    for p in &round {
        assert!((p.distance(far) - 0.2).abs() < 1e-9, "{p}");
    }
    let mut flipped = pick(ProfileShape::Round);
    flipped.reverse_inset = true;
    let cove = strip_points(&edge_bevel(flipped, 1));
    let edge = DVec2::new(0.5, 0.5);
    assert_eq!(cove.len(), 2 * 7);
    for p in &cove {
        assert!((p.distance(edge) - 0.2).abs() < 1e-9, "{p}");
    }
}

#[test]
fn edge_bevel_profile_takes_the_segment_count_and_depth_flattens_it() {
    // Step resampled to 4 rows: as many points as a plain 4-row round.
    let step = edge_bevel(pick(ProfileShape::Step), 4);
    let plain = edge_bevel(ProfilePick::default(), 4);
    assert_eq!(step.vertices.len(), plain.vertices.len());
    // Its middle row sits on the step's riser, halfway out.
    let mid: Vec<_> = step
        .vertices
        .iter()
        .filter(|p| {
            (p.x - 0.3).abs() < 1e-9 && (p.y - 0.4).abs() < 1e-9
                || (p.x - 0.4).abs() < 1e-9 && (p.y - 0.3).abs() < 1e-9
        })
        .collect();
    assert!(!mid.is_empty(), "{:?}", step.vertices);
    let flat = EdgeBevelSettings {
        width: 0.2,
        rows: 4,
        depth: 0.,
        chamfer: false,
        options: EdgeBevelOptions {
            profile: pick(ProfileShape::Round),
            ..Default::default()
        },
    };
    let m = edge_bevel::edge_bevel_with(&cube(), &[(5, 6)], &flat, None)
        .unwrap()
        .mesh;
    // Depth 0: every row on the straight chord x + y = 0.8.
    for p in strip_points(&m) {
        assert!((p.x + p.y - 0.8).abs() < 1e-9, "{p}");
    }
}

#[test]
fn polygon_bevel_reads_every_library_shape() {
    for shape in ProfileShape::ALL {
        let profile = Profile::from(shape);
        let segments = if shape.is_original_bevel_shape() {
            4
        } else {
            1
        };
        let p = BevelOptions {
            segments,
            ..Default::default()
        };
        let rings = bevel_samples(&profile, &p).unwrap().len();
        let r =
            bevel_geometry_with_profile(&cube(), &[1], 0.2, 0.1, false, &p, None, Some(&profile))
                .unwrap_or_else(|e| panic!("{shape:?}: {e}"));
        assert_eq!(r.mesh.vertices.len(), 8 + 4 * rings, "{shape:?}");
    }
}

#[test]
fn a_user_profile_works_like_a_built_in_one() {
    let mine = Profile::Custom(Arc::new(CustomProfile {
        name: "Ramp".into(),
        label: String::new(),
        caption: String::new(),
        dimension: ProfileDimension::OneD,
        axis: ProfileAxis::Z,
        closed: false,
        points: vec![DVec2::ZERO, DVec2::new(0.5, 0.25), DVec2::ONE],
        size: DVec2::ONE,
        source: None,
    }));
    assert_eq!(mine.label(), "Ramp");
    assert_eq!(mine.key(), "user:Ramp");
    let m = edge_bevel(pick(mine.clone()), 1);
    assert_eq!(strip_points(&m).len(), 2);
    let p = BevelOptions {
        segments: 6,
        ..Default::default()
    };
    let r =
        bevel_geometry_with_profile(&cube(), &[1], 0.2, 0.1, false, &p, None, Some(&mine)).unwrap();
    assert_eq!(r.mesh.vertices.len(), 8 + 4 * 6);
}

/// #2748 on Edge Bevel: a lopsided profile runs the same way on every edge
/// of a loop, also over the one whose point numbers run the other way.
#[test]
fn edge_bevel_keeps_a_lopsided_profile_even_round_a_loop() {
    for reverse_direction in [false, true] {
        let settings = EdgeBevelSettings {
            width: 0.1,
            rows: 1,
            depth: 100.,
            chamfer: false,
            options: EdgeBevelOptions {
                profile: ProfilePick {
                    reverse_direction,
                    ..pick(ProfileShape::SawNotch)
                },
                ..Default::default()
            },
        };
        let rim = [(4, 5), (5, 6), (6, 7), (4, 7)];
        let made = edge_bevel::edge_bevel_with(&cube(), &rim, &settings, None).unwrap();
        let points = &made.mesh.vertices;
        for p in points.iter() {
            let turned = DVec3::new(-p.z, p.y, p.x);
            assert!(points.iter().any(|q| q.distance(turned) < 1e-9), "{p}");
        }
    }
}
