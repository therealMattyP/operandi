//! Union All and overlapping pieces (booleans/BOOLEAN-TYPES.md, BTY-01..12).
//! Reference cubes: A -1..1, B 0..2 and C -2..0; A and B share one mesh.
use glam::{DVec3, IVec3};
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::*;
use serde_json::json;
use std::collections::HashMap;

fn block(lo: DVec3, hi: DVec3, material: &str) -> Mesh {
    let mut m = Mesh::box_mesh((lo + hi) * 0.5, hi - lo, 0).unwrap();
    for f in &mut m.faces {
        f.material = material.into();
    }
    m
}
fn cube(lo: f64, hi: f64, material: &str) -> Mesh {
    block(DVec3::splat(lo), DVec3::splat(hi), material)
}
fn together(parts: impl IntoIterator<Item = Mesh>) -> Mesh {
    let mut parts = parts.into_iter();
    let mut all = parts.next().unwrap();
    for part in parts {
        append_mesh(&mut all, part).unwrap();
    }
    all
}
fn a_and_b() -> Mesh {
    together([cube(-1., 1., "A"), cube(0., 2., "B")])
}
/// `m` with every polygon facing the other way.
fn flipped(mut m: Mesh) -> Mesh {
    for f in &mut m.faces {
        f.vertices.reverse();
    }
    m
}

fn add_item(e: &mut Editor, m: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = m.into();
    item.id
}
/// One item per mesh, the first selected.
fn scene(meshes: impl IntoIterator<Item = Mesh>) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    let ids: Vec<u64> = meshes.into_iter().map(|m| add_item(&mut e, m)).collect();
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    (e, ids)
}
fn mesh(e: &Editor, id: u64) -> Mesh {
    (*e.scene.item(id).unwrap().mesh).clone()
}
fn run(e: &mut Editor, op: BooleanOp) -> Result<()> {
    e.dispatch(Command::Boolean(BooleanOptions {
        op,
        ..Default::default()
    }))
}
/// Union All on one mesh holding `parts`.
fn union_all(parts: impl IntoIterator<Item = Mesh>) -> Result<Mesh> {
    let (mut e, ids) = scene([together(parts)]);
    run(&mut e, BooleanOp::UnionAll)?;
    Ok(mesh(&e, ids[0]))
}

fn volume(m: &Mesh) -> f64 {
    let mut v = 0.;
    for f in &m.faces {
        let p = |i: usize| m.vertices[f.vertices[i] as usize];
        for i in 1..f.vertices.len() - 1 {
            v += p(0).dot(p(i).cross(p(i + 1)));
        }
    }
    v / 6.
}
fn watertight(m: &Mesh) -> bool {
    let mut uses: HashMap<(u32, u32), i32> = HashMap::new();
    for f in &m.faces {
        for i in 0..f.vertices.len() {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % f.vertices.len()]);
            *uses.entry((a, b)).or_default() += 1;
        }
    }
    uses.iter()
        .all(|(&(a, b), &n)| n == 1 && uses.get(&(b, a)) == Some(&1))
}
#[track_caller]
fn check(m: &Mesh, polygons: usize, vol: f64) {
    assert_eq!(m.faces.len(), polygons);
    assert!((volume(m) - vol).abs() < 1e-9, "volume {}", volume(m));
    assert!(watertight(m));
}

#[test]
fn union_all_joins_a_meshs_own_pieces() {
    // BTY-01, and BTY-06: each polygon keeps its material.
    let m = union_all([a_and_b()]).unwrap();
    check(&m, 12, 15.);
    assert_eq!(m.vertices.len(), 20);
    assert_eq!(m.faces.iter().filter(|f| f.material == "A").count(), 6);
}

#[test]
fn union_all_special_cases() {
    // BTY-05: touching with a full side, and with part of one.
    let beside = |y: f64| block(DVec3::new(1., y - 1., -1.), DVec3::new(3., y + 1., 1.), "B");
    check(
        &union_all([cube(-1., 1., "A"), beside(0.)]).unwrap(),
        10,
        16.,
    );
    let part = union_all([cube(-1., 1., "A"), beside(1.)]).unwrap();
    assert!(watertight(&part) && (volume(&part) - 16.).abs() < 1e-9);
    assert_eq!(item_merge::pieces(&part).len(), 1);
    // One inside another, in either order.
    let inner = || cube(-0.5, 0.5, "B");
    check(&union_all([cube(-1., 1., "A"), inner()]).unwrap(), 6, 8.);
    check(&union_all([inner(), cube(-1., 1., "A")]).unwrap(), 6, 8.);
    // Three in a row.
    let bar = |x: f64| block(DVec3::new(x, x, x), DVec3::new(x + 2., x + 2., x + 2.), "R");
    let row = union_all([bar(0.), bar(1.5), bar(3.)]).unwrap();
    assert!(watertight(&row));
    assert_eq!(item_merge::pieces(&row).len(), 1);
    // Two in the same place: one cube, with the first one's material.
    let twice = union_all([cube(-1., 1., "A"), cube(-1., 1., "B")]).unwrap();
    check(&twice, 6, 8.);
    assert!(twice.faces.iter().all(|f| f.material == "A"));
}

#[test]
fn where_sides_lie_on_each_other_the_first_piece_keeps_its_material() {
    // BTY-06. B is A moved along x, so four sides overlap in part.
    let a = || cube(-1., 1., "A");
    let b = || block(DVec3::new(0., -1., -1.), DVec3::new(2., 1., 1.), "B");
    let area = |m: &Mesh, material: &str| -> f64 {
        (0..m.faces.len())
            .filter(|&f| m.faces[f].material == material)
            .map(|f| {
                let v = &m.faces[f].vertices;
                let p = |i: usize| m.vertices[v[i] as usize] - m.vertices[v[0] as usize];
                (1..v.len() - 1)
                    .map(|i| p(i).cross(p(i + 1)))
                    .sum::<DVec3>()
                    .length()
                    / 2.
            })
            .sum()
    };
    // The first keeps its end and four whole sides (20), the other the rest.
    let m = union_all([a(), b()]).unwrap();
    assert!((area(&m, "A") - 20.).abs() < 1e-9, "{}", area(&m, "A"));
    let m = union_all([b(), a()]).unwrap();
    assert!((area(&m, "B") - 20.).abs() < 1e-9, "{}", area(&m, "B"));
}

#[test]
fn many_pieces_join_in_mesh_order() {
    // A chain long enough that the joins run as a tree; the first piece
    // still wins where sides lie on each other (BTY-06).
    let bar = |i: usize| {
        let x = i as f64;
        let name = format!("M{i}");
        block(DVec3::new(x, 0., 0.), DVec3::new(x + 1.5, 1., 1.), &name)
    };
    let m = union_all((0..9).map(bar)).unwrap();
    assert!(watertight(&m));
    assert!((volume(&m) - 9.5).abs() < 1e-9);
    let reach = |name: &str| {
        (m.faces.iter())
            .filter(|f| f.material == name)
            .flat_map(|f| &f.vertices)
            .map(|&v| m.vertices[v as usize].x)
            .fold(f64::MAX, f64::min)
    };
    for i in 1..9 {
        assert!((reach(&format!("M{i}")) - (i as f64 + 0.5)).abs() < 1e-9);
    }
}

/// Unit squares on the outside of `boxes` (whole-number corners), each with
/// the first box that has a side there: middle, normal, box.
fn outside_squares(boxes: &[(IVec3, IVec3)]) -> Vec<(DVec3, DVec3, usize)> {
    let within = |cell: IVec3, b: &(IVec3, IVec3)| cell.cmpge(b.0).all() && cell.cmplt(b.1).all();
    let mut out = Vec::new();
    for i in 0..GRID.pow(3) {
        let cell = IVec3::new(i % GRID, i / GRID % GRID, i / GRID / GRID);
        for step in [IVec3::X, IVec3::Y, IVec3::Z]
            .into_iter()
            .flat_map(|s| [s, -s])
        {
            let beyond = cell + step;
            if boxes.iter().any(|b| within(beyond, b)) {
                continue;
            }
            // The outside is empty, so every box here has its side here.
            if let Some(first) = boxes.iter().position(|b| within(cell, b)) {
                let normal = step.as_dvec3();
                let middle = cell.as_dvec3() + DVec3::splat(0.5) + normal * 0.5;
                out.push((middle, normal, first));
            }
        }
    }
    out
}
const GRID: i32 = 5;

/// The material of `m`'s polygon at `p`, facing along `normal`.
fn material_at(m: &Mesh, p: DVec3, normal: DVec3) -> Option<&str> {
    let (u, v) = normal.any_orthonormal_pair();
    let hit = (0..m.faces.len()).find(|&f| {
        let ring: Vec<DVec3> = (m.faces[f].vertices.iter())
            .map(|&i| m.vertices[i as usize] - p)
            .collect();
        if m.normal(f).dot(normal) < 0.5 || ring[0].dot(normal).abs() > 1e-9 {
            return false;
        }
        let turn: f64 = (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let (a, b) = ((a.dot(u), a.dot(v)), (b.dot(u), b.dot(v)));
                (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1)
            })
            .sum();
        turn.abs() > 3.
    })?;
    Some(&m.faces[hit].material)
}

#[test]
fn random_blocks_with_shared_planes_join_cleanly() {
    // BTY-01/05/06 against a count of unit cells: every place on the skin
    // carries the material of the first block that has a side there.
    let mut seed = 7u32;
    let mut random = |n: i32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as i32 % n
    };
    let mut refused = 0;
    for round in 0..200 {
        let boxes: Vec<(IVec3, IVec3)> = (0..2 + random(4))
            .map(|_| {
                let lo = IVec3::new(random(4), random(4), random(4));
                let more = IVec3::new(random(4), random(4), random(4));
                (lo, (lo + IVec3::ONE + more).min(IVec3::splat(GRID)))
            })
            .collect();
        let part = |(i, b): (usize, &(IVec3, IVec3))| {
            block(b.0.as_dvec3(), b.1.as_dvec3(), &format!("M{i}"))
        };
        let m = match union_all(boxes.iter().enumerate().map(part)) {
            Ok(m) => m,
            Err(e) => {
                println!("{round}: {e} {boxes:?}");
                refused += 1;
                continue;
            }
        };
        assert!(watertight(&m), "{round}: {boxes:?}");
        for (p, normal, first) in outside_squares(&boxes) {
            // Off the middle, where diagonals run.
            let (u, v) = normal.any_orthonormal_pair();
            let p = p + u * 0.21 + v * 0.13;
            assert_eq!(
                material_at(&m, p, normal),
                Some(format!("M{first}").as_str()),
                "{round}: {p} {normal} {boxes:?}"
            );
        }
    }
    assert_eq!(refused, 0);
}

#[test]
fn a_cavity_stays_with_the_solid_around_it() {
    // A hollow cube with a bar through its wall: the hollow stays, less the
    // part the bar fills.
    let hollow = || together([cube(-2., 2., "A"), flipped(cube(-1., 1., "A"))]);
    let bar = block(DVec3::new(0., -0.5, -0.5), DVec3::new(4., 0.5, 0.5), "B");
    let m = union_all([hollow(), bar]).unwrap();
    assert!(watertight(&m));
    assert!((volume(&m) - (64. - 8. + 1. + 2.)).abs() < 1e-9);
    // A solid inside the hollow stays a separate solid.
    let m = union_all([hollow(), cube(-0.5, 0.5, "B")]).unwrap();
    check(&m, 18, 57.);
}

#[test]
fn touching_only_along_an_edge_gives_a_closed_result() {
    // BTY-09.
    let b = block(DVec3::new(1., 1., -1.), DVec3::new(3., 3., 1.), "B");
    let m = union_all([cube(-1., 1., "A"), b]).unwrap();
    assert!((volume(&m) - 16.).abs() < 1e-9);
    assert!(watertight(&m));
}

#[test]
fn union_all_uses_no_driver_and_undoes_in_one_step() {
    // BTY-03: a background mesh isn't touched or used; nor a named one.
    for drive in [DriveMesh::Background, DriveMesh::Item] {
        let (mut e, ids) = scene([a_and_b(), cube(-2., 0., "C")]);
        e.scene.selection.mode = Mode::Polygon;
        e.scene.selection.faces = vec![0, 7].into();
        let before = e.scene.clone();
        e.dispatch(Command::Boolean(BooleanOptions {
            op: BooleanOp::UnionAll,
            drive,
            item: Some(ids[1]),
            children: false,
        }))
        .unwrap();
        check(&mesh(&e, ids[0]), 12, 15.);
        assert_eq!(mesh(&e, ids[1]), cube(-2., 0., "C"));
        // BTY-08.
        assert!(e.scene.selection.faces.is_empty());
        assert_eq!(e.history.undo.len(), 1);
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
    }
}

#[test]
fn several_picked_meshes_join_into_the_first() {
    // BTY-04, with the first one moved: the result lands in its own space.
    let (mut e, ids) = scene([cube(-1., 1., "A"), cube(0., 2., "B"), cube(-2., 0., "C")]);
    e.scene.item_mut(ids[0]).unwrap().transform.translation = DVec3::new(0.5, 0., 0.);
    e.scene.item_mut(ids[0]).unwrap().mesh = {
        let mut m = cube(-1., 1., "A");
        for v in &mut m.vertices {
            v.x -= 0.5;
        }
        m.into()
    };
    e.synchronize_identities().unwrap();
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    for &id in &ids[1..] {
        e.dispatch(Command::ToggleItemSelection(id)).unwrap();
    }
    run(&mut e, BooleanOp::UnionAll).unwrap();
    let m = mesh(&e, ids[0]);
    check(&m, 18, 22.);
    let low = m.vertices.iter().fold(DVec3::MAX, |a, &p| a.min(p));
    assert!((low - DVec3::new(-2.5, -2., -2.)).length() < 1e-9, "{low}");
    assert_eq!(mesh(&e, ids[1]), cube(0., 2., "B"));
    assert_eq!(mesh(&e, ids[2]), cube(-2., 0., "C"));
}

#[test]
fn union_all_refuses_what_it_cannot_join() {
    // BTY-07: one connected shape through itself. Two cubes welded at a
    // corner point count as one.
    let mut welded = a_and_b();
    let far = (8..16)
        .find(|&v| welded.vertices[v] == DVec3::splat(2.))
        .unwrap() as u32;
    let near = (0..8)
        .find(|&v| welded.vertices[v] == DVec3::splat(-1.))
        .unwrap() as u32;
    for f in &mut welded.faces {
        for v in &mut f.vertices {
            if *v == far {
                *v = near;
            }
        }
    }
    let err = union_all([welded]).unwrap_err();
    assert!(err.contains("passes through itself"), "{err}");
    // BTY-09: open pieces.
    let mut open = cube(0., 2., "B");
    open.faces.pop();
    let err = union_all([cube(-1., 1., "A"), open]).unwrap_err();
    assert!(err.contains("open edge"), "{err}");
    // One clean piece: nothing to join, no undo step.
    let (mut e, _) = scene([cube(-1., 1., "A")]);
    let err = run(&mut e, BooleanOp::UnionAll).unwrap_err();
    assert!(err.contains("one piece already"), "{err}");
    assert!(e.history.undo.is_empty());
}

#[test]
fn the_step_joins_with_and_without_a_driver() {
    // BTY-02.
    let far = || cube(5., 6., "C");
    for (driver, polygons, vol) in [
        (None, 12, 15.),
        (Some(Mesh::default()), 12, 15.),
        (Some(cube(-2., 0., "C")), 18, 22.),
        (Some(far()), 18, 16.),
    ] {
        let mut meshes = vec![a_and_b()];
        meshes.extend(driver.clone());
        let (mut e, ids) = scene(meshes);
        e.dispatch(Command::MeshOpCreate(BOOLEAN_OP.into()))
            .unwrap();
        let stack = e.scene.item(ids[0]).unwrap().mesh_stack.as_ref().unwrap();
        let op = mesh_stack_editor::OpRef {
            item: ids[0],
            op: stack.ops.last().unwrap().id,
        };
        let link = ids.get(1).copied().unwrap_or(0);
        let values = json!({ "mode": 4, "driver": link });
        let values = values.as_object().unwrap().clone();
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        let item = e.scene.item(ids[0]).unwrap();
        let r = e.mesh_stack.current(&e.scene, item).unwrap();
        assert!(
            matches!(r.statuses[0], mesh_stack::OpStatus::Ok),
            "{:?}",
            r.statuses
        );
        check(&r.mesh, polygons, vol);
        // The Base Mesh stays.
        assert_eq!(mesh(&e, ids[0]), a_and_b());
    }
}

#[test]
fn a_drivers_overlapping_pieces_count_as_one_solid() {
    // BTY-12: target -1..1, driver two cubes that overlap, both in it.
    let driver = || {
        together([
            block(DVec3::new(0., -0.5, -0.5), DVec3::new(2., 0.5, 0.5), "B"),
            block(DVec3::new(-0.5, -0.5, -0.5), DVec3::new(0.5, 0.5, 0.5), "B"),
        ])
    };
    // The driver is a 2.5 long bar, 1.5 of it inside the target.
    for (op, vol) in [
        (BooleanOp::Union, 9.),
        (BooleanOp::Subtract, 6.5),
        (BooleanOp::Intersect, 1.5),
        (BooleanOp::Add, 10.5),
    ] {
        let (mut e, ids) = scene([cube(-1., 1., "A"), driver()]);
        run(&mut e, op).unwrap();
        let m = mesh(&e, ids[0]);
        assert!((volume(&m) - vol).abs() < 1e-9, "{op:?} {}", volume(&m));
        assert_eq!(mesh(&e, ids[1]), driver());
    }
}

#[test]
fn union_and_add_point_an_overlapping_target_to_union_all() {
    // BTY-11.
    for op in [BooleanOp::Union, BooleanOp::Add] {
        let (mut e, ids) = scene([a_and_b(), cube(-2., 0., "C")]);
        let err = run(&mut e, op).unwrap_err();
        assert!(err.contains("Union All"), "{err}");
        assert_eq!(mesh(&e, ids[0]), a_and_b());
    }
}

#[test]
fn union_all_keeps_every_polygons_kind() {
    // BTY-55/56: the cage is joined; a smoothed piece stays smoothed, a
    // plain one plain, in the command and the step.
    use PolygonRepresentation as Kind;
    let mut m = a_and_b();
    let kinds = &mut m.attributes.representations;
    kinds.resize(12, Kind::Face);
    kinds[..6].fill(Kind::Subdivs);
    let same = |m: &Mesh| {
        assert!(watertight(m) && (volume(m) - 15.).abs() < 1e-9);
        for (f, face) in m.faces.iter().enumerate() {
            let kind = m.attributes.representations.get(f).copied();
            let smooth = kind == Some(Kind::Subdivs);
            assert_eq!(smooth, face.material == "A", "{f}");
        }
        // Smoothed polygons with a notch are split; plain ones aren't.
        let count = |name: &str| m.faces.iter().filter(|f| f.material == name).count();
        assert!(count("A") > 6);
        assert_eq!(count("B"), 6);
    };
    let (mut e, ids) = scene([m.clone()]);
    run(&mut e, BooleanOp::UnionAll).unwrap();
    same(&mesh(&e, ids[0]));
    let (mut e, ids) = scene([m]);
    e.dispatch(Command::MeshOpCreate(BOOLEAN_OP.into()))
        .unwrap();
    let stack = e.scene.item(ids[0]).unwrap().mesh_stack.as_ref().unwrap();
    let op = mesh_stack_editor::OpRef {
        item: ids[0],
        op: stack.ops.last().unwrap().id,
    };
    let values = json!({ "mode": 4 }).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let item = e.scene.item(ids[0]).unwrap();
    same(&e.mesh_stack.current(&e.scene, item).unwrap().mesh);
}

#[test]
fn union_all_keeps_the_later_meshes_selection() {
    // BTY-47: with nothing selected in polygon mode all is joined; here in
    // item mode, the later mesh keeps what was selected on it.
    let (mut e, ids) = scene([cube(-1., 1., "A"), cube(0., 2., "B")]);
    e.dispatch(Command::ToggleItemSelection(ids[1])).unwrap();
    e.scene.selection.mode = Mode::Item;
    e.scene.selection.faces = vec![2].into();
    run(&mut e, BooleanOp::UnionAll).unwrap();
    check(&mesh(&e, ids[0]), 12, 15.);
    assert_eq!(*e.scene.selection.faces, [2]);
}

/// Boolean `op` with Last Selected as the driver.
fn last_selected(e: &mut Editor, op: BooleanOp) -> Result<()> {
    e.dispatch(Command::Boolean(BooleanOptions {
        op,
        drive: DriveMesh::LastSelected,
        ..Default::default()
    }))
}
fn pick(e: &mut Editor, ids: &[u64]) {
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    for &id in &ids[1..] {
        e.dispatch(Command::ToggleItemSelection(id)).unwrap();
    }
    e.history.undo.clear();
}

#[test]
fn the_mesh_picked_last_cuts_the_other() {
    // BTY-13: T then D gives T minus D, D then T the other way round; the
    // same in polygon mode.
    for mode in [Mode::Item, Mode::Polygon] {
        for (first, last) in [(0, 1), (1, 0)] {
            let parts = [cube(-1., 1., "A"), cube(0., 2., "B")];
            let (mut e, ids) = scene(parts.clone());
            pick(&mut e, &[ids[first], ids[last]]);
            e.scene.selection.mode = mode;
            last_selected(&mut e, BooleanOp::Subtract).unwrap();
            check(&mesh(&e, ids[first]), 9, 7.);
            assert_eq!(mesh(&e, ids[last]), parts[last]);
        }
    }
}

#[test]
fn every_other_picked_mesh_is_changed_on_its_own() {
    // BTY-13, with one target moved and two that overlap each other. The
    // background mesh isn't used.
    let (mut e, ids) = scene([
        cube(-1., 1., "A"),
        cube(-1.5, 0.5, "B"),
        cube(0., 2., "D"),
        cube(-5., 5., "Background"),
    ]);
    e.scene.item_mut(ids[1]).unwrap().transform.translation = DVec3::splat(0.5);
    pick(&mut e, &ids[..3]);
    let before = e.scene.clone();
    last_selected(&mut e, BooleanOp::Subtract).unwrap();
    check(&mesh(&e, ids[0]), 9, 7.);
    // Its own space: the world cube -1..1 lies at -1.5..0.5.
    let b = mesh(&e, ids[1]);
    check(&b, 9, 7.);
    let low = b.vertices.iter().fold(DVec3::MAX, |a, &p| a.min(p));
    assert!((low - DVec3::splat(-1.5)).length() < 1e-9, "{low}");
    assert_eq!(mesh(&e, ids[2]), cube(0., 2., "D"));
    assert_eq!(mesh(&e, ids[3]), cube(-5., 5., "Background"));
    let note = e.boolean_note.clone().unwrap();
    assert!(note.starts_with("Boolean Subtract: "), "{note}");
    assert_eq!(note.matches("9 polygons").count(), 2, "{note}");
    // One step back for all of them.
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

#[test]
fn one_refused_mesh_leaves_every_picked_mesh_alone() {
    let mut open = cube(-1., 1., "Open");
    open.faces.pop();
    let (mut e, ids) = scene([cube(-1., 1., "A"), open.clone(), cube(0., 2., "D")]);
    pick(&mut e, &ids);
    let err = last_selected(&mut e, BooleanOp::Subtract).unwrap_err();
    assert!(err.contains("open edge"), "{err}");
    assert_eq!(mesh(&e, ids[0]), cube(-1., 1., "A"));
    assert_eq!(mesh(&e, ids[1]), open);
    assert!(e.history.undo.is_empty());
    let o = BooleanOptions {
        op: BooleanOp::Subtract,
        drive: DriveMesh::LastSelected,
        ..Default::default()
    };
    assert_eq!(e.boolean_problem(&o).unwrap().item, ids[1]);
}

/// Polygon mode with `faces` selected on each of `ids`, all of them picked,
/// the last one active.
fn select_on(e: &mut Editor, ids: &[u64], faces: &[&[u32]]) {
    pick(e, ids);
    let selection = &mut e.scene.selection;
    selection.mode = Mode::Polygon;
    let (last, others) = faces.split_last().unwrap();
    selection.faces = last.to_vec().into();
    for (&id, &faces) in ids.iter().zip(others) {
        let one = ComponentSelection {
            faces: faces.to_vec().into(),
            ..Default::default()
        };
        selection.others.insert(id, one);
    }
}

#[test]
fn selected_polygons_count_over_all_picked_meshes() {
    // BTY-40..45. T1 holds two cubes, T2 one; D cuts into all three.
    let t1 = || together([cube(-1., 1., "A"), cube(1.5, 3., "B")]);
    let start = || scene([t1(), cube(-1., 1., "T2"), cube(0., 2., "D")]);
    // One cube of T1: its neighbour and T2 stay whole. The uncut
    // polygon stays selected, the cut one doesn't.
    let (uncut, cut) = {
        let m = cube(-1., 1., "A");
        let side = |f: &u32| m.normal(*f as usize).max_element() > 0.5;
        (
            (0..6).find(|f| !side(f)).unwrap(),
            (0..6).find(side).unwrap(),
        )
    };
    let (mut e, ids) = start();
    select_on(&mut e, &ids, &[&[uncut, cut], &[], &[4]]);
    last_selected(&mut e, BooleanOp::Subtract).unwrap();
    let m = mesh(&e, ids[0]);
    assert_eq!(m.faces.len(), 9 + 6);
    assert!((volume(&m) - 7. - 1.5f64.powi(3)).abs() < 1e-9);
    assert_eq!(mesh(&e, ids[1]), cube(-1., 1., "T2"));
    let left = e.scene.selection.faces_of(ids[0]).to_vec();
    assert_eq!(left.len(), 1);
    let (now, was) = (
        m.normal(left[0] as usize),
        cube(-1., 1., "A").normal(uncut as usize),
    );
    assert_eq!(now, was);
    // The driver keeps its own.
    assert_eq!(*e.scene.selection.faces, [4]);

    // Intersect leaves nothing selected on what it cut.
    let (mut e, ids) = start();
    select_on(&mut e, &ids, &[&[0], &[1], &[]]);
    last_selected(&mut e, BooleanOp::Intersect).unwrap();
    assert!((volume(&mesh(&e, ids[0])) - 1. - 1.5f64.powi(3)).abs() < 1e-9);
    check(&mesh(&e, ids[1]), 6, 1.);
    assert!(e.scene.selection.faces_of(ids[0]).is_empty());

    // Only the driver has some: no target takes part.
    let (mut e, ids) = start();
    select_on(&mut e, &ids, &[&[], &[], &[0]]);
    let err = last_selected(&mut e, BooleanOp::Subtract).unwrap_err();
    assert!(err.contains("picked last"), "{err}");
    assert_eq!(mesh(&e, ids[0]), t1());
    assert!(e.history.undo.is_empty());
}

#[test]
fn union_all_takes_the_selected_pieces_of_every_picked_mesh() {
    // BTY-46: the first mesh's other piece stays unjoined, the later mesh's
    // isn't brought over.
    let first = || together([cube(-1., 1., "A"), cube(-3., -0.5, "Rest")]);
    let later = || together([cube(0., 2., "B"), cube(8., 9., "Left")]);
    let has = |m: &Mesh, name: &str| m.faces.iter().filter(|f| f.material == name).count();
    let (mut e, ids) = scene([first(), later()]);
    select_on(&mut e, &ids, &[&[0], &[1]]);
    run(&mut e, BooleanOp::UnionAll).unwrap();
    let m = mesh(&e, ids[0]);
    assert_eq!((has(&m, "Rest"), has(&m, "Left")), (6, 0));
    assert!((volume(&m) - 15. - 2.5f64.powi(3)).abs() < 1e-9);
    assert_eq!(mesh(&e, ids[1]), later());
    assert_eq!(*e.scene.selection.faces, [1]);

    // Nothing selected on the first: the piece goes in beside its own.
    let (mut e, ids) = scene([first(), later()]);
    select_on(&mut e, &ids, &[&[], &[1]]);
    run(&mut e, BooleanOp::UnionAll).unwrap();
    let m = mesh(&e, ids[0]);
    assert_eq!(m.faces.len(), 18);
    assert_eq!((has(&m, "B"), has(&m, "Left")), (6, 0));
    assert_eq!(m.faces[0].material, "A");
}

#[test]
fn selected_polygons_limit_what_is_cut() {
    // BTY-16: A and B in one mesh, the driver runs into both. Only the one
    // with a selected polygon is changed, in every operation.
    let driver = || cube(-0.5, 0.5, "D");
    for (op, vol) in [
        (BooleanOp::Union, 8.),
        (BooleanOp::Intersect, 1.),
        (BooleanOp::Subtract, 7.),
        (BooleanOp::Add, 9.),
    ] {
        for (selected, kept, moved) in
            [(3, 6..12, cube(0., 2., "B")), (6, 0..6, cube(-1., 1., "A"))]
        {
            let (mut e, ids) = scene([a_and_b(), driver()]);
            e.scene.selection.mode = Mode::Polygon;
            e.scene.selection.faces = vec![selected].into();
            run(&mut e, op).unwrap();
            let m = mesh(&e, ids[0]);
            // The other cube is there unchanged, on its own side of the list.
            let other: Vec<usize> = (0..m.faces.len())
                .filter(|&f| m.faces[f].material == moved.faces[0].material)
                .collect();
            assert_eq!(other.len(), kept.len());
            let ends = [0, m.faces.len() - 1];
            assert_eq!(
                other[if selected == 3 { 5 } else { 0 }],
                ends[(selected == 3) as usize]
            );
            for (&f, g) in other.iter().zip(&moved.faces) {
                let at = |m: &Mesh, v: &[u32]| -> Vec<DVec3> {
                    v.iter().map(|&v| m.vertices[v as usize]).collect()
                };
                assert_eq!(at(&m, &m.faces[f].vertices), at(&moved, &g.vertices));
            }
            if selected == 3 {
                assert!(
                    (volume(&m) - 8. - vol).abs() < 1e-9,
                    "{op:?} {}",
                    volume(&m)
                );
            }
            assert!(e.scene.selection.faces.is_empty());
        }
    }
}

#[test]
fn a_selection_outside_polygon_mode_limits_nothing() {
    let (mut e, ids) = scene([a_and_b(), cube(-0.5, 0.5, "D")]);
    e.scene.selection.mode = Mode::Item;
    e.scene.selection.faces = vec![3].into();
    run(&mut e, BooleanOp::Subtract).unwrap();
    // One off A, an eighth off B.
    assert!((volume(&mesh(&e, ids[0])) - 14.875).abs() < 1e-9);
}

#[test]
fn union_all_joins_only_the_pieces_with_selected_polygons() {
    // BTY-16: with one selected there's nothing to join.
    let three = || together([cube(-1., 1., "A"), cube(0., 2., "B"), cube(1.5, 3., "C")]);
    let (mut e, ids) = scene([three()]);
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    let err = run(&mut e, BooleanOp::UnionAll).unwrap_err();
    assert!(err.contains("nothing to join"), "{err}");
    assert_eq!(mesh(&e, ids[0]), three());
    e.scene.selection.faces = vec![0, 6].into();
    run(&mut e, BooleanOp::UnionAll).unwrap();
    let m = mesh(&e, ids[0]);
    assert_eq!(m.faces.len(), 12 + 6);
    assert_eq!(item_merge::pieces(&m).len(), 2);
    assert!((volume(&m) - 15. - 1.5f64.powi(3)).abs() < 1e-9);
}

#[test]
fn pieces_that_take_no_part_may_be_open_curved_or_smoothed() {
    // Only what takes part has to be a closed solid; the rest keeps its
    // polygon kinds.
    let mut open = cube(4., 6., "Open");
    open.faces.pop();
    let mut m = together([open, cube(-1., 1., "A"), cube(7., 8., "Smooth")]);
    let kinds = &mut m.attributes.representations;
    kinds.resize(5 + 12, PolygonRepresentation::Face);
    for kind in &mut kinds[5..] {
        *kind = PolygonRepresentation::Subdivs;
    }
    let (mut e, ids) = scene([m, cube(0., 2., "D")]);
    let err = run(&mut e, BooleanOp::Subtract).unwrap_err();
    assert!(err.contains("open edge"), "{err}");
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![5].into();
    run(&mut e, BooleanOp::Subtract).unwrap();
    let m = mesh(&e, ids[0]);
    // Piece A stays smoothed too (BTY-83): its three sides with a notch are
    // split in two, and the driver's three walls join in.
    assert_eq!(m.faces.len(), 5 + 9 + 3 + 6);
    assert!((m.faces[..5].iter()).all(|f| f.material == "Open"));
    for (f, face) in m.faces.iter().enumerate() {
        let kind = m.attributes.representations.get(f).copied();
        let smooth = kind == Some(PolygonRepresentation::Subdivs);
        assert_eq!(smooth, face.material != "Open", "{f}");
    }
}

#[test]
fn a_selected_solid_brings_its_cavity() {
    let hollow = together([
        cube(-2., 2., "A"),
        flipped(cube(-1., 1., "A")),
        cube(10., 12., "B"),
    ]);
    let (mut e, ids) = scene([hollow, cube(0., 4., "D")]);
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    run(&mut e, BooleanOp::Subtract).unwrap();
    let m = mesh(&e, ids[0]);
    assert!(watertight(&m));
    // 64 - 8, less the corner 0..2 without the cavity's 0..1.
    assert!(
        (volume(&m) - (56. - 7. + 8.)).abs() < 1e-9,
        "{}",
        volume(&m)
    );
}
