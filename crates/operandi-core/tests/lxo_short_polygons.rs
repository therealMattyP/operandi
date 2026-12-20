//! #1145: a polygon the file stores with fewer than three points no longer
//! fails the whole LXO import. One or two points come in as open lines
//! (they keep their points and tags); a polygon with no points is skipped.
//! Both are named in the import notes.
//!
//! The file is written by this test from the format's layout; no saved
//! scenes are used.
use operandi_core::{PolygonRepresentation, lxo};

fn text(out: &mut Vec<u8>, s: &str) {
    let start = out.len();
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    if (out.len() - start) % 2 == 1 {
        out.push(0);
    }
}
fn u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn f32(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&(v as f32).to_be_bytes());
}
fn chunk(body: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    body.extend_from_slice(id);
    u32(body, data.len() as u32);
    body.extend_from_slice(data);
    if data.len() % 2 == 1 {
        body.push(0);
    }
}

/// A one-mesh scene: a quad, then the polygons in `extra` (point lists)
/// in the same POLS chunk, every polygon tagged with material "Paint".
fn scene(extra: &[&[u16]]) -> Vec<u8> {
    scene_with(extra, false)
}

/// Same, with the extra polygons as one POLS chunk of Hermite curves
/// (a count, a flags word and the points each) instead of faces.
fn scene_with(extra: &[&[u16]], hermite: bool) -> Vec<u8> {
    let mut b = Vec::new();
    let mut d = Vec::new();
    u32(&mut d, 16);
    u32(&mut d, 0);
    text(&mut d, "Test writer");
    chunk(&mut b, b"VRSN", &d);
    let mut d = Vec::new();
    u32(&mut d, 2);
    chunk(&mut b, b"ENCO", &d);
    let mut d = Vec::new();
    text(&mut d, "Paint");
    chunk(&mut b, b"TAGS", &d);
    let mut d = Vec::new();
    u16(&mut d, 0);
    u16(&mut d, 0);
    for _ in 0..3 {
        f32(&mut d, 0.);
    }
    text(&mut d, "Sheet");
    u16(&mut d, 0xffff);
    f32(&mut d, 0.);
    f32(&mut d, 0.);
    d.extend_from_slice(&[0; 36]);
    u32(&mut d, 10);
    chunk(&mut b, b"LAYR", &d);
    let mut d = Vec::new();
    for p in [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]] {
        for c in p {
            f32(&mut d, c);
        }
    }
    chunk(&mut b, b"PNTS", &d);
    let mut d = b"FACE".to_vec();
    let polygons: Vec<&[u16]> = if hermite {
        std::iter::once(&[0u16, 3, 2, 1][..]).collect()
    } else {
        std::iter::once(&[0u16, 3, 2, 1][..])
            .chain(extra.iter().copied())
            .collect()
    };
    for points in &polygons {
        u16(&mut d, points.len() as u16);
        for &v in *points {
            u16(&mut d, v);
        }
    }
    chunk(&mut b, b"POLS", &d);
    if hermite {
        let mut h = b"HCRV".to_vec();
        for points in extra {
            u16(&mut h, points.len() as u16);
            u32(&mut h, 0);
            for &v in *points {
                u16(&mut h, v);
            }
        }
        chunk(&mut b, b"POLS", &h);
    }
    let mut d = b"MATR".to_vec();
    for polygon in 0..polygons.len() as u16 {
        u16(&mut d, polygon);
        u16(&mut d, 0);
    }
    chunk(&mut b, b"PTAG", &d);
    let mut d = Vec::new();
    text(&mut d, "mesh");
    text(&mut d, "Sheet");
    u32(&mut d, 10);
    chunk(&mut b, b"ITEM", &d);
    let mut d = Vec::new();
    text(&mut d, "setup");
    text(&mut d, "setup");
    u32(&mut d, 900);
    chunk(&mut b, b"ACTN", &d);
    let mut out = b"FORM".to_vec();
    u32(&mut out, b.len() as u32 + 4);
    out.extend_from_slice(b"LXOB");
    out.extend_from_slice(&b);
    out
}

fn import(bytes: &[u8]) -> lxo::Candidate {
    let mut go = |_: &str| true;
    lxo::parse(bytes, &mut lxo::Control::new(&mut go)).expect("imports")
}

#[test]
fn one_and_two_point_polygons_import_as_lines() {
    let c = import(&scene(&[&[0, 2], &[1]]));
    let mesh = &c.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 3, "nothing is dropped");
    assert_eq!(mesh.faces[1].vertices, vec![0, 2]);
    assert_eq!(mesh.faces[2].vertices, vec![1]);
    let line = PolygonRepresentation::Polyline {
        closed: false,
        curve: operandi_core::CurveKind::Line,
    };
    assert_eq!(
        mesh.attributes.representations[0],
        PolygonRepresentation::Face
    );
    assert_eq!(mesh.attributes.representations[1], line);
    assert_eq!(mesh.attributes.representations[2], line);
    assert_eq!(mesh.faces[1].material_label.as_deref(), Some("Paint"));
    assert!(
        mesh.attributes.degenerate_faces.is_empty(),
        "lines aren't degenerate"
    );
    assert!(mesh.validate().is_ok());
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n.contains("2 polygon(s) with only one or two points imported as lines")),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn a_polygon_with_no_points_is_skipped_and_named() {
    let c = import(&scene(&[&[], &[0, 1, 2]]));
    let mesh = &c.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 2, "the empty polygon is left out");
    assert_eq!(mesh.faces[1].vertices.len(), 3);
    assert_eq!(mesh.faces[1].material_label.as_deref(), Some("Paint"));
    assert!(mesh.validate().is_ok());
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n.contains("1 polygon(s) that can't be read were skipped")),
        "{:?}",
        c.report.notes
    );
}

/// #1195: a line from a point to itself (or one that revisits a point)
/// imports, marked degenerate, instead of failing the file with
/// "Invalid face".
#[test]
fn a_line_that_repeats_a_point_imports() {
    let c = import(&scene(&[&[1, 1]]));
    let mesh = &c.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 2, "nothing is dropped");
    assert!(mesh.attributes.degenerate_faces.contains(&1));
    assert!(mesh.validate().is_ok());
}

/// #1195 (the reporter's file): a closed Hermite curve stores its first
/// point again as its last. It imports as a curve, marked degenerate,
/// instead of failing the whole file with "Invalid face 0".
#[test]
fn a_closed_curve_that_ends_on_its_first_point_imports() {
    let c = import(&scene_with(&[&[0, 1, 2, 3, 0]], true));
    let mesh = &c.scene.items[0].mesh;
    let curve = mesh
        .faces
        .iter()
        .position(|f| f.vertices == vec![0, 1, 2, 3, 0])
        .expect("the curve is kept");
    assert!(mesh.is_polyline(curve));
    assert!(mesh.attributes.degenerate_faces.contains(&(curve as u32)));
    assert!(mesh.validate().is_ok());
}
