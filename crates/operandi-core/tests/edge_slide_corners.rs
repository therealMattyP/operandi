//! Edge Slide where the chosen edges turn a corner (ESC-01..12), as
//! measured on a flat grid of 6 x 6 polygons with sides of 1.
use glam::DVec3;
use operandi_core::*;

/// Points along each side of the grid.
const SIDE: u32 = 7;
/// Percent in every case.
const AMOUNT: f64 = 0.4;

/// The grid in the XZ plane with its first corner at (`x`, `z`). Point
/// `SIDE * row + column` is `column` along X and `row` along Z.
fn grid(x: f64, z: f64) -> Mesh {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for row in 0..SIDE {
        for column in 0..SIDE {
            vertices.push(DVec3::new(x + f64::from(column), 0., z + f64::from(row)));
            if row + 1 < SIDE && column + 1 < SIDE {
                let v = SIDE * row + column;
                faces.push(Face {
                    vertices: vec![v, v + SIDE, v + SIDE + 1, v + 1],
                    uv: None,
                    material: "M".into(),
                    material_label: None,
                    smooth: false,
                    part: None,
                });
            }
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}
fn edges(chain: &[u32]) -> Vec<(u32, u32)> {
    chain
        .windows(2)
        .map(|e| (e[0].min(e[1]), e[0].max(e[1])))
        .collect()
}
fn slide(mesh: &Mesh, chain: &[u32], amount: f64, extras: &SlideExtras) -> Mesh {
    let (out, _) = edge_slide_extra(mesh, &edges(chain), amount, false, None, extras).unwrap();
    out.validate().unwrap();
    out
}
/// Each moved point with the way it went: `-x`, `+x`, `-z` or `+z`.
fn ways(before: &Mesh, after: &Mesh) -> Vec<(u32, &'static str)> {
    let mut out = Vec::new();
    for (v, (a, b)) in (0..).zip(before.vertices.iter().zip(&after.vertices)) {
        let by = (*b - *a) / AMOUNT;
        if by != DVec3::ZERO {
            let way = [
                (DVec3::X, "+x"),
                (DVec3::NEG_X, "-x"),
                (DVec3::Z, "+z"),
                (DVec3::NEG_Z, "-z"),
            ];
            let near = way.iter().find(|w| w.0.distance(by) < 1e-9);
            out.push((v, near.expect("along one edge, by the amount").1));
        }
    }
    out
}

/// Chain, amount's sign, and which way each point goes.
type Case = (&'static [u32], f64, &'static [(u32, &'static str)]);

/// The grid at (2, 3).
const CASES: [Case; 8] = [
    // Outside of a corner: the corner point goes straight on.
    (&[25, 24, 31], 1., &[(24, "-x"), (25, "-z"), (31, "-x")]),
    (
        &[17, 16, 23, 30, 37],
        1.,
        &[(16, "-x"), (17, "-z"), (23, "-x"), (30, "-x"), (37, "-x")],
    ),
    // Inside: it stays.
    (
        &[17, 16, 23, 30, 37],
        -1.,
        &[(17, "+z"), (23, "+x"), (30, "+x"), (37, "+x")],
    ),
    // The first edge decides, even where that leads the rest away from the
    // origin.
    (&[17, 24, 23], 1., &[(17, "-x"), (23, "-z")]),
    (&[31, 24, 23], 1., &[(23, "-z"), (24, "+x"), (31, "+x")]),
    // A Z has one corner of each kind.
    (
        &[15, 16, 17, 24, 31, 32, 33],
        1.,
        &[
            (15, "-z"),
            (16, "-z"),
            (17, "+x"),
            (24, "+x"),
            (32, "-z"),
            (33, "-z"),
        ],
    ),
    (
        &[15, 16, 17, 24, 31, 32, 33],
        -1.,
        &[
            (15, "+z"),
            (16, "+z"),
            (24, "-x"),
            (31, "+z"),
            (32, "+z"),
            (33, "+z"),
        ],
    ),
    // A wide U whose ends differ.
    (
        &[29, 22, 15, 16, 17, 18, 19, 26],
        -1.,
        &[
            (16, "+z"),
            (17, "+z"),
            (18, "+z"),
            (22, "+x"),
            (26, "-x"),
            (29, "+x"),
        ],
    ),
];

#[test]
fn a_corner_stays_inside_and_goes_straight_on_outside() {
    let mesh = grid(2., 3.);
    for (chain, sign, expected) in CASES {
        let after = slide(&mesh, chain, sign * AMOUNT, &SlideExtras::default());
        assert_eq!(ways(&mesh, &after), expected, "{chain:?} {sign}");
        // The other end first is the same chain.
        let back: Vec<u32> = chain.iter().rev().copied().collect();
        let again = slide(&mesh, &back, sign * AMOUNT, &SlideExtras::default());
        assert_eq!(again.vertices, after.vertices);
    }
}

#[test]
fn the_origin_picks_the_side_at_the_first_edge() {
    let chain = [25, 24, 31];
    // The first edge runs along X, so only the origin's side in Z counts.
    let far = grid(2., -20.);
    let after = slide(&far, &chain, AMOUNT, &SlideExtras::default());
    assert_eq!(ways(&far, &after), [(25, "+z"), (31, "+x")]);
    let far = grid(-20., 3.);
    let after = slide(&far, &chain, AMOUNT, &SlideExtras::default());
    assert_eq!(ways(&far, &after), [(24, "-x"), (25, "-z"), (31, "-x")]);
}

/// `p4-edgeslide`: the first edge lies on the border and has one side only,
/// so positive goes there, away from the origin (ESC-04).
#[test]
fn a_first_edge_on_the_border_slides_inward() {
    let mesh = grid(0., 0.);
    let after = slide(&mesh, &[3, 2, 9], AMOUNT, &SlideExtras::default());
    assert_eq!(ways(&mesh, &after), [(3, "+z"), (9, "+x")]);
}

fn duplicate(segments: u32) -> SlideExtras {
    SlideExtras {
        duplicate: true,
        segments,
        ..Default::default()
    }
}
/// The polygons with a point past the grid's own, each from its lowest
/// point on, in order.
fn cut_polygons(mesh: &Mesh) -> Vec<Vec<u32>> {
    let mut out: Vec<Vec<u32>> = mesh
        .faces
        .iter()
        .filter(|f| f.vertices.iter().any(|&v| v >= SIDE * SIDE))
        .map(|f| {
            let mut v = f.vertices.clone();
            let low = (0..v.len()).min_by_key(|&i| v[i]).unwrap();
            v.rotate_left(low);
            v
        })
        .collect();
    out.sort();
    out
}

/// New points are numbered by chain point: the copy's, then the rows' from
/// the chain outwards. The rows stop before the corner on its first arm.
#[test]
fn duplicate_runs_on_after_an_outside_corner() {
    let mesh = grid(2., 3.);
    let m = slide(&mesh, &[25, 24, 31], AMOUNT, &duplicate(2));
    let expected = [
        (4.6, 6.),
        (4.86667, 6.),
        (4.73333, 6.),
        (6., 5.6),
        (6., 5.86667),
        (6., 5.73333),
        (4.6, 7.),
        (4.86667, 7.),
        (4.73333, 7.),
    ];
    assert_eq!(m.vertices.len(), 49 + expected.len());
    for (p, (x, z)) in m.vertices[49..].iter().zip(expected) {
        assert!(p.distance(DVec3::new(x, 0., z)) < 1e-4, "{p}");
    }
    let mut polygons: Vec<Vec<u32>> = vec![
        vec![16, 23, 49, 51, 50, 24, 17],
        vec![17, 24, 25, 53, 54, 52, 18],
        vec![18, 52, 54, 53, 25, 26, 19],
        vec![23, 30, 55, 49],
        vec![49, 55, 57, 51],
        vec![50, 51, 57, 56],
        vec![24, 50, 56, 31],
        vec![30, 37, 38, 31, 56, 57, 55],
    ];
    polygons.sort();
    assert_eq!(cut_polygons(&m), polygons);
}

/// Only the copy is joined across an inside corner: a triangle at the far
/// corner, and a rest that keeps the rows' ends as extra points.
#[test]
fn duplicate_joins_the_copy_across_an_inside_corner() {
    let mesh = grid(2., 3.);
    let (m, after) = edge_slide_extra(
        &mesh,
        &edges(&[25, 24, 31]),
        -AMOUNT,
        false,
        None,
        &duplicate(2),
    )
    .unwrap();
    m.validate().unwrap();
    // 49.. = beside 25, 52.. = beside 31; 32 is the far corner.
    assert_eq!(m.vertices.len(), 49 + 6);
    let cut = cut_polygons(&m);
    assert!(
        cut.contains(&vec![32, 49, 52]) || cut.contains(&vec![32, 52, 49]),
        "{cut:?}"
    );
    assert!(cut.iter().any(|p| p.len() == 9 && p[0] == 24), "{cut:?}");
    assert_eq!(
        cut.len(),
        4,
        "the corner's two pieces and one more at each end"
    );
    assert!(after.contains(&(49, 52)), "the copy is selected");
}
