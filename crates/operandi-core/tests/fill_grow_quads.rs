//! Grow Quads' settings and Fill Quads' Grid Pattern (GQ-01, FQ-01,
//! FQ-03, FQ-04, measured 2026-12-22).
use glam::DVec3;
use operandi_core::*;

fn mesh(points: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Mesh {
    let mut m = Mesh {
        vertices: points,
        ..Default::default()
    };
    for vertices in faces {
        m.faces.push(Face {
            vertices,
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    m.validate().unwrap();
    m
}

fn at(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.)
}

/// Two quads side by side whose top edge (0-1-2) is the border; the side
/// edges lean and have different lengths (1, 0.5, 2).
fn leaning_row() -> (Mesh, [(u32, u32); 2], [DVec3; 3]) {
    let top = [at(0., 0.), at(1., 0.), at(2., 0.)];
    let up = [at(0.6, 0.8), at(0., 0.5), at(-1.2, 1.6)];
    let mut points = top.to_vec();
    points.extend((0..3).map(|i| top[i] - up[i]));
    let m = mesh(points, vec![vec![0, 3, 4, 1], vec![1, 4, 5, 2]]);
    (m, [(0, 1), (1, 2)], up)
}

/// Fill Quads with Grid Pattern on or off.
fn fill(m: &Mesh, edges: &[(u32, u32)], grid: bool) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let command = if grid {
        EdgeCommand::FillQuadsGrid
    } else {
        EdgeCommand::FillQuads
    };
    edge_command_geometry(m, edges, command)
}

fn grow(m: &Mesh, edges: &[(u32, u32)], auto_offset: bool, offset: f64) -> Mesh {
    let command = if auto_offset {
        EdgeCommand::GrowQuads
    } else {
        EdgeCommand::GrowQuadsBy(offset)
    };
    edge_command_geometry(m, edges, command).unwrap().0
}

fn has_point(m: &Mesh, from: usize, p: DVec3) -> bool {
    m.vertices[from..].iter().any(|v| v.distance(p) < 1e-9)
}

#[test]
fn auto_offset_continues_each_side_edge_by_its_own_length() {
    let (m, edges, up) = leaning_row();
    let out = grow(&m, &edges, true, 0.);
    assert_eq!((out.faces.len(), out.vertices.len()), (4, 9));
    for (i, up) in up.iter().enumerate() {
        assert!(has_point(&out, 6, m.vertices[i] + up), "point {i}");
    }
    assert!((2..4).all(|f| out.normal(f).dot(m.normal(0)) > 0.));
}

#[test]
fn a_set_offset_goes_along_the_side_edges() {
    let (m, edges, up) = leaning_row();
    let out = grow(&m, &edges, false, 0.3);
    for (i, up) in up.iter().enumerate() {
        let want = m.vertices[i] + up.normalize() * 0.3;
        assert!(has_point(&out, 6, want), "point {i}");
    }
}

#[test]
fn offset_zero_or_less_makes_a_row_on_the_border() {
    let (m, edges, _) = leaning_row();
    for offset in [0., -1.] {
        let out = grow(&m, &edges, false, offset);
        assert_eq!((out.faces.len(), out.vertices.len()), (4, 9));
        for i in 0..3 {
            assert!(has_point(&out, 6, m.vertices[i]));
        }
    }
}

#[test]
fn a_corner_goes_the_offset_out_from_both_edges() {
    let square = vec![at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.)];
    let m = mesh(square, vec![vec![0, 1, 2, 3]]);
    let out = grow(&m, &[(1, 2), (2, 3)], false, 0.3);
    assert_eq!((out.faces.len(), out.vertices.len()), (3, 7));
    for want in [at(1.3, 0.), at(1.3, 1.3), at(0., 1.3)] {
        assert!(has_point(&out, 4, want), "{want}");
    }
}

#[test]
fn an_open_box_grows_straight_up() {
    let mut points = Vec::new();
    for y in [0., 1.] {
        for (x, z) in [(0., 0.), (2., 0.), (2., 2.), (0., 2.)] {
            points.push(DVec3::new(x, y, z));
        }
    }
    let walls = (0..4)
        .map(|i| vec![i, i + 4, (i + 1) % 4 + 4, (i + 1) % 4])
        .collect();
    let m = mesh(points, walls);
    let rim: Vec<_> = (0..4).map(|i| (i + 4, (i + 1) % 4 + 4)).collect();
    for (auto, height) in [(false, 0.3), (true, 1.)] {
        let out = grow(&m, &rim, auto, 0.3);
        assert_eq!(out.vertices.len(), 12);
        for i in 4..8 {
            assert!(has_point(&out, 8, m.vertices[i] + DVec3::Y * height));
        }
    }
}

/// A flat grid with a `w` x `h` hole at (1, 1), and the hole's border edges
/// starting `start` edges round. With `open`, the top side has no polygons
/// and isn't selected.
fn holed(w: u32, h: u32, start: usize, open: bool) -> (Mesh, Vec<(u32, u32)>) {
    let (cols, rows) = (w + 3, h + if open { 2 } else { 3 });
    let id = |x: u32, y: u32| y * cols + x;
    let points = (0..rows)
        .flat_map(|y| (0..cols).map(move |x| at(f64::from(x), f64::from(y))))
        .collect();
    let faces = (0..rows - 1)
        .flat_map(|y| (0..cols - 1).map(move |x| (x, y)))
        .filter(|&(x, y)| !(1..=w).contains(&x) || !(1..=h).contains(&y))
        .map(|(x, y)| vec![id(x, y), id(x + 1, y), id(x + 1, y + 1), id(x, y + 1)])
        .collect();
    let mut ring: Vec<u32> = (1..=h + 1).rev().map(|y| id(1, y)).collect();
    ring.extend((2..=w + 1).map(|x| id(x, 1)));
    ring.extend((2..=h + 1).map(|y| id(w + 1, y)));
    if !open {
        ring.extend((2..=w).rev().map(|x| id(x, h + 1)));
        ring.push(ring[0]);
    }
    let mut edges: Vec<_> = ring.windows(2).map(|e| (e[0], e[1])).collect();
    edges.rotate_left(start);
    // Open: the points along the open side belong to nothing.
    (mesh(points, faces), edges)
}

/// Every hole cell got one unit quad facing the way the mesh faces.
fn assert_cells(m: &Mesh, out: &Mesh, w: u32, h: u32) {
    let mut cells: Vec<(i64, i64)> = (m.faces.len()..out.faces.len())
        .map(|f| {
            assert!(out.normal(f).z > 0.);
            let corners = out.faces[f].vertices.iter();
            let points: Vec<_> = corners.map(|&v| out.vertices[v as usize]).collect();
            assert_eq!(points.len(), 4);
            let low = points.iter().copied().reduce(DVec3::min).unwrap();
            let high = points.iter().copied().reduce(DVec3::max).unwrap();
            assert!((high - low).distance(at(1., 1.)) < 1e-9);
            (low.x.round() as i64, low.y.round() as i64)
        })
        .collect();
    cells.sort_unstable();
    let want: Vec<_> = (1..=i64::from(w))
        .flat_map(|x| (1..=i64::from(h)).map(move |y| (x, y)))
        .collect();
    assert_eq!(cells, want);
}

#[test]
fn grid_pattern_makes_one_quad_per_cell() {
    for (w, h) in [
        (1, 1),
        (2, 1),
        (3, 1),
        (2, 2),
        (3, 2),
        (4, 2),
        (3, 3),
        (4, 4),
    ] {
        for start in [0, 1, 3] {
            let (m, edges) = holed(w, h, start, false);
            let (out, selected) = fill(&m, &edges, true).unwrap();
            assert_cells(&m, &out, w, h);
            let new = ((w - 1) * (h - 1)) as usize;
            assert_eq!(out.vertices.len(), m.vertices.len() + new, "{w}x{h}");
            assert_eq!(selected.len(), edges.len());
        }
    }
}

#[test]
fn grid_pattern_fills_a_hole_open_on_one_side() {
    let (m, edges) = holed(4, 2, 0, true);
    let (out, _) = fill(&m, &edges, true).unwrap();
    assert_cells(&m, &out, 4, 2);
    // 3 inside and 3 along the open side.
    assert_eq!(out.vertices.len(), m.vertices.len() + 6);
}

/// The point of `m` at `p`.
fn point_at(m: &Mesh, p: DVec3) -> usize {
    m.vertices
        .iter()
        .position(|v| v.distance(p) < 1e-9)
        .unwrap()
}

/// FQ-03: a lifted side point lifts the inner points by the measured shares.
#[test]
fn inner_points_blend_the_four_sides() {
    for start in [0, 2, 7] {
        let (mut m, edges) = holed(3, 3, start, false);
        let lifted = point_at(&m, at(1., 2.));
        m.vertices[lifted].z = 0.1;
        let (out, _) = fill(&m, &edges, true).unwrap();
        let mut heights: Vec<f64> = out.vertices[m.vertices.len()..]
            .iter()
            .map(|p| p.z)
            .collect();
        heights.sort_by(f64::total_cmp);
        for (height, want) in heights.iter().zip([0., 0., 0.02593, 0.07407]) {
            assert!((height - want).abs() < 1e-5, "{heights:?}");
        }
    }
}

/// FQ-04: moves border points of the open 4x2 hole, fills it and checks the
/// new open row and the middle row.
fn check_open(moved: &[(DVec3, DVec3)], open_row: [DVec3; 3], middle_row: [DVec3; 3]) {
    let (mut m, edges) = holed(4, 2, 0, true);
    let points: Vec<_> = moved.iter().map(|(from, _)| point_at(&m, *from)).collect();
    for (&v, (_, to)) in points.iter().zip(moved) {
        m.vertices[v] = *to;
    }
    let (out, _) = fill(&m, &edges, true).unwrap();
    assert_eq!(out.vertices.len(), m.vertices.len() + 6);
    for want in open_row.into_iter().chain(middle_row) {
        assert!(
            has_point(&out, m.vertices.len(), want),
            "{want}: {:?}",
            &out.vertices[m.vertices.len()..]
        );
    }
}

#[test]
fn the_open_side_copies_the_facing_side() {
    // Our hole starts at (1, 1); its right side at x 5.
    let row = |y: [f64; 3], z: [f64; 3]| [0, 1, 2].map(|i| DVec3::new(2. + i as f64, y[i], z[i]));
    check_open(
        &[(at(5., 2.), at(5., 2.4)), (at(5., 3.), at(5., 3.2))],
        row([3.05, 3.1, 3.15], [0.; 3]),
        row([2.071875, 2.2, 2.328125], [0.; 3]),
    );
    check_open(
        &[
            (at(5., 1.), DVec3::new(5., 1., 0.2)),
            (at(5., 2.), DVec3::new(5., 2., 0.5)),
            (at(5., 3.), DVec3::new(5., 3., 0.8)),
        ],
        row([3.; 3], [0.15, 0.3, 0.45]),
        row([2.; 3], [0.075, 0.15, 0.225]),
    );
    let bottom = |y: f64| [at(2., y), DVec3::new(3.2, y - 0.3, 0.4), at(4., y)];
    check_open(
        &[(at(3., 1.), DVec3::new(3.2, 0.7, 0.4))],
        bottom(3.),
        bottom(2.),
    );
}

#[test]
fn grid_pattern_refuses_other_holes() {
    // An L-shaped hole: the 2x2 hole's corner cell filled in.
    let (mut m, _) = holed(2, 2, 0, false);
    let v = |x: f64, y: f64| point_at(&m, at(x, y)) as u32;
    let corner = vec![v(2., 2.), v(3., 2.), v(3., 3.), v(2., 3.)];
    let ring = [
        v(1., 3.),
        v(1., 2.),
        v(1., 1.),
        v(2., 1.),
        v(3., 1.),
        v(3., 2.),
        v(2., 2.),
        v(2., 3.),
        v(1., 3.),
    ];
    let mut face = m.faces[0].clone();
    face.vertices = corner;
    m.faces.push(face);
    let edges: Vec<_> = ring.windows(2).map(|e| (e[0], e[1])).collect();
    assert!(fill(&m, &edges, true).is_err());
    // Facing sides with different edge counts.
    let (m, edges) = holed(4, 2, 0, true);
    assert!(fill(&m, &edges[1..], true).is_err());
    // An odd ring.
    let (m, edges) = round_hole(&[1.; 7]);
    let error = fill(&m, &edges, true).unwrap_err();
    assert!(error.contains("Grid Pattern"), "{error}");
}

/// A ring of quads round a hole whose border points, counterclockwise as the
/// ring faces, lie at these distances from the centre.
fn round_hole(reach: &[f64]) -> (Mesh, Vec<(u32, u32)>) {
    let n = reach.len() as u32;
    let place = |i: u32, r: f64| {
        let a = f64::from(i) * std::f64::consts::TAU / f64::from(n);
        at(r * a.cos(), r * a.sin())
    };
    let inner = (0..n).map(|i| place(i, reach[i as usize]));
    let points = inner.chain((0..n).map(|i| place(i, 3.))).collect();
    let faces = (0..n)
        .map(|i| vec![i, i + n, (i + 1) % n + n, (i + 1) % n])
        .collect();
    (
        mesh(points, faces),
        (0..n).map(|i| (i, (i + 1) % n)).collect(),
    )
}

/// FQ-01, FQ-03: the measured round holes.
#[test]
fn round_holes_split_squarely() {
    let (m, edges) = round_hole(&[1.; 8]);
    let (out, _) = fill(&m, &edges, true).unwrap();
    assert_eq!(out.faces.len() - m.faces.len(), 4);
    assert_eq!(out.vertices.len() - m.vertices.len(), 1);
    assert!(has_point(&out, m.vertices.len(), DVec3::ZERO));
    let (m, edges) = round_hole(&[1.; 12]);
    let (out, _) = fill(&m, &edges, true).unwrap();
    assert_eq!(out.faces.len() - m.faces.len(), 9);
    let inner = &out.vertices[m.vertices.len()..];
    assert_eq!(inner.len(), 4);
    for p in inner {
        assert!((p.length() - 0.54226).abs() < 1e-6, "{}", p.length());
    }
    assert!((m.faces.len()..out.faces.len()).all(|f| out.normal(f).z > 0.));
}

/// FQ-06: the grid's corners (the border points only one new quad uses)
/// start at the sharpest point, short side first, whichever edge was picked
/// first. A notch counts as sharp too.
#[test]
fn a_ring_starts_at_its_sharpest_point() {
    for (count, at_corners) in [(6, [0, 1, 3, 4]), (10, [0, 2, 5, 7]), (14, [0, 3, 7, 10])] {
        for (sharp, reach) in [(0, 1.8), (3, 1.8), (4, 0.1)] {
            // A notch is only the sharpest point where its neighbours are
            // close together.
            if reach < 1. && count < 14 {
                continue;
            }
            let mut distances = vec![1.; count];
            distances[sharp] = reach;
            let (m, mut edges) = round_hole(&distances);
            edges.rotate_left(2);
            let (out, _) = fill(&m, &edges, true).unwrap();
            let mut uses = vec![0; count];
            for f in &out.faces[m.faces.len()..] {
                for &v in f.vertices.iter().filter(|&&v| (v as usize) < count) {
                    uses[v as usize] += 1;
                }
            }
            let corners: Vec<_> = (0..count)
                .filter(|&i| uses[(i + sharp) % count] == 1)
                .collect();
            assert_eq!(corners, at_corners, "{count} edges, sharp point {sharp}");
        }
    }
}

/// Through the editor: one undo step each, the settings reach the mesh, and
/// a refusal changes nothing.
#[test]
fn both_commands_are_single_undo_steps() {
    let run = |m: &Mesh, edges: &[(u32, u32)], command: EdgeCommand| {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh = m.clone().into();
        e.dispatch(Command::Mode(Mode::Edge)).unwrap();
        e.scene.selection.edges = edges
            .iter()
            .map(|&(a, b)| (a.min(b), a.max(b)))
            .collect::<Vec<_>>()
            .into();
        let (before, steps) = (e.scene.clone(), e.history.undo.len());
        let fills = matches!(command, EdgeCommand::FillQuads | EdgeCommand::FillQuadsGrid);
        let result = e.dispatch(Command::EdgeCommand(command));
        if result.is_err() {
            assert_eq!(e.scene, before);
            assert_eq!(e.history.undo.len(), steps);
            return None;
        }
        assert_eq!(e.history.undo.len(), steps + 1);
        // GQ-02: Grow Quads leaves nothing selected; FQ-05: Fill Quads keeps
        // the border.
        let kept = if fills { edges.len() } else { 0 };
        assert_eq!(e.scene.selection.edges.len(), kept);
        assert_eq!(e.scene.selection.mode, Mode::Edge);
        let made = e.scene.active().unwrap().mesh.clone();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*e.scene.active().unwrap().mesh, *m);
        assert_eq!(e.scene.selection.edges.len(), edges.len());
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene.active().unwrap().mesh, made);
        Some(made.vertices.len())
    };
    let by = EdgeCommand::GrowQuadsBy;
    let (m, edges, _) = leaning_row();
    assert_eq!(run(&m, &edges, by(0.)), Some(9));
    assert_eq!(run(&m, &[], by(0.)), None);
    assert_eq!(run(&m, &edges, by(f64::NAN)), None);
    let (m, edges) = holed(3, 3, 0, false);
    let points = m.vertices.len();
    assert_eq!(
        run(&m, &edges, EdgeCommand::FillQuadsGrid),
        Some(points + 4)
    );
    assert_eq!(run(&m, &edges, EdgeCommand::FillQuads), Some(points));
}
