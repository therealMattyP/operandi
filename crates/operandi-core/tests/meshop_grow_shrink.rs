//! Grow / Shrink and Boundary Edges selection rows (BEHAVIOR-MESHOP-
//! SELECTIONS v1.2 MSS-112..116, GitHub #494), on a 5 x 5 grid.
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
fn grow(steps: i32) -> SelOp {
    SelOp::new(SelKind::GrowShrink { steps })
}
fn boundary() -> SelOp {
    SelOp::new(SelKind::BoundaryEdges {})
}
fn picked(rows: &[SelOp], m: &Mesh, el: SelElement) -> Vec<u32> {
    resolve(rows, m, el).unwrap().unwrap()
}
fn list(v: impl IntoIterator<Item = u32>) -> String {
    v.into_iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",")
}
/// The polygons of the 3 x 3 block around the centre.
fn block() -> Vec<u32> {
    (1..4)
        .flat_map(|j| (1..4).map(move |i| j * N + i))
        .collect()
}
/// Edge number of points a-b.
fn edge(m: &Mesh, a: u32, b: u32) -> u32 {
    m.edges()
        .iter()
        .position(|&e| e == (a.min(b), a.max(b)))
        .unwrap() as u32
}

/// MSS-115: polygons grow through shared points (diagonals too).
#[test]
fn polygons_grow_through_points() {
    let m = grid();
    let p = SelElement::Polygon;
    assert_eq!(picked(&[index("12"), grow(1)], &m, p), block());
    assert_eq!(picked(&[index("12"), grow(2)], &m, p).len(), 25);
    assert_eq!(picked(&[index("0"), grow(1)], &m, p).len(), 4);
    // 0 passes the selection through.
    assert_eq!(picked(&[index("12"), grow(0)], &m, p), [12]);
}

/// MSS-115: points grow along edges (a plus, then a diamond); edges
/// through shared end points.
#[test]
fn points_and_edges_grow_along_edges() {
    let m = grid();
    let centre = 3 * (N + 1) + 3;
    let pt = SelElement::Point;
    let one = index(&centre.to_string());
    assert_eq!(picked(&[one.clone(), grow(1)], &m, pt).len(), 5);
    assert_eq!(picked(&[one, grow(2)], &m, pt).len(), 13);
    assert_eq!(picked(&[index("0"), grow(1)], &m, pt).len(), 3);
    // A border edge at the corner: itself, the other corner edge and the
    // two more at its far end.
    let e = edge(&m, 0, 1).to_string();
    assert_eq!(picked(&[index(&e), grow(1)], &m, SelElement::Edge).len(), 4);
}

/// MSS-115/116: shrinking drops what touches an unselected element; the
/// mesh's open border isn't unselected.
#[test]
fn shrink_and_the_border() {
    let m = grid();
    let p = SelElement::Polygon;
    assert_eq!(picked(&[index(&list(block())), grow(-1)], &m, p), [12]);
    assert!(picked(&[index("12"), grow(-1)], &m, p).is_empty());
    let all_polys = list(0..N * N);
    for steps in [-1, -2] {
        assert_eq!(picked(&[index(&all_polys), grow(steps)], &m, p).len(), 25);
        let all_points = list(0..(N + 1) * (N + 1));
        let pts = picked(&[index(&all_points), grow(steps)], &m, SelElement::Point);
        assert_eq!(pts.len(), 36);
    }
}

/// MSS-114/91: it works on the rows below and blends like any row; with
/// nothing below it picks nothing.
#[test]
fn it_reads_the_rows_below_and_blends() {
    let m = grid();
    let p = SelElement::Polygon;
    let sub = SelOp {
        blend: Blend::Subtract,
        ..grow(1)
    };
    assert!(picked(&[index("12"), sub], &m, p).is_empty());
    let over = SelOp {
        blend: Blend::Override,
        ..grow(1)
    };
    assert_eq!(picked(&[index("12"), over], &m, p).len(), 9);
    assert!(picked(&[grow(1)], &m, p).is_empty(), "nothing below");
}

/// MSS-112: the outline of the polygons below: 1 polygon 4 edges, two
/// side by side 6, a 2 x 2 block 8; and MSS-111's recipe (Convert from
/// Polygons, then Boundary Edges Subtract) leaves a 2 x 2 block's 4
/// inner edges.
#[test]
fn boundary_edges_outline_the_region() {
    let m = grid();
    let e = SelElement::Edge;
    let as_polys = |s: SelOp| SelOp {
        convert: Some(SelElement::Polygon),
        ..s
    };
    let two_by_two = "6,7,11,12";
    for (polys, outline) in [("12", 4), ("11,12", 6), (two_by_two, 8)] {
        let got = picked(&[as_polys(index(polys)), boundary()], &m, e);
        assert_eq!(got.len(), outline, "{polys}");
    }
    // A corner polygon's mesh-border edges count too.
    assert_eq!(picked(&[as_polys(index("0")), boundary()], &m, e).len(), 4);
    let sub = SelOp {
        blend: Blend::Subtract,
        ..boundary()
    };
    let inner = picked(&[as_polys(index(two_by_two)), sub], &m, e);
    assert_eq!(inner.len(), 4);
    // On a polygon op the outline hands over the polygons whose edges
    // are all on it (MSS-110): a lone polygon is its own outline.
    let p = SelElement::Polygon;
    assert_eq!(picked(&[index("12"), boundary()], &m, p), [12]);
    assert!(picked(&[index(two_by_two), boundary()], &m, p).is_empty());
    // On a point op: the outline's points (every point stands for the
    // whole grid; its border has 20 points).
    let all_points = list(0..(N + 1) * (N + 1));
    let got = picked(&[index(&all_points), boundary()], &m, SelElement::Point);
    assert_eq!(got.len(), 20);
}

/// Both kinds save and read back, and the menu offers them.
#[test]
fn they_round_trip_and_are_in_the_menu() {
    for op in [grow(-3), boundary()] {
        let text = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<SelOp>(&text).unwrap(), op);
        assert!(
            SelKind::menu()
                .iter()
                .any(|(l, k)| *l == op.kind.label() && k.label() == *l)
        );
    }
}

fn patterned(steps: u32, offset: i32, pattern: &str) -> SelOp {
    SelOp::new(SelKind::GrowPattern {
        steps,
        offset,
        pattern: pattern.into(),
    })
}

#[test]
fn grow_pattern_skips_rings_without_stopping_growth() {
    let m = grid();
    let p = SelElement::Polygon;
    let row = patterned(2, 0, "T, f");
    let saved = serde_json::to_string(&row).unwrap();
    let restored: SelOp = serde_json::from_str(&saved).unwrap();
    let expected: Vec<_> = (0..25)
        .filter(|&i| i == 12 || !block().contains(&i))
        .collect();
    assert_eq!(picked(&[index("12"), restored], &m, p), expected);
    let inner: Vec<_> = block().into_iter().filter(|&i| i != 12).collect();
    for offset in [-2, 1, 4] {
        assert_eq!(
            picked(&[index("12"), patterned(2, offset, "001")], &m, p),
            inner
        );
    }
}

#[test]
fn grow_pattern_uses_nearest_seed_and_shared_endpoints() {
    let m = grid();
    let pt = SelElement::Point;
    assert_eq!(
        picked(&[index("0,2"), patterned(2, 0, "01")], &m, pt),
        [1, 3, 6, 8]
    );
    let e = edge(&m, 0, 1);
    let mut expected = [edge(&m, 0, 6), edge(&m, 1, 2), edge(&m, 1, 7)];
    expected.sort_unstable();
    assert_eq!(
        picked(
            &[index(&e.to_string()), patterned(1, 0, "01")],
            &m,
            SelElement::Edge
        ),
        expected
    );
}

#[test]
fn grow_pattern_zero_steps_empty_input_and_mesh_limits() {
    let m = grid();
    let p = SelElement::Polygon;
    assert!(picked(&[patterned(2, 0, "10")], &m, p).is_empty());
    assert!(picked(&[index("12"), patterned(0, 0, "01")], &m, p).is_empty());
    assert_eq!(picked(&[index("12"), patterned(0, 1, "01")], &m, p), [12]);
    assert_eq!(
        picked(&[index("12"), patterned(u32::MAX, i32::MIN, "---")], &m, p).len(),
        25
    );
}
