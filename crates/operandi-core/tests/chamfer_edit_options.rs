//! Chamfer Edit's Mode, Absolute Size and Swap Editing Side against the
//! measured rules CEO-01 and CEO-02 (2026-12-22): one straight strip between
//! a top and a side face, running along Z from 0 to 1.
#[path = "support/clean_spec.rs"]
mod clean_spec;

use clean_spec::face;
use glam::{DVec2, DVec3};
use operandi_core::*;

/// The strip's insets on the top and side faces at corner `angle` (degrees),
/// with the virtual sharp corner at the origin. Point order: outer top,
/// top border, side border, outer side, at z 0 then z 1.
fn corner(angle: f64, top: f64, side: f64) -> Mesh {
    let turn = angle.to_radians();
    let along_top = DVec2::new(-1., 0.);
    let along_side = DVec2::new(-turn.cos(), -turn.sin());
    let section = [along_top, along_top * top, along_side * side, along_side];
    let mut mesh = Mesh::default();
    for z in [0., 1.] {
        mesh.vertices
            .extend(section.iter().map(|p| DVec3::new(p.x, p.y, z)));
    }
    let faces: Vec<Face> = (0..3u32)
        .map(|i| face(vec![i, i + 4, i + 5, i + 1]))
        .collect();
    mesh.faces = faces.into();
    mesh
}

fn run(mesh: &Mesh, p: ChamferParameters) -> Mesh {
    let out = chamfer_geometry(mesh, &[1], p).unwrap();
    out.validate().unwrap();
    out
}

/// The insets after an edit, top then side; both ends must agree.
fn insets(mesh: &Mesh) -> (f64, f64) {
    let v = &mesh.vertices;
    assert!((v[1].length() - DVec2::new(v[5].x, v[5].y).length()).abs() < 1e-9);
    (v[1].length(), v[2].length())
}

fn settings(width_mode: bool, absolute: bool, offset: f64) -> ChamferParameters {
    ChamferParameters {
        width_mode,
        absolute,
        offset,
        ..Default::default()
    }
}

#[test]
fn offset_follows_the_measured_table() {
    let (a, b, c) = (
        corner(90., 0.2, 0.2),
        corner(135., 0.2, 0.2),
        corner(90., 0.3, 0.2),
    );
    let table = [
        (false, false, [(0.3, 0.3), (0.3, 0.3), (0.4, 0.266667)]),
        (false, true, [(0.1, 0.1), (0.1, 0.1), (0.15, 0.1)]),
        (
            true,
            false,
            [
                (0.270711, 0.270711),
                (0.292388, 0.292388),
                (0.370711, 0.24714),
            ],
        ),
        (
            true,
            true,
            [
                (0.129289, 0.129289),
                (0.107612, 0.107612),
                (0.193934, 0.129289),
            ],
        ),
    ];
    for (width, absolute, rows) in table {
        for (mesh, want) in [&a, &b, &c].into_iter().zip(rows) {
            let got = insets(&run(mesh, settings(width, absolute, 0.1)));
            assert!(
                (got.0 - want.0).abs() < 2e-6 && (got.1 - want.1).abs() < 2e-6,
                "width {width}, absolute {absolute}: {got:?}, wanted {want:?}"
            );
        }
    }
}

/// The border with the larger inset gets the whole Offset, whichever face
/// it is on.
#[test]
fn the_larger_inset_leads_on_either_side() {
    let got = insets(&run(&corner(90., 0.2, 0.3), settings(false, false, 0.1)));
    assert!((got.0 - 0.266667).abs() < 2e-6 && (got.1 - 0.4).abs() < 1e-9);
}

#[test]
fn absolute_zero_closes_even_sides_and_leaves_uneven_ones() {
    let closed = run(&corner(90., 0.2, 0.2), settings(false, true, 0.));
    assert_eq!((closed.vertices.len(), closed.faces.len()), (6, 2));
    let left = insets(&run(&corner(90., 0.3, 0.2), settings(false, true, 0.)));
    assert!((left.0 - 0.05).abs() < 1e-9 && (left.1 - 0.033333).abs() < 1e-6);
}

fn swapped(absolute: bool, offset: f64) -> ChamferParameters {
    ChamferParameters {
        swap_side: true,
        ..settings(false, absolute, offset)
    }
}

#[test]
fn swap_moves_the_two_ends() {
    let a = corner(90., 0.2, 0.2);
    for (absolute, offset, near, far) in [
        (false, 0.1, -0.1, 1.1),
        (false, -0.1, 0.1, 0.9),
        (true, 0.1, 0.4, 0.6),
    ] {
        for width_mode in [false, true] {
            let out = run(
                &a,
                ChamferParameters {
                    width_mode,
                    ..swapped(absolute, offset)
                },
            );
            for (i, z) in [(1, near), (2, near), (5, far), (6, far)] {
                let v = out.vertices[i];
                assert!((v.z - z).abs() < 1e-9, "{absolute} {offset}: {v}");
                assert_eq!((v.x, v.y), (a.vertices[i].x, a.vertices[i].y));
            }
        }
    }
    let sliced = run(
        &a,
        ChamferParameters {
            segments: 3,
            ..swapped(false, 0.)
        },
    );
    assert_eq!(sliced.faces.len(), 5);
    for z in [1. / 3., 2. / 3.] {
        let on = sliced.vertices.iter().filter(|v| (v.z - z).abs() < 1e-9);
        assert_eq!(on.count(), 2);
    }
}

/// Ends that a relative Offset brings together are refused, as borders are
/// (Q-CE-07); Absolute Size 0 or less closes the strip to its middle
/// (CEO-08).
#[test]
fn swap_closes_only_with_absolute_size() {
    let a = corner(90., 0.2, 0.2);
    for p in [swapped(false, -0.5), swapped(false, -0.7)] {
        assert!(chamfer_geometry(&a, &[1], p).is_err(), "{p:?}");
    }
    for offset in [0., -0.1] {
        let out = run(&a, swapped(true, offset));
        assert_eq!((out.vertices.len(), out.faces.len()), (6, 2));
        assert_eq!(out.vertices.iter().filter(|v| v.z == 0.5).count(), 2);
    }
}

/// Swap Editing Side is ignored with Source Segments 2.
#[test]
fn swap_is_ignored_above_one_source_segment() {
    let a = run(
        &corner(90., 0.2, 0.2),
        ChamferParameters {
            segments: 2,
            ..Default::default()
        },
    );
    let p = ChamferParameters {
        source_segments: 2,
        ..Default::default()
    };
    let swap = ChamferParameters {
        swap_side: true,
        ..p
    };
    assert_eq!(
        chamfer_geometry(&a, &[1, 2], swap).unwrap(),
        chamfer_geometry(&a, &[1, 2], p).unwrap()
    );
}

/// Through the editor: every new option is one undo step and comes back.
#[test]
fn the_options_undo_in_one_step() {
    let a = corner(90., 0.3, 0.2);
    for p in [
        settings(true, false, 0.1),
        settings(false, true, 0.),
        swapped(false, 0.1),
    ] {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        e.scene.active_mut().unwrap().mesh = a.clone().into();
        e.synchronize_identities().unwrap();
        e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
        e.scene.selection.faces = vec![1].into();
        e.dispatch(Command::ChamferOnce(p)).unwrap();
        let edited = e.scene.active().unwrap().mesh.clone();
        assert_eq!(*edited, run(&a, p));
        assert_eq!(e.scene.selection.faces.len(), 1, "the strip stays selected");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*e.scene.active().unwrap().mesh, a);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene.active().unwrap().mesh, edited);
    }
}

/// A 1 m cube whose top was beveled by building the points: walls end at
/// Y 0.5, the cap at Y 0.7 spans `left`..`right` in X and +/-0.4-style `z`.
/// Points: bottom 0-3, wall tops 4-7, cap 8-11; strips are faces 6-9.
fn ring(left: f64, right: f64, z: f64) -> Mesh {
    let mut mesh = Mesh::default();
    let square = |l: f64, r: f64, z: f64, y: f64| {
        [(l, -z), (r, -z), (r, z), (l, z)].map(|(x, z)| DVec3::new(x, y, z))
    };
    mesh.vertices.extend(square(-0.5, 0.5, 0.5, -0.5));
    mesh.vertices.extend(square(-0.5, 0.5, 0.5, 0.5));
    mesh.vertices.extend(square(left, right, z, 0.7));
    let mut faces = vec![face(vec![0, 1, 2, 3]), face(vec![11, 10, 9, 8])];
    for base in [0, 4] {
        for i in 0..4 {
            let n = (i + 1) % 4;
            faces.push(face(vec![base + i, base + i + 4, base + n + 4, base + n]));
        }
    }
    mesh.faces = faces.into();
    mesh.validate().unwrap();
    mesh
}

/// CEO-06: a whole ring round upright walls grows by one factor, measured
/// from its longest corner distance (the cap's diagonals count).
#[test]
fn a_ring_follows_the_measured_points() {
    // Settings; wall Y, cap left, cap right, cap Z.
    let even = |inset: f64| ring(inset - 0.5, 0.5 - inset, 0.5 - inset);
    let uneven = ring(-0.4, 0.25, 0.4);
    let cases = [
        (
            even(0.2),
            false,
            false,
            [0.464645, -0.264645, 0.264645, 0.264645],
        ),
        (
            even(0.2),
            false,
            true,
            [0.606066, -0.406066, 0.406066, 0.406066],
        ),
        (
            even(0.3),
            false,
            false,
            [0.47643, -0.164645, 0.164645, 0.164645],
        ),
        (
            even(0.3),
            false,
            true,
            [0.594281, -0.341421, 0.341421, 0.341421],
        ),
        (even(0.1), false, false, [0.45, -0.375, 0.375, 0.375]),
        (even(0.1), false, true, [0.6, -0.45, 0.45, 0.45]),
        (
            uneven.clone(),
            false,
            false,
            [0.462861, -0.38143, 0.203576, 0.38143],
        ),
        (
            uneven.clone(),
            false,
            true,
            [0.629987, -0.464993, 0.412483, 0.464993],
        ),
        (
            uneven.clone(),
            true,
            false,
            [0.473739, -0.386869, 0.217173, 0.386869],
        ),
        (
            uneven,
            true,
            true,
            [0.591914, -0.445957, 0.364893, 0.445957],
        ),
    ];
    for (mesh, width, absolute, [wall, left, right, z]) in cases {
        let p = settings(width, absolute, 0.05);
        let out = chamfer_geometry(&mesh, &[6, 7, 8, 9], p).unwrap();
        for i in 4..8 {
            let (v, from) = (out.vertices[i], mesh.vertices[i]);
            assert!((v.y - wall).abs() < 2e-6, "{p:?}: {v}, wanted Y {wall}");
            assert_eq!((v.x, v.z), (from.x, from.z));
        }
        let cap = [(left, -z), (right, -z), (right, z), (left, z)];
        for (v, (x, z)) in out.vertices[8..].iter().zip(cap) {
            let want = DVec3::new(x, 0.7, z);
            assert!(v.distance(want) < 3e-6, "{p:?}: {v}, wanted {want}");
        }
    }
}

/// An uneven ring still rounds cleanly: every new point lies between its
/// corner's borders, nearer the sharp corner than the straight chord is.
#[test]
fn an_uneven_ring_rounds_toward_its_corners() {
    let mesh = ring(-0.4, 0.25, 0.4);
    let p = ChamferParameters {
        segments: 2,
        ..settings(false, false, 0.05)
    };
    let out = chamfer_geometry(&mesh, &[6, 7, 8, 9], p).unwrap();
    out.validate().unwrap();
    assert_eq!(out.vertices.len(), 16);
    for v in &out.vertices[12..] {
        let i = (0..4)
            .find(|&i| {
                let corner = out.vertices[4 + i];
                corner.x * v.x > 0. && corner.z * v.z > 0.
            })
            .unwrap();
        let (wall, cap) = (out.vertices[4 + i], out.vertices[8 + i]);
        let sharp = DVec3::new(wall.x, 0.7, wall.z);
        assert!(v.distance(sharp) < ((wall + cap) / 2.).distance(sharp));
        // In the corner's own plane.
        let off = (*v - sharp).dot((wall - sharp).cross(cap - sharp));
        assert!(off.abs() < 1e-9, "{v}: {off}");
    }
}

/// CEO-05, not settled: a tapered strip is within 7 mm of the measured points on a 1 m
/// strip; a slanted end matches where the reference keeps to the side edges.
#[test]
fn slanted_ends_follow_the_longest_side_edge() {
    let mut mesh = corner(90., 0.3, 0.2);
    // End planes slanted so Z falls by half the distance along the top.
    for v in &mut mesh.vertices {
        v.z += 0.5 + v.x / 2.;
    }
    for (absolute, top, top_z, side) in [
        (false, 0.34472, 0.32764, 0.22981),
        (true, 0.12111, 0.43944, 0.08074),
    ] {
        let out = run(&mesh, settings(false, absolute, 0.05));
        let (t, s) = (out.vertices[1], out.vertices[2]);
        assert!(
            (t.x + top).abs() < 1e-5 && (t.z - top_z).abs() < 1e-5,
            "{t}"
        );
        assert!((s.y + side).abs() < 1e-5, "{s}");
    }
}

/// CEO-07: strips that don't touch share one factor.
#[test]
fn separate_strips_share_one_factor() {
    let (even, uneven) = (corner(90., 0.2, 0.2), corner(90., 0.4, 0.3));
    let mut both = even.clone();
    let shift = DVec3::new(5., 0., 0.);
    both.vertices
        .extend(uneven.vertices.iter().map(|&v| v + shift));
    for f in uneven.faces.iter() {
        both.faces
            .push(face(f.vertices.iter().map(|v| v + 8).collect()));
    }
    for (absolute, want) in [
        (false, [0.225, 0.225, 0.45, 0.3375]),
        (true, [0.05, 0.05, 0.1, 0.075]),
    ] {
        let p = settings(false, absolute, 0.05);
        let out = chamfer_geometry(&both, &[1, 4], p).unwrap();
        let v = &out.vertices;
        let got = [
            v[1].length(),
            v[2].length(),
            (v[9] - shift).length(),
            (v[10] - shift).length(),
        ];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-6, "{got:?}, wanted {want:?}");
        }
    }
}

/// CEO-08: a tapered strip's sides keep their proportion when swapped.
#[test]
fn swap_scales_a_tapered_strip_from_its_longest_side() {
    let mut a = corner(90., 0.2, 0.2);
    // The side border runs from 0.2 to 0.8: lengths 1 and 0.6.
    (a.vertices[2].z, a.vertices[6].z) = (0.2, 0.8);
    for (p, long, short) in [
        (swapped(false, 0.1), 0.6, 0.36),
        (swapped(true, 0.1), 0.2, 0.12),
    ] {
        let out = run(&a, p);
        for (near, far, half) in [(1, 5, long), (2, 6, short)] {
            assert!((out.vertices[near].z - (0.5 - half)).abs() < 1e-9);
            assert!((out.vertices[far].z - (0.5 + half)).abs() < 1e-9);
        }
    }
}

/// CEO-08: Swap Editing Side changes nothing with several strips selected.
#[test]
fn swap_is_ignored_with_several_strips() {
    let mesh = ring(-0.3, 0.3, 0.3);
    let p = settings(false, false, 0.05);
    let edit = |p| chamfer_geometry(&mesh, &[6, 7, 8, 9], p).unwrap();
    assert_eq!(
        edit(p),
        edit(ChamferParameters {
            swap_side: true,
            ..p
        })
    );
}

/// CEO-08: a flat strip is measured from its middle, in either Mode.
#[test]
fn a_flat_strip_grows_from_its_middle() {
    let a = corner(180., 0.2, 0.2);
    for width in [false, true] {
        for (absolute, want) in [(false, 0.6), (true, 0.2)] {
            let v = run(&a, settings(width, absolute, 0.1)).vertices;
            assert!((v[1].distance(v[2]) - want).abs() < 1e-9);
            assert!((v[1] + v[2]).truncate().length() < 1e-9, "off its middle");
        }
    }
}

/// On a whole box with UVs (the strip's ends lie on polygons of their own),
/// every option leaves a sound mesh that keeps its UV map.
#[test]
fn a_mapped_box_survives_every_option() {
    let size = DVec3::splat(2.);
    let mut cube = Mesh::box_mesh(DVec3::ZERO, size, 0).unwrap();
    add_cube_uvs(&mut cube, DVec3::ZERO, size).unwrap();
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let edge = cube.edges()[0];
    e.scene.active_mut().unwrap().mesh = cube.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![edge].into();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 0.2;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let mesh = e.scene.active().unwrap().mesh.clone();
    let strip = mesh.faces.len() as u32 - 1;
    let segments = |segments, p| ChamferParameters { segments, ..p };
    for (p, points, polygons) in [
        (settings(true, false, 0.1), 10, 7),
        // Closed: the box is back to a plain cube.
        (settings(false, true, 0.), 8, 6),
        (segments(3, swapped(false, -0.1)), 14, 9),
        // The two end polygons keep one point each of the closed sides.
        (swapped(true, 0.), 8, 6),
    ] {
        let out = chamfer_geometry(&mesh, &[strip], p).unwrap();
        out.validate().unwrap();
        assert_eq!(
            (out.vertices.len(), out.faces.len()),
            (points, polygons),
            "{p:?}"
        );
        assert_eq!(out.uv_maps.len(), mesh.uv_maps.len());
        for map in out.uv_maps.values() {
            assert!(map.iter().flatten().all(Option::is_some), "{p:?}");
        }
    }
    // A chamfer of two segments made from it merges back, UVs and all.
    let two = chamfer_geometry(&mesh, &[strip], segments(2, settings(false, false, 0.))).unwrap();
    let last = two.faces.len() as u32;
    let p = ChamferParameters {
        source_segments: 2,
        ..Default::default()
    };
    let one = chamfer_geometry(&two, &[last - 2, last - 1], p).unwrap();
    one.validate().unwrap();
    assert_eq!((one.vertices.len(), one.faces.len()), (10, 7));
    // No crack: every edge is shared by exactly two polygons.
    let mut uses = std::collections::BTreeMap::new();
    for f in one.faces.iter() {
        for (i, &a) in f.vertices.iter().enumerate() {
            let b = f.vertices[(i + 1) % f.vertices.len()];
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(uses.values().all(|&n| n == 2), "{uses:?}");
}
