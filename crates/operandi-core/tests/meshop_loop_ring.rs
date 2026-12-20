//! Select Loop and Select Ring selection rows (`loop.selop.item`,
//! `ring.selop.item`; meshops full pass 2026-12-16, MFP-01), on a 5 x 5
//! grid of quads.
use glam::dvec3;
use operandi_core::meshop_selection::{Blend, SelKind, SelOp, resolve};
use operandi_core::meshop_types::SelElement;
use operandi_core::{Face, Mesh};

const N: u32 = 5;

/// A flat N x N grid of quads; polygon (i, j) is number j * N + i, point
/// (i, j) is j * (N + 1) + i.
fn grid() -> Mesh {
    let w = N + 1;
    let vertices = (0..w * w)
        .map(|k| dvec3(f64::from(k % w), 0., f64::from(k / w)))
        .collect();
    let faces: Vec<Face> = (0..N * N)
        .map(|k| {
            let (i, j) = (k % N, k / N);
            let a = j * w + i;
            Face {
                vertices: vec![a, a + 1, a + w + 1, a + w],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}
fn index(text: &str) -> SelOp {
    SelOp::new(SelKind::Index {
        index: text.into(),
        made_on: None,
    })
}
fn looped() -> SelOp {
    SelOp::new(SelKind::Loop {})
}
fn ringed() -> SelOp {
    SelOp::new(SelKind::Ring {})
}
fn picked(rows: &[SelOp], m: &Mesh, el: SelElement) -> Vec<u32> {
    resolve(rows, m, el).unwrap().unwrap_or_default()
}
/// Edge number of points a-b.
fn edge(m: &Mesh, a: u32, b: u32) -> u32 {
    m.edges()
        .iter()
        .position(|&e| e == (a.min(b), a.max(b)))
        .unwrap() as u32
}
/// The points of the grid line z = `row`.
fn row_points(row: u32) -> Vec<u32> {
    (0..=N).map(|i| row * (N + 1) + i).collect()
}
/// The edges along the grid line z = `row`.
fn row_edges(m: &Mesh, row: u32) -> Vec<u32> {
    let p = row_points(row);
    let mut out: Vec<u32> = p.windows(2).map(|w| edge(m, w[0], w[1])).collect();
    out.sort_unstable();
    out
}

#[test]
fn loop_and_ring_save_under_the_reference_ids_and_start_on_override() {
    for (op, id) in [(looped(), "loop.selop.item"), (ringed(), "ring.selop.item")] {
        let text = serde_json::to_string(&op).unwrap();
        assert!(text.contains(id), "{text}");
        assert_eq!(op.blend, Blend::Override);
        let back: SelOp = serde_json::from_str(&text).unwrap();
        assert_eq!(back, op);
    }
    let menu = SelKind::menu();
    assert!(
        menu.iter()
            .any(|(label, k)| *label == "Select Loop" && *k == SelKind::Loop {})
    );
    assert!(
        menu.iter()
            .any(|(label, k)| *label == "Select Ring" && *k == SelKind::Ring {})
    );
    assert_eq!(SelKind::Loop {}.label(), "Select Loop");
    assert_eq!(SelKind::Ring {}.label(), "Select Ring");
}

#[test]
fn edge_loop_row_walks_the_whole_grid_line() {
    let m = grid();
    let seed = edge(&m, 2 * (N + 1) + 2, 2 * (N + 1) + 3);
    let got = picked(&[index(&seed.to_string()), looped()], &m, SelElement::Edge);
    assert_eq!(got, row_edges(&m, 2));
}

#[test]
fn edge_ring_row_crosses_the_strip() {
    let m = grid();
    // A horizontal edge of row 2: its ring is the five edges straight
    // above and below it, one per grid line.
    let seed = edge(&m, 2 * (N + 1) + 2, 2 * (N + 1) + 3);
    let got = picked(&[index(&seed.to_string()), ringed()], &m, SelElement::Edge);
    let mut want: Vec<u32> = (0..=N)
        .map(|j| edge(&m, j * (N + 1) + 2, j * (N + 1) + 3))
        .collect();
    want.sort_unstable();
    assert_eq!(got, want);
}

#[test]
fn polygon_loop_row_from_two_neighbours_runs_across_the_grid() {
    let m = grid();
    // Polygons 11 and 12 sit side by side in row 2: their loop is the row.
    let got = picked(&[index("11,12"), looped()], &m, SelElement::Polygon);
    assert_eq!(got, (10..15).collect::<Vec<_>>());
}

#[test]
fn point_loop_row_follows_the_edge_between_two_points() {
    let m = grid();
    let a = 2 * (N + 1) + 2;
    let got = picked(
        &[index(&format!("{a},{}", a + 1)), looped()],
        &m,
        SelElement::Point,
    );
    assert_eq!(got, row_points(2));
}

#[test]
fn ring_on_polygons_passes_the_selection_through() {
    let m = grid();
    let got = picked(&[index("12"), ringed()], &m, SelElement::Polygon);
    assert_eq!(got, vec![12]);
}

#[test]
fn nothing_below_gives_nothing() {
    let m = grid();
    for el in [SelElement::Polygon, SelElement::Edge, SelElement::Point] {
        assert!(picked(&[looped()], &m, el).is_empty());
        assert!(picked(&[ringed()], &m, el).is_empty());
    }
}

#[test]
fn a_lone_point_has_no_loop_and_stays() {
    let m = grid();
    let a = 2 * (N + 1) + 2;
    let got = picked(&[index(&a.to_string()), looped()], &m, SelElement::Point);
    assert_eq!(got, vec![a]);
}
