//! Unbevel against the measured rules (UNB-xx, unbevel-2026-12-31) and our
//! own: what it can't take back changes nothing.
use glam::DVec3;
use operandi_core::*;

type Edges = Vec<(u32, u32)>;

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap()
}
/// The 1 m cube's edges along axis `axis` (0 X, 1 Y).
fn edges_along(m: &Mesh, axis: usize) -> Edges {
    let d = |a: u32, b: u32| (m.vertices[a as usize] - m.vertices[b as usize]).abs()[axis];
    let along = |&(a, b): &(u32, u32)| d(a, b) > 0.5;
    m.edges().into_iter().filter(along).collect()
}
fn beveled(picked: &[(u32, u32)], rows: u32) -> Mesh {
    edge_bevel_geometry(&cube(), picked, 0.1, rows, 100., false)
        .unwrap()
        .0
}
/// The edges of `m` for which `keep` holds, given their two ends.
fn pick(m: &Mesh, keep: impl Fn(DVec3, DVec3) -> bool) -> Edges {
    let p = |v: u32| m.vertices[v as usize];
    let keep = |&(a, b): &(u32, u32)| keep(p(a), p(b));
    m.edges().into_iter().filter(keep).collect()
}
fn long(p: DVec3, q: DVec3) -> bool {
    p.distance(q) > 0.5
}
/// On the beveled edge along X at `top`: past both of its flat sides' start.
fn on_bevel(p: DVec3, top: DVec3) -> bool {
    (p - top).y.abs() < 0.1 + 1e-9 && (p - top).z.abs() < 0.1 + 1e-9
}

/// One edge along X beveled: the mesh and the edge's old middle.
fn one_edge(rows: u32) -> (Mesh, DVec3) {
    let c = cube();
    let e = edges_along(&c, 0)[0];
    let top = (c.vertices[e.0 as usize] + c.vertices[e.1 as usize]) / 2.;
    (beveled(&[e], rows), top)
}

fn editor(mesh: &Mesh, edges: &Edges) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.clone().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edges.clone().into();
    e
}
/// Unbevels, checks that the exact cube is back, and undoes it.
fn gives_the_cube(mesh: &Mesh, edges: &Edges, what: &str) -> usize {
    let mut e = editor(mesh, edges);
    let before = e.scene.clone();
    e.dispatch(Command::EdgeCommand(EdgeCommand::Unbevel))
        .unwrap_or_else(|why| panic!("{what}: {why}"));
    let out = e.scene.active().unwrap().mesh.clone();
    assert_eq!((out.vertices.len(), out.faces.len()), (8, 6), "{what}");
    for v in out.vertices.iter() {
        let corner = v.abs().abs_diff_eq(DVec3::splat(0.5), 1e-9);
        assert!(corner, "{what}: {v}");
    }
    assert!(out.faces.iter().all(|f| f.vertices.len() == 4), "{what}");
    let selected = e.scene.selection.edges.len();
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before, "{what}");
    selected
}
fn refused(mesh: &Mesh, edges: &Edges, what: &str) {
    let mut e = editor(mesh, edges);
    let before = e.clone();
    let done = e.dispatch(Command::EdgeCommand(EdgeCommand::Unbevel));
    assert!(done.is_err(), "{what}");
    assert!(e == before, "{what}");
}

#[test]
fn one_beveled_edge_comes_back_from_the_edges_across_it() {
    // UNB-10, UNB-11, UNB-17.
    for rows in [1, 2, 6] {
        let (m, top) = one_edge(rows);
        let across = pick(&m, |p, q| {
            !long(p, q) && on_bevel(p, top) && on_bevel(q, top)
        });
        assert_eq!(across.len(), 2 * rows as usize);
        assert_eq!(gives_the_cube(&m, &across, &format!("{rows} rows")), 0);
        // Ours for UNB-15 and UNB-16, where the reference does nothing or
        // destroys the mesh.
        let one_end = pick(&m, |p, q| {
            !long(p, q) && on_bevel(p, top) && on_bevel(q, top) && p.x > 0.
        });
        refused(&m, &one_end, "one end");
        refused(&m, &across[1..].to_vec(), "one edge missing");
    }
}

#[test]
fn one_beveled_edge_comes_back_from_the_edges_along_it() {
    for rows in [1, 2, 4, 6] {
        let (m, top) = one_edge(rows);
        let all = pick(&m, |p, q| {
            long(p, q) && on_bevel(p, top) && on_bevel(q, top)
        });
        assert_eq!(all.len(), rows as usize + 1);
        gives_the_cube(&m, &all, &format!("all of {rows} rows"));
        // The two outer ones, on the flat sides.
        let flat = |p: DVec3| (p.y.abs() - 0.5).abs() < 1e-9 || (p.z.abs() - 0.5).abs() < 1e-9;
        let outer = pick(&m, |p, q| {
            long(p, q) && on_bevel(p, top) && on_bevel(q, top) && flat(p)
        });
        assert_eq!(outer.len(), 2);
        let sharp = gives_the_cube(&m, &outer, &format!("outer of {rows} rows"));
        assert_eq!(sharp, 1, "the sharp edge is selected");
        refused(&m, &outer[1..].to_vec(), "a single edge");
    }
}

#[test]
fn four_upright_beveled_edges_come_back() {
    // The flat sides look like rows here: quads between two long edges.
    let c = cube();
    for rows in [1, 2, 4] {
        let m = beveled(&edges_along(&c, 1), rows);
        gives_the_cube(&m, &pick(&m, long), &format!("{rows} rows"));
    }
}

#[test]
fn a_cube_with_every_edge_beveled_comes_back() {
    // Ours: the reference never gives a clean cube back (UNB-20..23).
    for (rows, count) in [(1, 24), (2, 36), (4, 60)] {
        let m = beveled(&cube().edges(), rows);
        let edges = pick(&m, long);
        assert_eq!(edges.len(), count);
        gives_the_cube(&m, &edges, &format!("{rows} rows"));
    }
}

#[test]
fn two_edges_in_a_corner_and_a_closed_loop_come_back() {
    // UNB-24, UNB-25; UNB-28 for Edge Chamfer.
    let c = cube();
    let top = pick(&c, |p, q| p.y > 0. && q.y > 0.);
    let meet = |a: (u32, u32), b: (u32, u32)| a.0 == b.0 || a.0 == b.1 || a.1 == b.0 || a.1 == b.1;
    let second = *top[1..].iter().find(|&&e| meet(top[0], e)).unwrap();
    for (picked, name) in [(vec![top[0], second], "corner"), (top.clone(), "loop")] {
        for (rows, chamfer) in [(1, false), (6, false), (1, true), (3, true)] {
            let (m, _) = edge_bevel_geometry(&c, &picked, 0.1, rows, 100., chamfer).unwrap();
            let what = format!("{name}, {rows} rows, chamfer {chamfer}");
            let across = pick(&m, |p, q| !long(p, q));
            assert_eq!(gives_the_cube(&m, &across, &what), 0);
            // Ours: the edges along it.
            let sides = pick(&m, |p, q| {
                let inner = |p: DVec3| p.y > 0.39;
                let plain =
                    |p: DVec3| (p.x.abs() - 0.5).abs() < 1e-9 && (p.z.abs() - 0.5).abs() < 1e-9;
                long(p, q) && inner(p) && inner(q) && !(plain(p) && plain(q) && p.y == 0.5)
            });
            gives_the_cube(&m, &sides, &format!("{what}, along"));
        }
    }
}

#[test]
fn a_slanted_side_gives_the_old_edge() {
    // UNB-27: the front leans 60 degrees from the ground.
    let mut m = cube();
    let slant = 1. / 60f64.to_radians().tan();
    for v in m.vertices.iter_mut().filter(|v| v.z > 0. && v.y > 0.) {
        v.z -= slant;
    }
    let old = m.clone();
    let front = |p: DVec3| p.y > 0. && (p.z - (0.5 - slant)).abs() < 1e-9;
    let edge = pick(&m, |p, q| front(p) && front(q));
    for rows in [1, 6] {
        let (m, _) = edge_bevel_geometry(&old, &edge, 0.1, rows, 100., false).unwrap();
        let across = pick(&m, |p, q| p.distance(q) < 0.25);
        let (out, _) = edge_command_geometry(&m, &across, EdgeCommand::Unbevel).unwrap();
        assert_eq!((out.vertices.len(), out.faces.len()), (8, 6));
        for v in old.vertices.iter() {
            assert!(out.vertices.iter().any(|p| p.abs_diff_eq(*v, 1e-9)), "{v}");
        }
        let z = out.vertices.iter().filter(|p| front(**p)).count();
        assert_eq!(z, 2);
    }
}

#[test]
fn points_and_polygons_left_selected_in_other_modes_dont_stop_it() {
    let (m, top) = one_edge(1);
    let edges = pick(&m, |p, q| {
        long(p, q) && on_bevel(p, top) && on_bevel(q, top)
    });
    let mut e = editor(&m, &edges);
    e.scene.selection.vertices = (0..m.vertices.len() as u32).collect();
    e.scene.selection.faces = (0..m.faces.len() as u32).collect();
    let before = e.scene.clone();
    e.dispatch(Command::EdgeCommand(EdgeCommand::Unbevel))
        .unwrap();
    // The old numbers mean other points and polygons now.
    assert!(e.scene.selection.vertices.is_empty());
    assert!(e.scene.selection.faces.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

#[test]
fn edges_with_no_bevel_are_refused() {
    let c = cube();
    refused(&c, &edges_along(&c, 0), "a plain cube's four edges");
    refused(&c, &c.edges().to_vec(), "all of a plain cube's edges");
    refused(&c, &c.edges()[..2].to_vec(), "two of a plain cube's edges");
}
