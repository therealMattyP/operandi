//! Edge Bevel's Even Width (the maintainer, 2027-01-02): each strip keeps
//! the typed width right up to a corner, whatever the corner's angle.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.1;

fn mesh_of(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let polygon = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(polygon).collect();
    Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    }
}

/// A prism standing on `outline` (counter-clockwise from above), its top at
/// 1. Returns it with the top's edges.
fn prism(outline: &[(f64, f64)]) -> (Mesh, Vec<(u32, u32)>) {
    let n = outline.len() as u32;
    let at = |y: f64| outline.iter().map(move |&(x, z)| DVec3::new(x, y, -z));
    let mut polygons = vec![(0..n).rev().collect(), (n..2 * n).collect()];
    polygons.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![i, j, n + j, n + i]
    }));
    let edge = |i: u32| {
        let (a, b) = (n + i, n + (i + 1) % n);
        (a.min(b), a.max(b))
    };
    let mesh = mesh_of(at(0.).chain(at(1.)).collect(), polygons);
    (mesh, (0..n).map(edge).collect())
}

fn wedge() -> (Mesh, Vec<(u32, u32)>) {
    prism(&[(0., 0.), (3., 0.), (0., 1.)])
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], rows: u32, options: EdgeBevelOptions) -> Mesh {
    let settings = EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer: false,
        options,
    };
    let out = edge_bevel_with(m, edges, &settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

fn even() -> EdgeBevelOptions {
    EdgeBevelOptions {
        even_width: true,
        ..Default::default()
    }
}

/// How far the new points on the flat top lie from the nearest top edge's
/// line, the least and the most.
fn widths_on_top(m: &Mesh, edges: &[(u32, u32)], out: &Mesh) -> (f64, f64) {
    let from_edge = |q: DVec3, &(a, b): &(u32, u32)| {
        let (a, b) = (m.vertices[a as usize], m.vertices[b as usize]);
        (q - a).cross((b - a).normalize()).length()
    };
    let used: std::collections::BTreeSet<u32> =
        out.faces.iter().flat_map(|f| f.vertices.clone()).collect();
    let top: Vec<f64> = used
        .iter()
        .map(|&v| out.vertices[v as usize])
        .filter(|q| (q.y - 1.).abs() < 1e-9)
        .map(|q| {
            edges
                .iter()
                .map(|e| from_edge(q, e))
                .fold(f64::MAX, f64::min)
        })
        .collect();
    let least = top.iter().copied().fold(f64::MAX, f64::min);
    (least, top.iter().copied().fold(0., f64::max))
}

#[test]
fn strips_keep_the_typed_width_at_sharp_corners() {
    let (m, edges) = wedge();
    let (least, most) = widths_on_top(&m, &edges, &bevel(&m, &edges, 1, even()));
    assert!((least - INSET).abs() < 1e-9 && (most - INSET).abs() < 1e-9);
    // Off, the sharp corner's point is nearer.
    let off = bevel(&m, &edges, 1, Default::default());
    assert!(widths_on_top(&m, &edges, &off).0 < 0.5 * INSET);
}

#[test]
fn square_corners_are_the_same_either_way() {
    let (m, edges) = prism(&[(0., 0.), (2., 0.), (2., 1.), (0., 1.)]);
    for edges in [edges, m.edges()] {
        for rows in [1, 2, 3, 4] {
            let (on, off) = (
                bevel(&m, &edges, rows, even()),
                bevel(&m, &edges, rows, Default::default()),
            );
            assert_eq!(on.faces.len(), off.faces.len());
            for (a, b) in on.vertices.iter().zip(off.vertices.iter()) {
                assert!(a.distance(*b) < 1e-9, "{rows} rows: {a} {b}");
            }
        }
    }
}

/// All the edges, rounded: no polygon of the corners turns inward, in any
/// Edge Shape and Mitering Style the panel offers.
#[test]
fn corners_of_a_wedge_stay_outside_in_no_place() {
    let (m, _) = prism(&[(0., 0.), (2., 0.), (0.3, 1.5)]);
    let middle = m.vertices.iter().sum::<DVec3>() / m.vertices.len() as f64;
    for corner in [
        CornerPattern::Balanced,
        CornerPattern::NoMitering,
        CornerPattern::Uniform,
        CornerPattern::Pinch,
    ] {
        for shape in [EdgeBevelShape::Round, EdgeBevelShape::Square] {
            for rows in [1, 2, 3, 4] {
                let options = EdgeBevelOptions {
                    corner,
                    shape,
                    ..even()
                };
                let out = bevel(&m, &m.edges(), rows, options);
                for f in out.faces.iter() {
                    let at = |i: usize| out.vertices[f.vertices[i] as usize];
                    let normal: DVec3 = (1..f.vertices.len() - 1)
                        .map(|i| (at(i) - at(0)).cross(at(i + 1) - at(0)))
                        .sum();
                    let outward = at(0) - middle;
                    assert!(
                        normal.dot(outward) > -1e-9,
                        "{corner:?} {shape:?} {rows}: {:?}",
                        f.vertices
                    );
                }
            }
        }
    }
}

/// An older tool memory has no Even Width: the tool still starts with it on.
/// The measured defaults stay off.
#[test]
fn the_tool_starts_with_it_on() {
    assert!(EdgeBevelPreset::default().options.even_width);
    assert!(!EdgeBevelOptions::default().even_width);
    let mut saved = serde_json::to_value(EdgeBevelPreset::default()).unwrap();
    let options = saved["options"].as_object_mut().unwrap();
    options.remove("even_width").unwrap();
    let read: EdgeBevelPreset = serde_json::from_value(saved).unwrap();
    assert!(read.options.even_width);
}
