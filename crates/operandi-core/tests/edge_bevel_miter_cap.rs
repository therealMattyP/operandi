//! Edge Bevel at a corner where four or more polygons meet (EBV-01..06,
//! research 2026-12-11): the strip's end closes with a cap polygon (a
//! triangle at four polygons, a quad at five), and with Mitering Offset on
//! the offset ring also goes round the cap: one band in each polygon
//! bordering it, the cap itself unchanged. Reference: Inset 0.109, Round
//! Level 0, Mitering Offset 0.061, the bevelled edge from P = (0.5, 0.5,
//! 0.5) straight down.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.109;
const MITERING: f64 = 0.061;

/// Bottom square 0..3, then P (4), Q (5, the far top corner), R and S
/// (6, 7, the top corners beside P, a little lower) and M (8, on the back
/// edge between R and Q, a little higher).
const POINTS: [[f64; 3]; 9] = [
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [0.5, -0.5, 0.5],
    [-0.5, -0.5, 0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, -0.5],
    [0.5, 0.35, -0.5],
    [-0.5, 0.35, 0.5],
    [0., 0.55, -0.5],
];
/// The bevelled edge: P straight down.
const EDGE: (u32, u32) = (2, 4);

/// The polygons, each wound outward (the solid's centre is inside).
fn solid(points: &[[f64; 3]], faces: &[&[u32]]) -> Mesh {
    let mut m = Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: faces
            .iter()
            .map(|f| Face {
                vertices: f.to_vec(),
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    };
    for f in 0..m.faces.len() {
        let centre = m.faces[f]
            .vertices
            .iter()
            .map(|&i| m.vertices[i as usize])
            .sum::<DVec3>()
            / m.faces[f].vertices.len() as f64;
        if m.normal(f).dot(centre) < 0. {
            m.faces[f].vertices.reverse();
        }
    }
    m.validate().unwrap();
    m
}

/// V4: the top split by the diagonal P–Q, so P has four polygons.
fn v4() -> Mesh {
    solid(
        &POINTS[..8],
        &[
            &[0, 1, 2, 3],
            &[4, 5, 6],
            &[4, 7, 5],
            &[2, 1, 6, 4],
            &[3, 2, 4, 7],
            &[1, 0, 5, 6],
            &[0, 3, 7, 5],
        ],
    )
}

/// V5: a fan of three triangles from P, so P has five polygons.
fn v5() -> Mesh {
    solid(
        &POINTS,
        &[
            &[0, 1, 2, 3],
            &[4, 8, 6],
            &[4, 5, 8],
            &[4, 7, 5],
            &[2, 1, 6, 4],
            &[3, 2, 4, 7],
            &[1, 0, 5, 8, 6],
            &[0, 3, 7, 5],
        ],
    )
}

fn bevel(mesh: &Mesh, edges: &[(u32, u32)], mitering: f64) -> Mesh {
    let settings = EdgeBevelSettings {
        width: INSET,
        rows: 1,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            support: mitering,
            ..Default::default()
        },
    };
    let out = edge_bevel_with(mesh, edges, &settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

/// Points, polygons, and polygon counts by side count (index 3 =
/// triangles, 5 = five or more sides).
fn counts(mesh: &Mesh) -> (usize, usize, [usize; 6]) {
    let mut sizes = [0; 6];
    for face in &mesh.faces {
        sizes[face.vertices.len().min(5)] += 1;
    }
    (mesh.vertices.len(), mesh.faces.len(), sizes)
}

#[test]
fn four_polygon_corner_ring_goes_round_the_triangle_cap() {
    let mesh = v4();
    assert_eq!(
        counts(&bevel(&mesh, &[EDGE], 0.)),
        (11, 9, [0, 0, 0, 1, 7, 1])
    );
    let out = bevel(&mesh, &[EDGE], MITERING);
    assert_eq!(counts(&out), (16, 14, [0, 0, 0, 1, 12, 1]));
    // An offset point on the diagonal P–Q, Inset + Mitering from P.
    let p = mesh.vertices[4];
    let q = mesh.vertices[5];
    let want = p + (q - p).normalize() * (INSET + MITERING);
    assert!(
        out.vertices.iter().any(|v| v.distance(want) < 1e-9),
        "no offset point on the diagonal at {want}"
    );
}

#[test]
fn five_polygon_corner_ring_goes_round_the_quad_cap() {
    let mesh = v5();
    assert_eq!(
        counts(&bevel(&mesh, &[EDGE], 0.)),
        (13, 10, [0, 0, 0, 0, 8, 2])
    );
    assert_eq!(
        counts(&bevel(&mesh, &[EDGE], MITERING)),
        (19, 16, [0, 0, 0, 0, 14, 2])
    );
}

/// T4: the vertical edge and the diagonal P–Q bevelled; the far end Q
/// (four polygons) gets its own cap, and the ring wraps both strips and it.
#[test]
fn two_strips_and_a_far_cap_share_one_ring() {
    let mesh = v4();
    let edges = [EDGE, (4, 5)];
    assert_eq!(
        counts(&bevel(&mesh, &edges, 0.)),
        (12, 10, [0, 0, 0, 3, 4, 3])
    );
    assert_eq!(
        counts(&bevel(&mesh, &edges, MITERING)),
        (19, 17, [0, 0, 0, 3, 11, 3])
    );
}

/// T3: a cube's vertical edge and the top edge beside it: the strips share
/// one edge (no cap), and the bands meet on a mitre in the front polygon.
#[test]
fn two_strips_at_a_cube_corner_mitre_their_bands() {
    let mut points = POINTS[..8].to_vec();
    points[6][1] = 0.5;
    points[7][1] = 0.5;
    let cube = solid(
        &points,
        &[
            &[0, 1, 2, 3],
            &[4, 6, 5, 7],
            &[2, 1, 6, 4],
            &[3, 2, 4, 7],
            &[1, 0, 5, 6],
            &[0, 3, 7, 5],
        ],
    );
    let edges = [EDGE, (4, 7)];
    assert_eq!(
        counts(&bevel(&cube, &edges, 0.)),
        (11, 8, [0, 0, 0, 0, 6, 2])
    );
    let out = bevel(&cube, &edges, MITERING);
    assert_eq!(counts(&out), (17, 14, [0, 0, 0, 0, 12, 2]));
    // The mitre: from the strips' shared corner to the bands' inset corner.
    let at = |q: [f64; 3]| {
        let q = DVec3::from_array(q);
        out.vertices
            .iter()
            .position(|p| p.distance(q) < 1e-9)
            .unwrap() as u32
    };
    let (a, b) = (at([0.391, 0.391, 0.5]), at([0.33, 0.33, 0.5]));
    assert!(out.edges().contains(&(a.min(b), a.max(b))));
}

/// V4 with the Square shape: the old point stays as the strip's middle
/// point, no cap, and the top bands run up to it.
#[test]
fn square_keeps_the_point_at_a_four_polygon_corner() {
    for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
        let settings = EdgeBevelSettings {
            width: INSET,
            rows: 1,
            depth: 100.,
            chamfer: false,
            options: EdgeBevelOptions {
                support: MITERING,
                shape,
                ..Default::default()
            },
        };
        let out = edge_bevel_with(&v4(), &[EDGE], &settings, None)
            .unwrap()
            .mesh;
        out.validate().unwrap();
        assert_eq!(counts(&out), (17, 14, [0, 0, 0, 0, 12, 2]), "{shape:?}");
        assert!(
            out.vertices
                .iter()
                .any(|p| p.distance(DVec3::splat(0.5)) < 1e-12)
        );
    }
}
