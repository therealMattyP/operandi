//! Edge Bevel's Mitering Offset wraps the strip's ends (EBM-01..05,
//! research 2026-12-11): the offset edges form one closed ring around the
//! bevelled area, across the end polygons too, and a bevelled edge ending
//! at a corner cuts that corner off the end polygon (no triangle cap).
//! Reference: a 1 m cube, one edge, Inset 0.109, Mitering Offset 0.061.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.109;
const MITERING: f64 = 0.061;

/// How the end polygon at the bevelled edge's +y end is made.
#[derive(Clone, Copy)]
enum EndFace {
    Square,
    /// Split into two triangles by the diagonal that misses the bevelled
    /// edge's end point.
    Triangles,
}

/// A 1 m cube and its edge at x = z = 0.5 (running along y).
fn cube(end: EndFace) -> (Mesh, (u32, u32)) {
    let mut mesh = primitive::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let v = mesh.vertices.clone();
    let edge = mesh
        .edges()
        .into_iter()
        .find(|&(a, b)| {
            let (p, q) = (v[a as usize], v[b as usize]);
            p.x > 0. && q.x > 0. && p.z > 0. && q.z > 0.
        })
        .unwrap();
    if let EndFace::Triangles = end {
        let f = (0..mesh.faces.len())
            .find(|&f| mesh.faces[f].vertices.iter().all(|&i| v[i as usize].y > 0.))
            .unwrap();
        let vs = mesh.faces[f].vertices.clone();
        let corner = vs
            .iter()
            .position(|&i| v[i as usize].x > 0. && v[i as usize].z > 0.)
            .unwrap();
        let k = (corner + 1) % 4;
        let mut other = mesh.faces[f].clone();
        mesh.faces[f].vertices = vec![vs[k], vs[(k + 1) % 4], vs[(k + 2) % 4]];
        other.vertices = vec![vs[(k + 2) % 4], vs[(k + 3) % 4], vs[k]];
        mesh.faces.push(other);
    }
    (mesh, edge)
}

fn bevel(end: EndFace, mitering: f64, rows: u32) -> Mesh {
    let (mesh, edge) = cube(end);
    let settings = EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            support: mitering,
            ..Default::default()
        },
    };
    edge_bevel_with(&mesh, &[edge], &settings, None)
        .unwrap()
        .mesh
}

/// Points, polygons, and polygon counts by side count (index 3 = triangles).
fn counts(mesh: &Mesh) -> (usize, usize, [usize; 6]) {
    let mut sizes = [0; 6];
    for face in &mesh.faces {
        sizes[face.vertices.len().min(5)] += 1;
    }
    (mesh.vertices.len(), mesh.faces.len(), sizes)
}

fn assert_flat(mesh: &Mesh) {
    for (f, face) in mesh.faces.iter().enumerate() {
        let p: Vec<DVec3> = face
            .vertices
            .iter()
            .map(|&i| mesh.vertices[i as usize])
            .collect();
        let n = mesh.normal(f);
        for q in &p {
            assert!(
                (*q - p[0]).dot(n).abs() < 1e-9,
                "polygon {f} is twisted: {p:?}"
            );
        }
    }
}

#[test]
fn reference_counts_square_ends() {
    // Case B: no mitering, Segments 1: 5 quads, 2 pentagons.
    let out = bevel(EndFace::Square, 0., 1);
    assert_eq!(counts(&out), (10, 7, [0, 0, 0, 0, 5, 2]));
    // Case A: mitering, Segments 1: 9 quads, 2 pentagons.
    let out = bevel(EndFace::Square, MITERING, 1);
    assert_flat(&out);
    assert_eq!(counts(&out), (14, 11, [0, 0, 0, 0, 9, 2]));
    // Case C: mitering, Round Level 1: 8 quads, 4 pentagons.
    let out = bevel(EndFace::Square, MITERING, 2);
    assert_flat(&out);
    assert_eq!(counts(&out), (16, 12, [0, 0, 0, 0, 8, 4]));
}

#[test]
fn reference_counts_triangle_end() {
    // Case E: the triangle at the bevel's end becomes a quad.
    let out = bevel(EndFace::Triangles, 0., 1);
    assert_eq!(counts(&out), (10, 8, [0, 0, 0, 1, 6, 1]));
    // Case D: and mitering adds its band in it.
    let out = bevel(EndFace::Triangles, MITERING, 1);
    assert_flat(&out);
    assert_eq!(counts(&out), (14, 12, [0, 0, 0, 1, 10, 1]));
}

#[test]
fn offset_edges_close_into_a_ring_across_the_ends() {
    let out = bevel(EndFace::Square, MITERING, 1);
    let far = 0.5 - INSET - MITERING;
    let at = |q: DVec3| {
        out.vertices
            .iter()
            .position(|p| p.distance(q) < 1e-9)
            .unwrap_or_else(|| panic!("no point at {q:?}")) as u32
    };
    let edges: std::collections::BTreeSet<(u32, u32)> = out.edges().into_iter().collect();
    let has = |a: DVec3, b: DVec3| {
        let (a, b) = (at(a), at(b));
        edges.contains(&(a.min(b), a.max(b)))
    };
    for y in [-0.5, 0.5] {
        // Across each end polygon, from one side's offset point to the other.
        assert!(has(DVec3::new(far, y, 0.5), DVec3::new(0.5, y, far)));
        // The band in the end polygon: the bevel's end edge and the offset
        // edge, one quad.
        let band = [
            at(DVec3::new(far, y, 0.5)),
            at(DVec3::new(0.5 - INSET, y, 0.5)),
            at(DVec3::new(0.5, y, 0.5 - INSET)),
            at(DVec3::new(0.5, y, far)),
        ];
        assert!(
            out.faces
                .iter()
                .any(|f| f.vertices.len() == 4 && band.iter().all(|p| f.vertices.contains(p))),
            "no band quad at y = {y}"
        );
    }
    // Along each side, the full length.
    assert!(has(DVec3::new(far, -0.5, 0.5), DVec3::new(far, 0.5, 0.5)));
    assert!(has(DVec3::new(0.5, -0.5, far), DVec3::new(0.5, 0.5, far)));
}

/// Three sides of a square bevelled wide: the rows across the back
/// polygon from its two ends would cross, so it keeps none, and the
/// Mitering Offset still applies (the panel's arrows kept working).
#[test]
fn rows_that_would_cross_in_an_end_polygon_are_left_out() {
    let cube = primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap();
    let v = &cube.vertices;
    let edges: Vec<(u32, u32)> = cube
        .edges()
        .into_iter()
        .filter(|&(a, b)| {
            let m = (v[a as usize] + v[b as usize]) / 2.;
            m.y > 0.9 && m.z > -0.9
        })
        .collect();
    for support in [0.4, 0.45, 0.6, 0.8] {
        let settings = EdgeBevelSettings {
            width: 0.56,
            rows: 1,
            depth: 100.,
            chamfer: false,
            options: EdgeBevelOptions {
                support,
                ..Default::default()
            },
        };
        let out = edge_bevel_with(&cube, &edges, &settings, None)
            .unwrap_or_else(|e| panic!("mitering {support}: {e}"));
        out.mesh.validate().unwrap();
        assert_flat(&out.mesh);
    }
}
