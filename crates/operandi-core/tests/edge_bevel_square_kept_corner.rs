//! Edge Bevel Square/Sharp where strips meet at a point that stays (Jason,
//! 2026-12-14: a cylinder with boxes pushed out of its side, its hard edges
//! bevelled Square, refused with "Degenerate face"). Square keeps each
//! strip's middle row on the old point (EBS-03); with an unselected edge
//! into the point, the point stays too, and the polygon closing the opening
//! between two strips' middle rows had three corners on the same spot.
//!
//! Original scene: a 2 m cube cut 2 x 2 on each side, its +z side folded
//! down along x = 0 (as a cylinder's side turns between columns) and the
//! side's quarter at x < 0, y < 0 pushed out 0.5 m. At the +z side's centre
//! point four edges are bevelled: the two between the box and the side, the
//! box's own edge outward, and the fold continuing one of them. The flat
//! edge across the folded half stays unselected.
use glam::DVec3;
use operandi_core::*;

/// Height of the +z side's x = 1 rim after the fold.
const FOLDED_Z: f64 = 0.8;

fn scene() -> (Mesh, Vec<(u32, u32)>) {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [2, 2, 2]).unwrap();
    for p in cube.vertices.iter_mut() {
        if p.x > 0.99 && p.z > 0.99 {
            p.z = FOLDED_Z;
        }
    }
    let centre = |f: usize| {
        let v = &cube.faces[f].vertices;
        v.iter().map(|&i| cube.vertices[i as usize]).sum::<DVec3>() / v.len() as f64
    };
    // The +z side's quarter at x < 0, y < 0.
    let quarter = (0..cube.faces.len())
        .find(|&f| {
            let c = centre(f);
            c.z > 0.99 && c.x < 0. && c.y < 0.
        })
        .unwrap() as u32;
    let mesh = extrude_geometry(
        &cube,
        &[quarter],
        DVec3::new(0., 0., 0.5),
        1,
        ExtrudeMode::Auto,
        ExtrudeUvs::None,
        None,
        None,
    )
    .unwrap()
    .mesh;
    let at = |p: DVec3| {
        mesh.vertices
            .iter()
            .position(|q| q.distance(p) < 1e-9)
            .unwrap() as u32
    };
    let mid = at(DVec3::new(0., 0., 1.));
    let edges = vec![
        // Between the box and the side.
        (mid, at(DVec3::new(-1., 0., 1.))),
        (mid, at(DVec3::new(0., -1., 1.))),
        // The box's edge outward.
        (mid, at(DVec3::new(0., 0., 1.5))),
        // The fold, continuing the second one; (1, 0, FOLDED_Z) is the
        // flat edge left unselected.
        (mid, at(DVec3::new(0., 1., 1.))),
    ];
    for &(a, b) in &edges {
        assert!(mesh.edges().contains(&(a.min(b), a.max(b))));
    }
    (mesh, edges)
}

fn bevel(shape: EdgeBevelShape, support: f64) -> std::result::Result<EdgeBevelResult, String> {
    let (mesh, edges) = scene();
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows: 1,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            shape,
            support,
            ..Default::default()
        },
    };
    edge_bevel_with(&mesh, &edges, &settings, None)
}

/// Each edge used by exactly two polygons: no hole, no fin.
fn assert_closed(mesh: &Mesh) {
    let mut uses = std::collections::BTreeMap::new();
    for f in mesh.faces.iter() {
        let v = &f.vertices;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(uses.values().all(|&n| n == 2), "open or doubled edges");
}

#[test]
fn square_and_sharp_bevel_where_strips_meet_at_a_kept_point() {
    for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
        for support in [0., 0.05] {
            let r = bevel(shape, support)
                .unwrap_or_else(|e| panic!("{shape:?}, Mitering {support}: {e}"));
            r.mesh.validate().unwrap();
            assert_closed(&r.mesh);
            // The corner stays sharp: exactly one point on the old point.
            let on = r
                .mesh
                .vertices
                .iter()
                .filter(|q| q.distance(DVec3::new(0., 0., 1.)) < 1e-9)
                .count();
            assert_eq!(on, 1, "{shape:?}, Mitering {support}");
        }
    }
}

/// EBQ-01..05 (research 2026-12-14, Jason's cylinder matched exactly): the
/// old point stays; every edge at it, selected or not, gets a point the
/// Inset along it; and quads only meet on the kept point, one per polygon
/// corner between two selected edges, the two corners beside the
/// unselected edge sharing one.
#[test]
fn square_corner_is_quads_on_the_kept_point() {
    let (before, edges) = scene();
    let mid = DVec3::new(0., 0., 1.);
    let r = bevel(EdgeBevelShape::Square, 0.).unwrap();
    let m = &r.mesh;
    let kept = m
        .vertices
        .iter()
        .position(|q| q.distance(mid) < 1e-9)
        .unwrap() as u32;
    let on_kept: Vec<_> = m
        .faces
        .iter()
        .filter(|f| f.vertices.contains(&kept))
        .collect();
    assert!(on_kept.iter().all(|f| f.vertices.len() == 4), "only quads");
    let on_kept = on_kept.len();
    assert_eq!(on_kept, 4, "5 polygon corners minus 1 unselected edge");
    // Each edge at the old point, the unselected one too, has a point the
    // Inset (0.1) along it.
    let far: Vec<DVec3> = before
        .edges()
        .into_iter()
        .filter_map(|(a, b)| {
            let (pa, pb) = (before.vertices[a as usize], before.vertices[b as usize]);
            (pa.distance(mid) < 1e-9)
                .then_some(pb)
                .or((pb.distance(mid) < 1e-9).then_some(pa))
        })
        .collect();
    assert_eq!(far.len(), edges.len() + 1);
    for f in far {
        let slid = mid + (f - mid).normalize() * 0.1;
        assert!(
            m.vertices.iter().any(|q| q.distance(slid) < 1e-9),
            "no point the Inset along the edge toward {f}"
        );
    }
}

#[test]
fn round_is_unchanged_there() {
    let r = bevel(EdgeBevelShape::Round, 0.).unwrap();
    r.mesh.validate().unwrap();
    assert_closed(&r.mesh);
}

/// #1672, #1950: a cube cut 2 x 2, its upright edge at x = z = 1 bevelled
/// Square over both halves. The strips run straight on through the edge's
/// middle point, so the cut across them stays level with it (it used to
/// dip towards one end by the Inset).
#[test]
fn a_straight_run_keeps_its_cross_cut_level() {
    const INSET: f64 = 0.1;
    let cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [2, 2, 2]).unwrap();
    let at = |p: DVec3| {
        cube.vertices
            .iter()
            .position(|q| q.distance(p) < 1e-9)
            .unwrap() as u32
    };
    let column = [-1., 0., 1.].map(|y| at(DVec3::new(1., y, 1.)));
    let edges = [(column[0], column[1]), (column[1], column[2])];
    for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
        let settings = EdgeBevelSettings {
            width: INSET,
            rows: 1,
            depth: 100.,
            chamfer: false,
            options: EdgeBevelOptions {
                shape,
                ..Default::default()
            },
        };
        let mesh = edge_bevel_with(&cube, &edges, &settings, None)
            .unwrap()
            .mesh;
        mesh.validate().unwrap();
        assert_closed(&mesh);
        for q in mesh.vertices.iter() {
            assert!(
                [-1., 0., 1.].iter().any(|y| (q.y - y).abs() < 1e-9),
                "{shape:?}: a point at {q} is off the cube's own levels"
            );
        }
        let cut = [
            DVec3::new(1. - INSET, 0., 1.),
            DVec3::new(1., 0., 1.),
            DVec3::new(1., 0., 1. - INSET),
        ];
        for p in cut {
            let n = mesh.vertices.iter().filter(|q| q.distance(p) < 1e-9);
            assert_eq!(n.count(), 1, "{shape:?}: the cut at {p}");
        }
    }
}
