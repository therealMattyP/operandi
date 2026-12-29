//! The checks themselves (SEU-02..07). The command is tested in `tests/uv_errors.rs`.
use super::*;
use crate::Face;

type Ring<'a> = &'a [(f64, f64)];

const SQUARE: [(f64, f64); 4] = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];

/// Polygons with these UVs; `points` gives each one's mesh points.
fn joined(polygons: &[(&[u32], Ring)]) -> (Mesh, UvRows) {
    let count = polygons.iter().flat_map(|p| p.0).max().unwrap() + 1;
    let mesh = Mesh {
        vertices: vec![Default::default(); count as usize],
        faces: polygons
            .iter()
            .map(|(points, _)| Face {
                vertices: points.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    let rows = polygons
        .iter()
        .map(|(_, uvs)| uvs.iter().map(|&(u, v)| Some(DVec2::new(u, v))).collect())
        .collect();
    (mesh, rows)
}

/// As `joined`, no two polygons sharing a mesh point.
fn loose(rings: &[Ring]) -> (Mesh, UvRows) {
    let mut next = 0;
    let points: Vec<Vec<u32>> = rings
        .iter()
        .map(|r| {
            next += r.len() as u32;
            (next - r.len() as u32..next).collect()
        })
        .collect();
    let polygons: Vec<_> = points
        .iter()
        .map(Vec::as_slice)
        .zip(rings.iter().copied())
        .collect();
    joined(&polygons)
}

fn only(set: impl FnOnce(&mut ErrorTests)) -> ErrorTests {
    let mut tests = ErrorTests {
        map: None,
        cross: false,
        self_intersection: false,
        flipped: false,
        stacked: false,
        udim_border: false,
        zero_area: false,
    };
    set(&mut tests);
    tests
}

fn cross((mesh, rows): &(Mesh, UvRows)) -> Vec<u32> {
    error_faces(mesh, rows, &only(|t| t.cross = true))
}

fn stacked((mesh, rows): &(Mesh, UvRows)) -> Vec<u32> {
    error_faces(mesh, rows, &only(|t| t.stacked = true))
}

fn fails(ring: Ring, set: impl FnOnce(&mut ErrorTests)) -> bool {
    let (mesh, rows) = loose(&[ring]);
    !error_faces(&mesh, &rows, &only(set)).is_empty()
}

fn moved(ring: Ring, u: f64, v: f64) -> Vec<(f64, f64)> {
    ring.iter().map(|p| (p.0 + u, p.1 + v)).collect()
}

fn rect(u0: f64, v0: f64, u1: f64, v1: f64) -> [(f64, f64); 4] {
    [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
}

const NONE: Vec<u32> = Vec::new();

#[test]
fn both_overlapping_polygons_are_found() {
    let overlap = |a: Ring, b: Ring| {
        assert_eq!(cross(&loose(&[a, b])), [0, 1], "{a:?} {b:?}");
        assert_eq!(cross(&loose(&[b, a])), [0, 1], "{b:?} {a:?}");
    };
    overlap(&SQUARE, &moved(&SQUARE, 0.5, 0.5));
    overlap(&SQUARE, &rect(0.2, 0.2, 0.4, 0.4));
    // A plus sign: no corner of either is near the other.
    overlap(&rect(0.4, 0., 0.6, 1.), &rect(0., 0.4, 1., 0.6));
    // Slid along their shared edge line: every corner is on an edge.
    overlap(&SQUARE, &moved(&SQUARE, 0.3, 0.));
    // One clockwise, one not.
    overlap(&SQUARE, &[(0.5, 0.5), (0.5, 1.5), (1.5, 1.5), (1.5, 0.5)]);
    // Barely, and far from 0,0.
    overlap(&SQUARE, &moved(&SQUARE, 1. - 1e-5, 0.2));
    overlap(&moved(&SQUARE, 40., 0.), &moved(&SQUARE, 40.99, 0.2));
    // Tiny polygons.
    overlap(&rect(0., 0., 1e-5, 1e-5), &rect(9e-6, 0., 2e-5, 1e-5));
}

#[test]
fn touching_polygons_are_left_alone() {
    let map = loose(&[
        &SQUARE,
        &moved(&SQUARE, 1., 0.),
        &moved(&SQUARE, 1., 1.),
        // Half way along an edge, and a corner resting on a slanted one.
        &moved(&SQUARE, -1., 0.5),
        &[(1., 3.), (2., 2.), (3., 3.)],
        &[(1.25, 2.75), (1.25, 2.), (1.5, 2.2)],
        // The same place one tile over (SEU-02).
        &moved(&SQUARE, 5., 0.),
        &moved(&SQUARE, 6., 0.),
        // 32-bit rounding on a shared edge.
        &moved(&SQUARE, 7. - 6e-8, 0.),
    ]);
    assert_eq!(cross(&map), NONE);
}

#[test]
fn rounding_on_turned_neighbours_is_ignored() {
    // Two rows of squares, one row shifted, turned by an angle no
    // coordinate is exact at.
    let (sin, cos) = 0.37f64.sin_cos();
    let turned: Vec<Vec<(f64, f64)>> = (0..20)
        .map(|i| {
            let (row, column) = (f64::from(i / 10), f64::from(i % 10));
            moved(&SQUARE, 0.1 * row + column, row)
                .iter()
                .map(|(u, v)| (u * cos - v * sin, u * sin + v * cos))
                .collect()
        })
        .collect();
    let rings: Vec<Ring> = turned.iter().map(Vec::as_slice).collect();
    assert_eq!(cross(&loose(&rings)), NONE);
}

#[test]
fn neighbours_folded_over_their_shared_edge() {
    let folded = |uvs: Ring| cross(&joined(&[(&[0, 1, 2, 3], &SQUARE), (&[0, 3, 4, 5], uvs)]));
    assert_eq!(
        folded(&[(0., 0.), (0., 1.), (0.5, 0.9), (0.5, 0.1)]),
        [0, 1]
    );
    assert_eq!(
        folded(&[(0., 0.), (0., 1.), (1.5, 0.7), (1.5, 0.3)]),
        [0, 1]
    );
    assert_eq!(folded(&[(0., 0.), (0., 1.), (-1., 1.), (-1., 0.)]), NONE);
}

#[test]
fn exact_copies_are_left_to_stacked_unless_it_misses_them() {
    let copies = loose(&[&SQUARE, &SQUARE]);
    // Folded flat onto the neighbour: same corners, two of them shared.
    let folded = joined(&[(&[0, 1, 2, 3], &SQUARE), (&[0, 4, 5, 3], &SQUARE)]);
    assert_eq!(cross(&copies), NONE);
    assert_eq!(cross(&folded), [0, 1]);
    assert_eq!(stacked(&copies), [0, 1]);
    assert_eq!(stacked(&folded), NONE);
}

#[test]
fn overlap_reads_concave_and_twisted_shapes() {
    let overlap = |rings: &[Ring]| cross(&loose(rings));
    // A square in the notch of an L, touching both its inner edges.
    let l: Ring = &[(0., 0.), (2., 0.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)];
    assert_eq!(overlap(&[l, &moved(&SQUARE, 1., 1.)]), NONE);
    assert_eq!(overlap(&[l, &moved(&SQUARE, 0.9, 1.)]), [0, 1]);
    // Between a bow tie's halves, and on one of them.
    let bow: Ring = &[(0., 0.), (1., 1.), (1., 0.), (0., 1.)];
    assert_eq!(overlap(&[bow, &rect(0.45, 0.8, 0.55, 0.9)]), NONE);
    assert_eq!(overlap(&[bow, &rect(0.8, 0.45, 0.9, 0.55)]), [0, 1]);
    // Squashed flat, there is no area to share.
    assert_eq!(overlap(&[&SQUARE, &rect(0.2, 0.5, 0.8, 0.5)]), NONE);
}

#[test]
fn stacked_reads_any_start_and_direction() {
    let turned = [SQUARE[2], SQUARE[3], SQUARE[0], SQUARE[1]];
    let mut back = turned;
    back.reverse();
    let nearly = moved(&SQUARE, 5e-11, 0.);
    let off = moved(&SQUARE, 1e-9, 0.);
    let map = loose(&[&SQUARE, &turned, &off, &back, &nearly, &SQUARE[..3]]);
    assert_eq!(stacked(&map), [0, 1, 3, 4]);
    // The same places joined up another way.
    let bow = [SQUARE[0], SQUARE[2], SQUARE[1], SQUARE[3]];
    assert_eq!(stacked(&loose(&[&SQUARE, &bow])), NONE);
}

#[test]
fn a_big_stack_is_quick() {
    let rings = vec![&SQUARE[..]; 50_000];
    let map = loose(&rings);
    let start = std::time::Instant::now();
    assert_eq!(stacked(&map).len(), rings.len());
    assert_eq!(cross(&map), NONE);
    // Comparing every pair would be 1.25 billion comparisons a check.
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn self_intersection() {
    let hit = |ring: Ring| fails(ring, |t| t.self_intersection = true);
    assert!(hit(&[(0., 0.), (1., 1.), (1., 0.), (0., 1.)]), "bow tie");
    let star: Vec<_> = (0..5)
        .map(|i| (f64::from(i) * 0.8 * std::f64::consts::PI).sin_cos())
        .collect();
    assert!(hit(&star), "star");
    let dented = |v: f64| [(0., 0.), (1., 0.), (1., 1.), (0.5, v), (0., 1.)];
    assert!(hit(&dented(-1e-7)), "pushed through the far edge");
    assert!(!hit(&dented(0.)), "resting on it");
    assert!(!hit(&dented(0.5)), "concave");
    assert!(!hit(&[(0., 0.), (0., 0.), (1., 0.), (1., 1.)]), "doubled");
    assert!(
        !hit(&[(0., 0.), (2., 0.), (1., 0.), (1., 1.)]),
        "folded back"
    );
}

#[test]
fn flipped() {
    let hit = |ring: Ring| fails(ring, |t| t.flipped = true);
    let clockwise = |size: f64| [(0., 0.), (0., size), (size, size), (size, 0.)];
    assert!(!hit(&SQUARE));
    assert!(hit(&clockwise(1.)));
    assert!(hit(&clockwise(1e-7)), "however small");
    // A bow tie goes by its larger half.
    assert!(!hit(&[(0., 0.), (3., 0.), (0., 1.), (1., 1.)]));
    assert!(hit(&[(0., 0.), (1., 0.), (0., 1.), (3., 1.)]));
    assert!(
        !hit(&[(0.1, 0.1), (0.3, 0.7), (0.2, 0.4)]),
        "a slanted line"
    );
}

#[test]
fn zero_area() {
    let hit = |ring: Ring| fails(ring, |t| t.zero_area = true);
    assert!(hit(&rect(0., 0., 1., 0.)));
    assert!(hit(&rect(5., 5., 5. + 9e-6, 5. + 9e-6)));
    assert!(!hit(&rect(5., 5., 5. + 1.1e-5, 5. + 1.1e-5)));
    assert!(
        hit(&[(0., 0.), (1., 1.), (1., 0.), (0., 1.)]),
        "even bow tie"
    );
}

#[test]
fn crossing_udim_borders() {
    let hit = |ring: Ring| fails(ring, |t| t.udim_border = true);
    assert!(!hit(&SQUARE), "exactly on the border");
    assert!(!hit(&moved(&SQUARE, -1., 0.)));
    assert!(hit(&rect(0.5, 0.2, 1. + 1e-12, 0.4)), "no tolerance");
    assert!(hit(&rect(-0.1, 0.2, 0.1, 0.4)), "0");
    assert!(hit(&rect(0.2, -2.1, 0.4, -1.9)), "negative");
    assert!(hit(&rect(11.9, 0.2, 12.1, 0.4)), "past the tenth column");
}

#[test]
fn polygons_without_uvs_are_skipped() {
    let (mesh, mut rows) = loose(&[&SQUARE, &moved(&SQUARE, 0.5, 0.5), &SQUARE]);
    rows[1] = vec![None; 4];
    rows[2][3] = None;
    let all = ErrorTests {
        stacked: true,
        udim_border: true,
        ..Default::default()
    };
    assert_eq!(error_faces(&mesh, &rows, &all), NONE);
}
