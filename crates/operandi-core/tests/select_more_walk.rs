//! Select More on points and edges (SMR-01..12, #2192): the measured walks.
use glam::DVec3;
use operandi_core::*;

type Edge = (u32, u32);

fn editor(vertices: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    mesh.vertices.extend(vertices);
    for vertices in faces {
        mesh.faces.push(Face {
            vertices,
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    e.scene.validate().unwrap();
    e
}

#[derive(Clone, Copy, PartialEq)]
enum Caps {
    OnePiece,
    Fan,
}

/// A cylinder: ring `r`'s point `i` is `r * sides + i`, corners
/// counterclockwise from outside. Fan caps add the bottom and top centres.
fn cylinder(sides: u32, rows: u32, caps: Caps) -> Editor {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for r in 0..=rows {
        for i in 0..sides {
            let a = f64::from(i) * std::f64::consts::TAU / f64::from(sides);
            vertices.push(DVec3::new(a.cos(), f64::from(r), a.sin()));
        }
    }
    let top = rows * sides;
    let next = |i: u32| (i + 1) % sides;
    for r in 0..rows {
        for i in 0..sides {
            let (low, high) = (r * sides, (r + 1) * sides);
            faces.push(vec![low + i, high + i, high + next(i), low + next(i)]);
        }
    }
    if caps == Caps::OnePiece {
        faces.push((0..sides).collect());
        faces.push((0..sides).rev().map(|i| top + i).collect());
    } else {
        let centre = top + sides;
        vertices.extend([DVec3::ZERO, DVec3::new(0., f64::from(rows), 0.)]);
        for i in 0..sides {
            faces.push(vec![centre, i, next(i)]);
            faces.push(vec![centre + 1, top + next(i), top + i]);
        }
    }
    editor(vertices, faces)
}

/// Flat 4x4 quads facing up; point (x, z) is `z * 5 + x`. `six_sided` joins
/// the two middle quads of the second row into one polygon.
fn grid(six_sided: bool) -> Editor {
    let at = |x: u32, z: u32| z * 5 + x;
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for z in 0..5 {
        for x in 0..5 {
            vertices.push(DVec3::new(f64::from(x), 0., f64::from(z)));
        }
    }
    for z in 0..4 {
        for x in 0..4 {
            if !(six_sided && z == 1 && (x == 1 || x == 2)) {
                faces.push(vec![at(x, z), at(x, z + 1), at(x + 1, z + 1), at(x + 1, z)]);
            }
        }
    }
    if six_sided {
        faces.push(vec![6, 11, 12, 13, 8, 7]);
    }
    editor(vertices, faces)
}

fn sorted((a, b): Edge) -> Edge {
    (a.min(b), a.max(b))
}

/// Presses More until it refuses; what the presses added, in order.
fn press_until_stop(e: &mut Editor) {
    for _ in 0..200 {
        let before = e.scene.clone();
        if e.dispatch(Command::Selection(SelectionOperation::More))
            .is_err()
        {
            assert_eq!(e.scene, before, "a refused press changes nothing");
            return;
        }
    }
    panic!("More never stopped");
}

fn more_edges(e: &mut Editor, picks: &[Edge]) -> Vec<Edge> {
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = picks.iter().copied().map(sorted).collect::<Vec<_>>().into();
    press_until_stop(e);
    e.scene.selection.edges[picks.len()..].to_vec()
}

fn more_points(e: &mut Editor, picks: &[u32]) -> Vec<u32> {
    e.scene.selection.mode = Mode::Vertex;
    e.scene.selection.vertices = picks.to_vec().into();
    press_until_stop(e);
    e.scene.selection.vertices[picks.len()..].to_vec()
}

/// The edges along a run of points.
fn along(points: &[u32]) -> Vec<Edge> {
    points.windows(2).map(|w| sorted((w[0], w[1]))).collect()
}

/// #2192: nothing happened on the rim of a one-piece cap.
#[test]
fn rims_of_one_piece_caps_close_in_either_direction() {
    for sides in [5, 6, 8] {
        for rows in [1, 3] {
            let mut e = cylinder(sides, rows, Caps::OnePiece);
            let top = rows * sides;
            let mut rim: Vec<u32> = (0..sides).map(|i| top + i).collect();
            for _ in 0..2 {
                let closed: Vec<u32> = rim.iter().copied().chain([rim[0]]).collect();
                let edges = along(&closed);
                assert_eq!(more_edges(&mut e, &edges[..2]), edges[2..]);
                assert_eq!(more_points(&mut e, &rim[..2]), rim[2..]);
                rim.reverse();
            }
        }
    }
}

/// SMR-10, SMR-11: the table of skipped picks (numbered from 1).
#[test]
fn a_gap_repeats_past_the_closing_point() {
    let table: [(u32, [u32; 2], &[u32]); 4] = [
        (8, [1, 3], &[5, 7]),
        (7, [1, 3], &[5, 7, 2, 4, 6]),
        (8, [1, 4], &[7, 2, 5, 8, 3, 6]),
        (7, [1, 4], &[7, 3, 6, 2, 5]),
    ];
    for (sides, picks, adds) in table {
        let mut e = cylinder(sides, 1, Caps::OnePiece);
        let point = |n: &u32| sides + n - 1;
        let edge = |n: &u32| sorted((point(n), sides + n % sides));
        let adds_points: Vec<u32> = adds.iter().map(point).collect();
        let adds_edges: Vec<Edge> = adds.iter().map(edge).collect();
        assert_eq!(more_points(&mut e, &picks.map(|n| point(&n))), adds_points);
        assert_eq!(more_edges(&mut e, &picks.map(|n| edge(&n))), adds_edges);
    }
    // The gap is counted again from the last two picks.
    let mut e = cylinder(12, 1, Caps::OnePiece);
    let added = more_points(&mut e, &[12, 13, 15]);
    assert_eq!(added[..3], [17, 19, 21]);
}

#[test]
fn a_cube_goes_down_the_side_or_round_the_top() {
    let mut e = cylinder(4, 1, Caps::OnePiece);
    // Side faces on the left: down, back along the bottom, up.
    assert_eq!(more_edges(&mut e, &[(4, 5), (5, 6)]), along(&[6, 2, 1, 5]));
    // Points turn one corner earlier.
    assert_eq!(more_points(&mut e, &[4, 5]), vec![1, 0]);
    // Top face on the left: round it.
    assert_eq!(more_edges(&mut e, &[(5, 6), (4, 5)]), along(&[4, 7, 6]));
}

#[test]
fn a_triangular_prism_leaves_the_rim_both_ways() {
    let mut e = cylinder(3, 1, Caps::OnePiece);
    assert_eq!(more_edges(&mut e, &[(3, 4), (4, 5)])[0], (2, 5));
    assert_eq!(more_edges(&mut e, &[(4, 5), (3, 4)])[0], (0, 3));
}

#[test]
fn a_flat_grid_follows_its_border_round_the_corners() {
    let mut e = grid(false);
    let border = [2, 3, 4, 9, 14, 19, 24, 23, 22, 21, 20, 15, 10, 5, 0, 1, 2];
    let edges = along(&border);
    assert_eq!(more_edges(&mut e, &edges[..2]), edges[2..]);
    // From inside: on to the border, left, then all the way round.
    let left_first = [
        12, 13, 14, 9, 4, 3, 2, 1, 0, 5, 10, 15, 20, 21, 22, 23, 24, 19, 14,
    ];
    assert_eq!(
        more_edges(&mut e, &[(10, 11), (11, 12)]),
        along(&left_first)
    );
}

#[test]
fn a_six_sided_polygon_in_a_grid_is_not_circled() {
    let mut e = grid(true);
    // Along the long side: past the middle point, straight on at the corner.
    let added = more_edges(&mut e, &[(5, 6), (6, 7)]);
    assert_eq!(added[..2], [(7, 8), (8, 9)]);
    // Two picks round a corner: straight on from the second.
    assert_eq!(more_edges(&mut e, &[(7, 8), (8, 13)])[0], (13, 18));
    // A row that meets the middle of the long side: left, then straight on.
    let added = more_edges(&mut e, &[(17, 22), (12, 17)]);
    assert_eq!(added[..2], [(11, 12), (10, 11)]);
}

#[test]
fn up_the_side_of_a_cylinder() {
    // Fan caps, even: over both centres and back, one closed loop.
    let mut e = cylinder(8, 1, Caps::Fan);
    let (bottom, top) = (16, 17);
    let loop_points = [8, top, 12, 4, bottom, 0];
    assert_eq!(
        more_edges(&mut e, &[(0, 8), (8, top)]),
        along(&loop_points[1..])
    );
    // Fan caps, odd: the third spoke round, then down.
    let mut e = cylinder(7, 1, Caps::Fan);
    let added = more_edges(&mut e, &[(0, 7), (7, 15)]);
    assert_eq!(added[..2], [(10, 15), (3, 10)]);
    // One-piece caps: left at the cap, round the rim.
    let mut e = cylinder(8, 2, Caps::OnePiece);
    let rim = [16, 17, 18, 19, 20, 21, 22, 23, 16];
    assert_eq!(more_edges(&mut e, &[(0, 8), (8, 16)]), along(&rim));
}

/// SMR-07: parallel edges go on round the ring.
#[test]
fn parallel_side_edges_go_round_the_ring() {
    let mut e = cylinder(6, 1, Caps::OnePiece);
    assert_eq!(
        more_edges(&mut e, &[(0, 6), (1, 7)]),
        [(2, 8), (3, 9), (4, 10), (5, 11)]
    );
}

/// SMR-08, and undo takes back one press.
#[test]
fn one_pick_is_refused_and_undo_takes_back_one_press() {
    let mut e = cylinder(8, 1, Caps::OnePiece);
    assert!(more_edges(&mut e, &[(8, 9)]).is_empty());
    e.scene.selection.edges = vec![(8, 9), (9, 10)].into();
    let more = Command::Selection(SelectionOperation::More);
    e.dispatch(more.clone()).unwrap();
    e.dispatch(more).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection.edges, vec![(8, 9), (9, 10), (10, 11)]);
}
