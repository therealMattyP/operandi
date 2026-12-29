//! #2750, EBC-Q-MAT1 (measured 2026-12-28): which polygon each new polygon
//! of an Edge Bevel or Edge Chamfer copies its material, part and polygon
//! sets from. Every source polygon is named after its place in the list.
use glam::DVec3;
use operandi_core::*;

/// Prisms here have this many walls.
const N: u32 = 8;
/// The places of the caps in `WALLS_FIRST`, as our own cylinder makes them.
const BOTTOM: u32 = N;
const TOP: u32 = N + 1;

/// An upright prism: points 0..N round the bottom, N..2N round the top.
/// `order` says which polygon comes in each place: wall `i` lies between
/// points `i` and `i + 1`, then come the bottom and the top.
fn prism(order: &[u32]) -> Mesh {
    let ring = |z: f64| {
        (0..N).map(move |i| {
            let turn = std::f64::consts::TAU * f64::from(i) / f64::from(N);
            DVec3::new(turn.cos(), turn.sin(), z)
        })
    };
    let polygons = order.iter().map(|&p| match p {
        BOTTOM => (0..N).rev().collect(),
        TOP => (N..2 * N).collect(),
        i => vec![i, (i + 1) % N, (i + 1) % N + N, i + N],
    });
    named(ring(0.).chain(ring(2.)).collect(), polygons.collect())
}

/// A mesh whose polygons carry their place as material, part and set.
fn named(vertices: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let name = |i: usize| i.to_string();
    let faces: Vec<Face> = polygons
        .into_iter()
        .enumerate()
        .map(|(i, vertices)| Face {
            vertices,
            uv: None,
            material: name(i).as_str().into(),
            smooth: false,
            part: Some(name(i).as_str().into()),
            material_label: Some(name(i).as_str().into()),
        })
        .collect();
    let count = faces.len();
    let mut mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    };
    for i in 0..count {
        let set = [i as u32].into_iter().collect();
        mesh.attributes.polygon_sets.insert(name(i), set);
    }
    mesh.validate().unwrap();
    mesh
}

fn walls_first() -> Vec<u32> {
    (0..N + 2).collect()
}

fn caps_first() -> Vec<u32> {
    [BOTTOM, TOP].into_iter().chain(0..N).collect()
}

/// The top edges of walls `walls`.
fn tops(walls: impl IntoIterator<Item = u32>) -> Vec<(u32, u32)> {
    walls
        .into_iter()
        .map(|i| (i + N, (i + 1) % N + N))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect()
}

fn settings(rows: u32, chamfer: bool) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: 0.1,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions::default(),
    }
}

/// What each new polygon copied, in the edges' order (lower point first),
/// row by row. Material, part and set must agree.
fn copied(m: &Mesh, edges: &[(u32, u32)], settings: &EdgeBevelSettings) -> Vec<u32> {
    let made = edge_bevel_with(m, edges, settings, None).unwrap().mesh;
    made.validate().unwrap();
    for (old, new) in m.faces.iter().zip(&made.faces) {
        assert_eq!(old.material, new.material, "an old polygon keeps its own");
    }
    let new = made.faces.iter().enumerate().skip(m.faces.len());
    new.map(|(i, f)| {
        let name: &str = &f.material;
        assert_eq!(f.part.as_deref(), Some(name));
        assert_eq!(f.material_label.as_deref(), Some(name));
        for (set, members) in &made.attributes.polygon_sets {
            assert_eq!(members.contains(&(i as u32)), set == name, "{i} in {set}");
        }
        name.parse().unwrap()
    })
    .collect()
}

/// Our cylinder's own order: the rim takes the cap's material, all round.
#[test]
fn a_bevelled_loop_copies_the_side_across_from_the_lowest_polygon() {
    let edges = tops(0..N);
    let all_top = vec![TOP; N as usize];
    assert_eq!(
        copied(&prism(&walls_first()), &edges, &settings(1, false)),
        all_top
    );
    // The cap is lowest: the walls, now in places 2 to 9. The edge that
    // closes the loop is second in the list.
    assert_eq!(
        copied(&prism(&caps_first()), &edges, &settings(1, false)),
        [2, 9, 3, 4, 5, 6, 7, 8]
    );
}

#[test]
fn an_open_bevel_run_changes_sides_at_the_edge_it_starts_at() {
    let edges = tops(2..5);
    // Wall 2 is lowest and runs away from the others: they come before it.
    assert_eq!(
        copied(&prism(&walls_first()), &edges, &settings(1, false)),
        [TOP, 3, 4]
    );
    // Wall 3, the middle one, comes first: wall 2's edge lies past it and
    // copies the cap too, wall 4's lies before it.
    let order: Vec<u32> = [3, 0, 1, 2, 4, 5, 6, 7, BOTTOM, TOP].into();
    assert_eq!(
        copied(&prism(&order), &edges, &settings(1, false)),
        [9, 9, 4]
    );
    // The cap comes first: its own corners meet wall 2's edge first, and the
    // rest follow it.
    assert_eq!(
        copied(&prism(&caps_first()), &edges, &settings(1, false)),
        [4, 5, 6]
    );
}

#[test]
fn each_chamfered_edge_copies_its_higher_polygon() {
    let edges = tops(0..N);
    let all_top = vec![TOP; N as usize];
    assert_eq!(
        copied(&prism(&walls_first()), &edges, &settings(1, true)),
        all_top
    );
    // The cap in the middle of the list: only the walls after it win.
    let order: Vec<u32> = [0, 1, 2, 3, TOP, 4, 5, 6, 7, BOTTOM].into();
    assert_eq!(
        copied(&prism(&order), &edges, &settings(1, true)),
        [4, 8, 4, 4, 4, 5, 6, 7]
    );
}

#[test]
fn each_half_of_the_rows_copies_the_polygon_it_touches() {
    let m = prism(&walls_first());
    let edges = tops(2..5);
    for (rows, chamfer) in [(2, false), (4, false), (2, true), (4, true)] {
        let half = (rows / 2) as usize;
        let got = copied(&m, &edges, &settings(rows, chamfer));
        for (strip, wall) in got.chunks(rows as usize).zip(2..5) {
            // Rows count from the polygon that runs along the edge from its
            // lower point: here the cap.
            assert_eq!(strip[..half], vec![TOP; half], "{rows} rows");
            assert_eq!(strip[half..], vec![wall; half], "{rows} rows");
        }
    }
    // Edge Chamfer's middle row copies the lower polygon.
    for rows in [3, 5] {
        let got = copied(&m, &edges, &settings(rows, true));
        for (strip, wall) in got.chunks(rows as usize).zip(2..5) {
            let half = (rows / 2) as usize;
            assert_eq!(strip[..half], vec![TOP; half]);
            assert_eq!(strip[half..], vec![wall; half + 1]);
        }
    }
}

/// A flat 4 x 4 grid, polygon `i % 4 + 4 * row`; the middle point is 12.
fn grid() -> Mesh {
    let points = (0..25).map(|i| DVec3::new(f64::from(i % 5), f64::from(i / 5), 0.));
    let square = |i: u32| {
        let p = i % 4 + 5 * (i / 4);
        vec![p, p + 1, p + 6, p + 5]
    };
    named(points.collect(), (0..16).map(square).collect())
}

/// A run that ends in the middle of a wall: its end pieces copy the lower
/// polygon beside the last edge.
#[test]
fn an_end_piece_copies_the_lower_polygon_beside_its_edge() {
    // Between polygons 5 and 6: 5 is the finder, the strip copies 6.
    let got = copied(&grid(), &[(7, 12)], &settings(1, false));
    assert_eq!(got, [6, 5, 5]);
}

/// The edges of `cube` that meet at its corner, point 0.
const ARMS: [(u32, u32); 3] = [(0, 1), (0, 2), (0, 4)];

/// A cube whose corner, point 0, lies between polygons 1, 3 and 5: polygon
/// 1 at z = 0, and at x = 0 and y = 0 polygons 3 and 5, or 5 and 3.
fn cube(x_first: bool) -> Mesh {
    let points =
        (0..8).map(|i| DVec3::new(f64::from(i & 1), f64::from(i >> 1 & 1), f64::from(i >> 2)));
    let mut polygons = vec![
        vec![1, 3, 7, 5], // x = 1
        vec![0, 2, 3, 1], // z = 0, at the corner
        vec![2, 6, 7, 3], // y = 1
        vec![0, 4, 6, 2], // x = 0, at the corner
        vec![4, 5, 7, 6], // z = 1
        vec![0, 1, 5, 4], // y = 0, at the corner
    ];
    if !x_first {
        polygons.swap(3, 5);
    }
    named(points.collect(), polygons)
}

/// Three edges of a cube that meet at one corner.
#[test]
fn a_lone_corner_copies_its_lowest_polygon_and_its_strips_the_higher() {
    let got = copied(&cube(true), &ARMS, &settings(1, false));
    assert_eq!(got, [5, 3, 5, 1]);
}

/// Edge Chamfer, one row: round polygon 1, the lowest, the corner is reached
/// from point 1. The patch copies the polygon across that edge, at y = 0.
#[test]
fn a_chamfered_corner_copies_the_polygon_across_the_edge_that_arrives() {
    let got = copied(&cube(true), &ARMS, &settings(1, true));
    assert_eq!(got, [5, 3, 5, 5]);
    let got = copied(&cube(false), &ARMS, &settings(1, true));
    assert_eq!(got, [3, 5, 5, 3]);
}

/// The polygon of `cube` at point 0 that each patch piece lies nearest, the
/// lowest where two or three are as near.
fn nearest(m: &Mesh, x_first: bool, settings: &EdgeBevelSettings) -> Vec<u32> {
    let made = edge_bevel_with(m, &ARMS, settings, None).unwrap().mesh;
    let strips = ARMS.len() * settings.rows as usize;
    let pieces = made.faces.iter().skip(m.faces.len() + strips);
    let (x, y) = if x_first { (3, 5) } else { (5, 3) };
    pieces
        .map(|f| {
            let sum: DVec3 = f.vertices.iter().map(|&v| made.vertices[v as usize]).sum();
            let least = sum.min_element();
            let near = [(1, sum.z), (x, sum.x), (y, sum.y)];
            let near = near.into_iter().filter(|(_, d)| d - least < 1e-9);
            near.map(|(p, _)| p).min().unwrap()
        })
        .collect()
}

/// Several rows: each patch piece copies the nearest polygon, and the strips
/// go half and half as elsewhere.
#[test]
fn a_corner_of_several_rows_copies_the_nearest_polygons() {
    for x_first in [true, false] {
        let m = cube(x_first);
        let (x, y) = if x_first { (3, 5) } else { (5, 3) };
        // The polygons beside each edge, the one along it first.
        let sides = [[y, 1], [1, x], [x, y]];
        for (rows, chamfer, pieces) in [(2, true, 3), (3, true, 7), (2, false, 3), (4, false, 12)] {
            let trim = settings(rows, chamfer);
            let got = copied(&m, &ARMS, &trim);
            let half = rows as usize / 2;
            let (strips, patch) = got.split_at(ARMS.len() * rows as usize);
            for (strip, [first, last]) in strips.chunks(rows as usize).zip(sides) {
                let mut expected = vec![first; half];
                expected.extend((rows % 2 == 1).then_some(first.min(last)));
                expected.extend(vec![last; half]);
                assert_eq!(strip, expected, "{rows} rows, chamfer {chamfer}");
            }
            assert_eq!(patch.len(), pieces);
            assert_eq!(patch, nearest(&m, x_first, &trim), "{rows} rows, {chamfer}");
        }
    }
}

/// Corners nobody measured: the patch keeps the first polygon there.
#[test]
fn unmeasured_corners_keep_their_patch() {
    let m = cube(true);
    let patch = |trim: &EdgeBevelSettings| {
        copied(&m, &ARMS, trim).split_off(ARMS.len() * trim.rows as usize)
    };
    let all_one = |patch: Vec<u32>| patch.windows(2).all(|p| p[0] == p[1]);
    assert!(all_one(patch(&settings(4, true))), "four segments");
    assert!(all_one(patch(&settings(6, false))), "Round Level 3");
    // Another edge follows on from one of the three.
    let longer = [ARMS.as_slice(), &[(1, 3)]].concat();
    let got = copied(&m, &longer, &settings(2, false));
    assert!(all_one(got[longer.len() * 2..][..3].to_vec()));
}

/// Not measured, so as before: the polygon that runs along the edge from
/// its lower point to its higher one.
#[test]
fn unmeasured_cases_keep_the_first_polygon() {
    let m = prism(&walls_first());
    let edges = tops(2..5);
    // Rows 1 and 3 are measured, the middle one of Edge Bevel isn't.
    let got = copied(&m, &edges, &settings(3, false));
    assert_eq!(got, [TOP, TOP, 2, TOP, TOP, 3, TOP, TOP, 4]);
    let mut step = settings(1, false);
    step.options.stack_step = true;
    assert_eq!(copied(&m, &edges, &step), [TOP; 3]);
    // An edge that ends on an open border: 0 comes before 1 there.
    let left_of = |(a, b): (u32, u32)| {
        let g = grid();
        let runs = |f: &Face| (0..4).any(|i| (f.vertices[i], f.vertices[(i + 1) % 4]) == (a, b));
        g.faces.iter().position(runs).unwrap() as u32
    };
    assert_eq!(
        copied(&grid(), &[(2, 7)], &settings(1, true))[0],
        left_of((2, 7))
    );
}

/// Use Material still wins.
#[test]
fn use_material_names_every_new_polygon() {
    let m = prism(&walls_first());
    let mut trim = settings(1, true);
    trim.options.use_material = true;
    trim.options.material = "Trim".into();
    let made = edge_bevel_with(&m, &tops(0..N), &trim, None).unwrap().mesh;
    let mut new = made.faces[m.faces.len()..].iter();
    assert!(new.all(|f| &*f.material == "Trim"));
}
