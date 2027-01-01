//! The Boolean seam (BOOL-30, DRILL-22): the edges the latest Boolean or
//! drill made where the surfaces cross, and `operandi.select.booleanSeam`.
use glam::DVec3;
use operandi_core::slicing::boolean_seam::boolean_seam;
use operandi_core::*;
use std::collections::BTreeSet;

const SELECT: &str = "operandi.select.booleanSeam";

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}

/// One cube item per `(lo, hi)`; the first is selected.
fn cubes(list: &[(f64, f64)]) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for &(lo, hi) in list {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        let (centre, size) = (DVec3::splat((lo + hi) / 2.), DVec3::splat(hi - lo));
        item.mesh = Mesh::box_mesh(centre, size, 0).unwrap().into();
        ids.push(item.id);
    }
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    e.synchronize_identities().unwrap();
    (e, ids)
}

fn boolean(e: &mut Editor, op: BooleanOp) {
    let options = BooleanOptions {
        op,
        ..Default::default()
    };
    e.dispatch(Command::Boolean(options)).unwrap();
}

fn mesh(e: &Editor, id: u64) -> &Mesh {
    &e.scene.item(id).unwrap().mesh
}

/// The seam as pairs of places, so point numbers don't matter.
fn places(m: &Mesh) -> BTreeSet<[[i64; 3]; 2]> {
    let at = |v: u32| {
        (m.vertices[v as usize] * 1e6)
            .round()
            .as_i64vec3()
            .to_array()
    };
    (boolean_seam(m).into_iter().flatten())
        .map(|&(a, b)| {
            let mut ends = [at(a), at(b)];
            ends.sort_unstable();
            ends
        })
        .collect()
}

/// Cube -1..1 and cube 0..2 cross on a loop of six edges from (1,0,0)
/// round to (0,0,1).
fn is_the_reference_loop(m: &Mesh) {
    let seam = places(m);
    assert_eq!(seam.len(), 6, "{seam:?}");
    let ends: BTreeSet<[i64; 3]> = seam.iter().flatten().copied().collect();
    let one = 1_000_000;
    let expected = [
        [one, 0, 0],
        [0, one, 0],
        [0, 0, one],
        [one, one, 0],
        [one, 0, one],
        [0, one, one],
    ];
    assert_eq!(ends, expected.into());
}

#[test]
fn every_operation_keeps_the_crossing_line() {
    for op in [
        BooleanOp::Union,
        BooleanOp::Intersect,
        BooleanOp::Subtract,
        BooleanOp::Add,
    ] {
        let (mut e, ids) = cubes(&[(-1., 1.), (0., 2.)]);
        boolean(&mut e, op);
        is_the_reference_loop(mesh(&e, ids[0]));
    }
}

#[test]
fn union_all_keeps_the_line_between_its_own_pieces() {
    let (mut e, ids) = cubes(&[(-1., 1.)]);
    let item = e.scene.item_mut(ids[0]).unwrap();
    let mut both = (*item.mesh).clone();
    let second = Mesh::box_mesh(DVec3::ONE, DVec3::splat(2.), 0).unwrap();
    append_mesh(&mut both, second).unwrap();
    item.mesh = both.into();
    e.synchronize_identities().unwrap();
    boolean(&mut e, BooleanOp::UnionAll);
    is_the_reference_loop(mesh(&e, ids[0]));
}

/// A cutter in two parts that touch side to side, as some letters are: the
/// line where the parts met was there before the cut.
#[test]
fn where_the_cutters_own_parts_touch_is_no_seam() {
    let part = |x: f64| {
        let middle = DVec3::new(x, 0., 1.);
        Mesh::box_mesh(middle, DVec3::new(0.5, 0.5, 1.), 0).unwrap()
    };
    let (mut e, ids) = cubes(&[(-1., 1.), (0., 1.)]);
    let mut cutter = part(-0.25);
    let count = cutter.vertices.len() as u32;
    let other = part(0.25);
    cutter.vertices.extend(other.vertices.iter());
    let mut faces = cutter.faces.to_vec();
    faces.extend(other.faces.iter().cloned().map(|mut f| {
        f.vertices.iter_mut().for_each(|v| *v += count);
        f
    }));
    cutter.faces = faces.into();
    e.scene.item_mut(ids[1]).unwrap().mesh = cutter.into();
    boolean(&mut e, BooleanOp::Subtract);
    let m = mesh(&e, ids[0]);
    // That line is still an edge of the hole's floor.
    let met = |p: u32| (m.vertices[p as usize] * DVec3::new(1., 0., 1.)) == DVec3::Z * 0.5;
    assert!(m.edges().iter().any(|&(a, b)| met(a) && met(b)));
    let seam = boolean_seam(m).unwrap();
    assert!(!seam.is_empty());
    for &(a, b) in seam {
        let [a, b] = [a, b].map(|p| m.vertices[p as usize]);
        assert!(a.z == 1. && b.z == 1., "{a} {b}");
    }
}

#[test]
fn one_command_selects_it_as_one_undo_step() {
    let (mut e, ids) = cubes(&[(-1., 1.), (0., 2.)]);
    boolean(&mut e, BooleanOp::Subtract);
    let steps = e.history.undo.len();
    let before = e.scene.selection.clone();
    run(&mut e, SELECT).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    let picked: BTreeSet<(u32, u32)> = e.scene.selection.edges.iter().copied().collect();
    assert_eq!(Some(&picked), boolean_seam(mesh(&e, ids[0])));
    assert_eq!(e.history.undo.len(), steps + 1);
    run(&mut e, &format!("{SELECT} mode:remove")).unwrap();
    assert!(e.scene.selection.edges.is_empty());
    run(&mut e, &format!("{SELECT} mode:add")).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 6);
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.selection, before);
}

#[test]
fn a_mesh_without_a_cut_is_refused_and_unchanged() {
    let (mut e, _) = cubes(&[(-1., 1.)]);
    let before = e.scene.clone();
    let why = run(&mut e, SELECT).unwrap_err();
    assert!(why.contains("No Boolean seam"), "{why}");
    assert!(run(&mut e, &format!("{SELECT} mode:toggle")).is_err());
    assert_eq!(e.scene, before);
}

/// The latest cut's edges take the place of an earlier one's, and a cut
/// that meets nothing leaves none.
#[test]
fn the_latest_cut_wins() {
    let (mut e, ids) = cubes(&[(-1., 1.), (0., 2.), (-2., -0.5)]);
    e.scene.item_mut(ids[2]).unwrap().visible = false;
    boolean(&mut e, BooleanOp::Subtract);
    let first = places(mesh(&e, ids[0]));
    e.scene.item_mut(ids[1]).unwrap().visible = false;
    e.scene.item_mut(ids[2]).unwrap().visible = true;
    boolean(&mut e, BooleanOp::Subtract);
    let second = places(mesh(&e, ids[0]));
    assert_eq!(second.len(), 6);
    assert!(first.is_disjoint(&second));
    boolean(&mut e, BooleanOp::Subtract);
    assert!(boolean_seam(mesh(&e, ids[0])).is_none());
}

#[test]
fn drills_keep_their_cut_line() {
    for line in ["poly.solidDrill mode:slice", "poly.solidDrill mode:tunnel"] {
        let (mut e, ids) = cubes(&[(-1., 1.), (0., 2.)]);
        run(&mut e, line).unwrap();
        is_the_reference_loop(mesh(&e, ids[0]));
    }
}

/// It isn't a selection set of the user's, follows a later edit, and is
/// there again after saving and opening.
#[test]
fn it_stays_out_of_the_set_lists_and_follows_edits_and_files() {
    let (mut e, ids) = cubes(&[(-1., 1.), (0., 2.)]);
    boolean(&mut e, BooleanOp::Subtract);
    let m = mesh(&e, ids[0]);
    assert!(selection_sets::set_names(m, SetKind::Edge).is_empty());
    // Delete the polygon furthest from the cut; the points renumber.
    let far = (0..m.faces.len())
        .find(|&f| {
            m.faces[f]
                .vertices
                .iter()
                .all(|&v| m.vertices[v as usize].x == -1.)
        })
        .unwrap();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![far as u32].into();
    run(&mut e, "delete").unwrap();
    is_the_reference_loop(mesh(&e, ids[0]));
    let saved = persistence::encode(&e.scene).unwrap();
    let opened = persistence::decode(&saved).unwrap();
    is_the_reference_loop(&opened.item(ids[0]).unwrap().mesh);
}
