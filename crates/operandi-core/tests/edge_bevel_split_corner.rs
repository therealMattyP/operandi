//! Edge Bevel and Edge Chamfer of one edge ending at a corner that extra
//! edges run into (issue #3212: the old corner stuck out past the round).
//! Flat tops follow the measured rules CSP-01..03 and CSP-20. Tops bent at
//! the extra edge come out as clean, on purpose (the maintainer,
//! 2027-01-01): the reference keeps the old corner there from two segments
//! on (CSP-10), and at every segment count with Edge Chamfer (CSP-21).
use glam::{DVec2, DVec3};
use operandi_core::*;

const WIDTH: f64 = 0.1;
/// The bevelled edge, from its foot up to the corner with the extra edges.
const EDGE: (u32, u32) = (3, 7);
const CORNER: DVec3 = DVec3::new(-0.5, 0.5, 0.5);
/// The strip's two outer points at the top, on the edges to 6 and to 4.
const S1: DVec3 = DVec3::new(-0.4, 0.5, 0.5);
const S2: DVec3 = DVec3::new(-0.5, 0.5, 0.4);

/// A 1 m cube whose top is split into triangles from corner 7, with UVs (each
/// point's x and z). `rise` lifts the top's far corner 5; with `two` there is a
/// second extra edge, to a point halfway along 5–6.
fn split_top(rise: f64, two: bool) -> Mesh {
    let mut points: Vec<DVec3> = [-0.5, 0.5]
        .into_iter()
        .flat_map(|y| [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|q| (q, y)))
        .map(|((x, z), y)| DVec3::new(x, y, z))
        .collect();
    points[5].y += rise;
    let mut polygons = vec![
        vec![0, 1, 2, 3],
        vec![0, 4, 5, 1],
        vec![2, 6, 7, 3],
        vec![3, 7, 4, 0],
        vec![7, 5, 4],
    ];
    if two {
        points.push(DVec3::new(0.5, 0.5 + rise / 2., 0.));
        polygons.extend([vec![1, 5, 8, 6, 2], vec![7, 6, 8], vec![7, 8, 5]]);
    } else {
        polygons.extend([vec![1, 5, 6, 2], vec![7, 6, 5]]);
    }
    let uvs = (polygons.iter())
        .map(|f| f.iter().map(|&v| Some(seen_from_above(points[v as usize]))))
        .map(Iterator::collect)
        .collect();
    let face = |vertices: Vec<u32>| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(face).collect();
    let mut mesh = Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    };
    mesh.uv_maps.insert("Texture".into(), uvs);
    mesh.validate().unwrap();
    mesh
}

fn seen_from_above(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

fn settings(width: f64, rows: u32, chamfer: bool) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions::default(),
    }
}

/// The bevelled mesh, checked: valid, closed, and no polygon without area.
fn bevel(mesh: &Mesh, settings: &EdgeBevelSettings, what: &str) -> Mesh {
    let made = edge_bevel_with(mesh, &[EDGE], settings, None)
        .unwrap_or_else(|e| panic!("{what}: {e}"))
        .mesh;
    made.validate().unwrap_or_else(|e| panic!("{what}: {e}"));
    let mut ways = std::collections::BTreeSet::new();
    for f in made.faces.iter() {
        let n = f.vertices.len();
        for i in 0..n {
            let way = (f.vertices[i], f.vertices[(i + 1) % n]);
            assert!(ways.insert(way), "{what}: {way:?} twice one way");
        }
        assert!(normal(&made, f).length() > 1e-9, "{what}: no area");
    }
    assert!(
        ways.iter().all(|&(a, b)| ways.contains(&(b, a))),
        "{what}: an open edge"
    );
    made
}

/// Twice the polygon's area, along the way it faces.
fn normal(mesh: &Mesh, f: &Face) -> DVec3 {
    let p = |i: usize| mesh.vertices[f.vertices[i % f.vertices.len()] as usize];
    (0..f.vertices.len()).map(|i| p(i).cross(p(i + 1))).sum()
}

/// The point at `at`, if there is exactly one.
fn point(mesh: &Mesh, at: DVec3) -> Option<u32> {
    let mut here = (0..mesh.vertices.len()).filter(|&i| mesh.vertices[i].distance(at) < 1e-9);
    let found = here.next()? as u32;
    assert!(here.next().is_none(), "two points at {at}");
    Some(found)
}

/// Where the extra edge to point `to` ends: the Inset along it (CSP-02).
fn slid(mesh: &Mesh, to: usize, width: f64) -> DVec3 {
    CORNER + (mesh.vertices[to] - CORNER).normalize() * width
}

/// The corner is clean: gone, one polygon closes the opening and faces up, and
/// each extra edge ends the Inset along itself (CSP-01..03).
fn assert_closed_by_one_polygon(before: &Mesh, made: &Mesh, two: bool, rows: u32, what: &str) {
    assert_eq!(point(made, CORNER), None, "{what}: the spike");
    let mut ends = vec![S1, slid(before, 5, WIDTH), S2];
    if two {
        ends.insert(1, slid(before, 8, WIDTH));
    }
    let ends: Vec<u32> = ends
        .into_iter()
        .map(|q| point(made, q).unwrap_or_else(|| panic!("{what}: no point at {q}")))
        .collect();
    let closing: Vec<&Face> = made
        .faces
        .iter()
        .filter(|f| ends.iter().all(|id| f.vertices.contains(id)))
        .collect();
    assert_eq!(closing.len(), 1, "{what}: one closing polygon");
    assert_eq!(closing[0].vertices.len(), ends.len() + rows as usize - 1);
    assert!(normal(made, closing[0]).y > 0., "{what}: it faces up");
}

const RISES: [f64; 5] = [0., 0.02, -0.02, 0.2, -0.2];

#[test]
fn edge_bevel_leaves_no_spike_on_a_flat_or_bent_top() {
    for rise in RISES {
        for two in [false, true] {
            for rows in [1, 2, 6] {
                let what = format!("rise {rise}, two {two}, {rows} segments");
                let before = split_top(rise, two);
                let made = bevel(&before, &settings(WIDTH, rows, false), &what);
                assert_closed_by_one_polygon(&before, &made, two, rows, &what);
            }
        }
    }
}

#[test]
fn edge_chamfer_leaves_no_spike_on_a_bent_top() {
    for rise in RISES.into_iter().filter(|&r| r != 0.) {
        for two in [false, true] {
            for rows in [1, 2] {
                let what = format!("rise {rise}, two {two}, {rows} segments");
                let before = split_top(rise, two);
                let made = bevel(&before, &settings(WIDTH, rows, true), &what);
                assert_closed_by_one_polygon(&before, &made, two, rows, &what);
            }
        }
    }
}

/// CSP-20: on a flat top Edge Chamfer adds no closing polygon; the extra edge
/// ends at the strip's outer point S2.
#[test]
fn edge_chamfer_on_a_flat_top_ends_the_extra_edge_on_the_strip() {
    for rows in [1, 2] {
        let what = format!("{rows} segments");
        let before = split_top(0., false);
        let made = bevel(&before, &settings(WIDTH, rows, true), &what);
        assert_eq!(point(&made, CORNER), None, "{what}");
        assert_eq!(made.faces.len(), before.faces.len() + rows as usize);
        let corners = [before.vertices[5], before.vertices[4], S2].map(|q| point(&made, q));
        assert!(
            made.faces.iter().any(|f| f.vertices.len() == 3
                && corners.iter().all(|c| f.vertices.contains(&c.unwrap()))),
            "{what}: the triangle 5, 4, S2"
        );
    }
}

/// Every polygon of the new top, the closing one too, keeps its UVs: each
/// corner's is still its point seen from above. (One segment: a round's
/// middle points keep their measured UVs, halfway between its sides.)
#[test]
fn the_top_keeps_its_uvs() {
    let cases = [(0., false), (0., true), (0.2, false), (0.2, true)];
    for ((rise, chamfer), two) in cases.into_iter().flat_map(|c| [(c, false), (c, true)]) {
        let made = bevel(&split_top(rise, two), &settings(WIDTH, 1, chamfer), "uv");
        let mut tops = 0;
        for (f, uvs) in made.faces.iter().zip(made.uv_maps["Texture"].iter()) {
            let up = normal(&made, f).normalize().y > 0.8;
            let points = || f.vertices.iter().map(|&v| made.vertices[v as usize]);
            if !up || points().any(|p| p.y < 0.) {
                continue;
            }
            tops += 1;
            for (p, uv) in points().zip(uvs) {
                let uv = uv.unwrap_or_else(|| panic!("{rise} {chamfer}: no UV at {p}"));
                let off = uv.distance(seen_from_above(p));
                assert!(off < 1e-6, "{rise} {chamfer}: {uv} at {p}");
            }
        }
        // Edge Chamfer on a flat top has no closing polygon.
        let closing = usize::from(!(chamfer && rise == 0.));
        assert_eq!(tops, 2 + usize::from(two) + closing, "{rise} {chamfer}");
    }
}

/// An extra edge too short for its new point never makes the bevel refuse:
/// the corner then closes as it did before.
#[test]
fn a_short_extra_edge_still_bevels() {
    for (rise, rows) in [(0., 2), (0.02, 2), (0.02, 6)] {
        let mut mesh = split_top(rise, false);
        // The far corner of the top comes close to the bevelled corner.
        mesh.vertices[5] = CORNER + DVec3::new(0.15, rise, -0.15);
        mesh.vertices[1] = DVec3::new(-0.35, -0.5, 0.35);
        for chamfer in [false, true] {
            bevel(&mesh, &settings(0.3, rows, chamfer), "short");
        }
    }
}
