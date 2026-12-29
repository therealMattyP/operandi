//! Edge Chamfer ending inside a flat surface at every Segments (EBC-Q-MIT3).
//! With an even number the end's middle row lands on the kept point, and the
//! chamfer used to be refused ("Degenerate face").
use glam::DVec3;
use operandi_core::*;

/// A grid of 4 x 4 unit squares around the origin; its height from `z`.
fn grid(z: impl Fn(f64) -> f64) -> Mesh {
    let square = |p: u32| Face {
        vertices: vec![p, p + 1, p + 6, p + 5],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: (0..25)
            .map(|i| (f64::from(i % 5) - 2., f64::from(i / 5) - 2.))
            .map(|(x, y)| DVec3::new(x, y, z(x)))
            .collect(),
        faces: (0..16).map(|i| square(i % 4 + 5 * (i / 4))).collect(),
        ..Default::default()
    }
}
fn at(x: i32, y: i32) -> u32 {
    ((x + 2) + 5 * (y + 2)) as u32
}

fn chamfer(m: &Mesh, edges: &[(u32, u32)], segments: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows: segments,
        depth: 100.,
        chamfer: true,
        options: EdgeBevelOptions::default(),
    };
    let made = edge_bevel_with(m, edges, &settings, None).unwrap().mesh;
    made.validate().unwrap();
    made
}

/// The surface seen from above, polygons facing down counting against it.
fn seen_area(m: &Mesh) -> f64 {
    let twice = |f: &Face| {
        let p = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
        (0..f.vertices.len())
            .map(|i| p(i).cross(p(i + 1)).z)
            .sum::<f64>()
    };
    m.faces.iter().map(twice).sum::<f64>() / 2.
}

/// The runs, by name: from the border to the middle, one edge inside, a
/// turn, and a straight run with both ends inside.
fn runs() -> [(&'static str, Vec<(u32, u32)>); 4] {
    let up = (at(0, -1), at(0, 0));
    let right = (at(0, 0), at(1, 0));
    [
        ("border", vec![(at(0, -2), at(0, -1)), up]),
        ("inside", vec![up]),
        ("turn", vec![up, right]),
        ("straight", vec![(at(-1, 0), at(0, 0)), right]),
    ]
}

#[test]
fn an_end_inside_a_flat_surface_takes_any_segments() {
    let flat = grid(|_| 0.);
    let fold = grid(|x| -0.5 * x.abs());
    for (shape, m) in [("flat", &flat), ("fold", &fold)] {
        for (name, edges) in runs() {
            for segments in 1..=8 {
                let made = chamfer(m, &edges, segments);
                let area = seen_area(&made);
                assert!(
                    (area - 16.).abs() < 1e-9,
                    "{shape} {name} {segments}: {area}"
                );
            }
        }
    }
}

/// The reference has 32 points and 23 polygons for the border run: it keeps
/// the end's middle row and the old point as two points in one place, one
/// polygon of no size between them and two that double the surface.
#[test]
fn two_segments_leave_one_point_at_the_end() {
    let m = grid(|_| 0.);
    let counts = runs().map(|(_, edges)| {
        let made = chamfer(&m, &edges, 2);
        (made.vertices.len(), made.faces.len())
    });
    assert_eq!(counts, [(31, 20), (29, 18), (33, 21), (31, 20)]);
    let made = chamfer(&m, &runs()[0].1, 2);
    let on_end = made.vertices.iter().filter(|p| p.length() < 1e-9);
    assert_eq!(on_end.count(), 1);
}

#[test]
fn the_tool_drops_undoes_and_redoes_it() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid(|_| 0.).into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = runs()[1].1.clone().into();
    let before = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 0.1;
    p.chamfer.segments = 2;
    e.dispatch(Command::Preview(p)).unwrap();
    let shown = e.scene.active().unwrap().mesh.clone();
    assert_eq!(shown.faces.len(), 18);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, shown);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, shown);
}
