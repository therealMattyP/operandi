//! Slide's direction rule and Duplicate option (slide fixes spec SL-02 and
//! SL-05; both provisional). The measured direction cases themselves run
//! in edge_slide_measured.rs.
use glam::{DVec2, DVec3};
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "M".into(),
        material_label: None,
        smooth: false,
        part: None,
    }
}

/// The 3×3 grid: 16 points, 9 quads, point `4 * y + x` at (x, y, 0).
fn g3() -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            vertices.push(DVec3::new(x as f64, y as f64, 0.));
        }
    }
    let mut faces = Vec::new();
    for y in 0..3u32 {
        for x in 0..3u32 {
            let v = 4 * y + x;
            faces.push(face(&[v, v + 1, v + 5, v + 4]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The loop at x = 1.
const COLUMN: [(u32, u32); 3] = [(1, 5), (5, 9), (9, 13)];

fn duplicate() -> SlideExtras {
    SlideExtras {
        duplicate: true,
        ..Default::default()
    }
}

fn slide(mesh: &Mesh, edges: &[(u32, u32)], amount: f64) -> (Mesh, Vec<(u32, u32)>) {
    edge_slide_extra(mesh, edges, amount, false, None, &SlideExtras::default()).unwrap()
}

/// The x of every point of `edges`, sorted.
fn xs(mesh: &Mesh, edges: &[(u32, u32)]) -> Vec<f64> {
    let mut xs: Vec<f64> = edges
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .map(|v| (mesh.vertices[v as usize].x * 1e9).round() / 1e9)
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    xs
}

#[test]
fn direction_ignores_winding_numbering_and_pick_order() {
    let (base, _) = slide(&g3(), &COLUMN, 0.5);
    assert_eq!(xs(&base, &COLUMN), vec![0.5]);
    // Every polygon wound the other way.
    let mut flipped = g3();
    for f in flipped.faces.iter_mut() {
        f.vertices.reverse();
    }
    let (m, _) = slide(&flipped, &COLUMN, 0.5);
    assert_eq!(m.vertices, base.vertices);
    // Edges picked in reverse, each from its other end.
    let picked: Vec<(u32, u32)> = COLUMN.iter().rev().map(|&(a, b)| (b, a)).collect();
    let (m, _) = slide(&g3(), &picked, 0.5);
    assert_eq!(m.vertices, base.vertices);
    // Points numbered backwards.
    let mut renumbered = g3();
    renumbered.vertices.reverse();
    for f in renumbered.faces.iter_mut() {
        f.vertices.iter_mut().for_each(|v| *v = 15 - *v);
    }
    let column: Vec<(u32, u32)> = COLUMN.iter().map(|&(a, b)| (15 - a, 15 - b)).collect();
    let (m, _) = slide(&renumbered, &column, 0.5);
    assert_eq!(xs(&m, &column), vec![0.5]);
}

/// A three-column strip: row `i` has points at x - 1, x and x + 1 (at
/// height `ys[i]`), numbered 3i, 3i + 1, 3i + 2. Returns it with the middle
/// column's edges.
fn strip(xs: &[f64], ys: &[f64]) -> (Mesh, Vec<(u32, u32)>) {
    let mut vertices = Vec::new();
    for (&x, &y) in xs.iter().zip(ys) {
        for dx in [-1., 0., 1.] {
            vertices.push(DVec3::new(x + dx, y, 0.));
        }
    }
    let mut faces = Vec::new();
    let mut middle = Vec::new();
    for i in 0..xs.len() as u32 - 1 {
        let (a, b) = (3 * i, 3 * i + 3);
        faces.push(face(&[a, a + 1, b + 1, b]));
        faces.push(face(&[a + 1, a + 2, b + 2, b + 1]));
        middle.push((a + 1, b + 1));
    }
    let mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    };
    (mesh, middle)
}

/// Which way (+1 or -1 in X) a straight or slanted loop moves at 50 %.
fn moved_x(xs: &[f64], ys: &[f64]) -> f64 {
    let (mesh, middle) = strip(xs, ys);
    let (m, _) = slide(&mesh, &middle, 0.5);
    (m.vertices[1].x - mesh.vertices[1].x).signum()
}

#[test]
fn positive_slides_toward_the_mesh_origin() {
    let ys = [0., 1., 2., 3.];
    // SL-02 straight loops: moved grids, a centred grid, and a tie.
    assert_eq!(moved_x(&[1.; 4], &ys), -1.);
    assert_eq!(moved_x(&[11.; 4], &ys), -1.);
    assert_eq!(moved_x(&[-9.; 4], &ys), 1.);
    assert_eq!(moved_x(&[1.; 4], &[10., 11., 12., 13.]), -1.);
    assert_eq!(moved_x(&[-0.5; 4], &[-1.5, -0.5, 0.5, 1.5]), 1.);
    assert_eq!(moved_x(&[0.; 4], &ys), -1., "a tie goes to -X");
    // Slanted loops crossing the origin that the rule gets right.
    assert_eq!(moved_x(&[-0.75, -0.25, 0.25, 0.75], &ys), 1.);
    assert_eq!(moved_x(&[-0.55, -0.05, 0.45, 0.95], &ys), 1.);
    assert_eq!(moved_x(&[0.9, 0.5, 0.1, -0.9], &[-3., -2., -1., 0.]), -1.);
}

/// SL-02 known differences (not failures): four measured slanted loops
/// crossing the origin that slide the other way from the rule that the
/// first edge decides (ESC-02; x of each row's loop point, rows y = 0..3,
/// and the measured way).
const KNOWN_DIFFERENT: [([f64; 4], [f64; 4], f64); 4] = [
    ([0.75, 0.25, -0.25, -0.75], [0., 1., 2., 3.], 1.),
    ([0.1, 0.1, 0.1, -3.], [0., 1., 2., 3.], -1.),
    ([-0.1, 3., 3., 3.], [0., 1., 2., 3.], 1.),
    ([0.2, 0.2, -3., -3.], [0., 1., 2., 3.], -1.),
];

#[test]
fn known_direction_differences_stay_as_listed() {
    for (xs, ys, measured) in KNOWN_DIFFERENT {
        assert_eq!(moved_x(&xs, &ys), -measured, "{xs:?}");
    }
}

#[test]
fn moving_the_item_changes_nothing() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = g3().into();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(-10., 0., 0.);
    e.scene.selection.mode = Mode::Edge;
    e.synchronize_identities().unwrap();
    e.scene.selection.edges = COLUMN.to_vec().into();
    e.dispatch(Command::Activate(Tool::EdgeSlide)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.shift = 0.5;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_eq!(xs(&e.scene.active().unwrap().mesh, &COLUMN), vec![0.5]);
}

#[test]
fn linear_picks_the_side_and_never_merges() {
    let linear = |direction: DVec3| SlideExtras {
        linear: true,
        direction,
        ..Default::default()
    };
    let run = |amount: f64, x: &SlideExtras| {
        edge_slide_extra(&g3(), &COLUMN, amount, false, None, x).unwrap()
    };
    let (m, _) = run(0.5, &linear(DVec3::X));
    assert_eq!(xs(&m, &COLUMN), vec![1.5]);
    let (m, _) = run(0.5, &linear(DVec3::NEG_X));
    assert_eq!(xs(&m, &COLUMN), vec![0.5]);
    // A slanted direction picks the same rails.
    let (d, _) = run(0.5, &linear(DVec3::new(-1., 1., 0.)));
    assert_eq!(d.vertices, m.vertices);
    let (m, _) = run(0.5, &linear(DVec3::ZERO));
    assert!(m == g3(), "no direction, no slide");
    let (m, sel) = run(1.5, &linear(DVec3::NEG_X));
    assert_eq!(m.vertices.len(), 16, "Linear doesn't merge");
    assert_eq!(xs(&m, &sel), vec![-0.5]);
    // Landing exactly on the neighbour without merging would leave
    // zero-width polygons, so it's refused (not measured).
    let r = edge_slide_extra(&g3(), &COLUMN, 1., false, None, &linear(DVec3::NEG_X));
    assert!(r.is_err());
    // Use Handle Vector and Loop Slide off change nothing.
    let handle = SlideExtras {
        use_handle_vector: true,
        loop_slide: false,
        ..linear(DVec3::NEG_X)
    };
    let (h, _) = run(0.5, &handle);
    let (m, _) = run(0.5, &linear(DVec3::NEG_X));
    assert_eq!(h.vertices, m.vertices);
}

#[test]
fn duplicate_leaves_the_loop_and_slides_a_copy() {
    let before = g3();
    let (m, after) = edge_slide_extra(&before, &COLUMN, 0.5, false, None, &duplicate()).unwrap();
    assert_eq!((m.vertices.len(), m.faces.len()), (20, 12));
    for v in [1, 5, 9, 13] {
        assert_eq!(m.vertices[v], before.vertices[v], "the original stays");
    }
    // Both the original and the copy are selected.
    assert_eq!(after.len(), 6);
    assert_eq!(xs(&m, &after), vec![0.5, 1.]);
    m.validate().unwrap();
    // The other way: the copy lands between the loop and x = 2.
    let (m, after) = edge_slide_extra(&before, &COLUMN, -0.25, false, None, &duplicate()).unwrap();
    assert_eq!(xs(&m, &after), vec![1., 1.25]);
    // Distance works the same way.
    let (m, after) = edge_slide_extra(&before, &COLUMN, 0.75, true, None, &duplicate()).unwrap();
    assert_eq!(xs(&m, &after), vec![0.25, 1.]);
}

#[test]
fn duplicate_segments_add_even_rows() {
    let extras = SlideExtras {
        segments: 2,
        ..duplicate()
    };
    let (m, _) = edge_slide_extra(&g3(), &COLUMN, 0.5, false, None, &extras).unwrap();
    assert_eq!((m.vertices.len(), m.faces.len()), (28, 18));
    let mut new_xs: Vec<f64> = m.vertices[16..]
        .iter()
        .map(|p| (p.x * 1e6).round() / 1e6)
        .collect();
    new_xs.sort_by(f64::total_cmp);
    new_xs.dedup();
    assert_eq!(new_xs, vec![0.5, 0.666667, 0.833333]);
    m.validate().unwrap();
}

#[test]
fn duplicate_at_the_neighbour_merges_into_it() {
    let (m, after) = edge_slide_extra(&g3(), &COLUMN, 1., false, None, &duplicate()).unwrap();
    assert!(m == g3(), "nothing is added");
    assert_eq!(xs(&m, &after), vec![0., 1.]);
    let r = edge_slide_extra(&g3(), &COLUMN, 1.5, false, None, &duplicate());
    assert!(r.unwrap_err().contains("between 0% and 100%"));
}

#[test]
fn duplicate_of_an_open_chain_leaves_a_five_sided_end() {
    // Edges 1–5–9: the copy's top point sits on edge 9–8, which the
    // polygon above shares, so that polygon gets five sides.
    let (m, after) = edge_slide_extra(&g3(), &COLUMN[..2], 0.5, false, None, &duplicate()).unwrap();
    assert_eq!((m.vertices.len(), m.faces.len()), (19, 11));
    assert_eq!(xs(&m, &after), vec![0.5, 1.]);
    assert_eq!(m.faces.iter().filter(|f| f.vertices.len() == 5).count(), 1);
    m.validate().unwrap();
}

#[test]
fn duplicate_carries_uvs_and_curvature() {
    let mut mesh = g3();
    for f in mesh.faces.iter_mut() {
        f.uv = Some(
            f.vertices
                .iter()
                .map(|&v| DVec2::new(v as f64, 0.))
                .collect(),
        );
    }
    let (m, _) = edge_slide_extra(&mesh, &COLUMN, 0.5, false, None, &duplicate()).unwrap();
    for f in m.faces.iter() {
        assert_eq!(f.uv.as_ref().map(Vec::len), Some(f.vertices.len()));
    }
    let curved = SlideExtras {
        preserve_curvature: true,
        ..duplicate()
    };
    let (m, after) = edge_slide_extra(&g3(), &COLUMN, 0.5, false, None, &curved).unwrap();
    // A flat grid's curve is the straight edge.
    assert_eq!(xs(&m, &after), vec![0.5, 1.]);
}

#[test]
fn duplicate_through_the_tool_undoes_in_one_step() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = g3().into();
    e.scene.selection.mode = Mode::Edge;
    e.synchronize_identities().unwrap();
    e.scene.selection.edges = COLUMN.to_vec().into();
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::EdgeSlide)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.shift = 0.5;
    p.slide_extras.duplicate = true;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let mesh = &e.scene.active().unwrap().mesh;
    assert_eq!(mesh.vertices.len(), 20);
    assert_eq!(xs(mesh, &e.scene.selection.edges), vec![0.5, 1.]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}
