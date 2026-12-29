//! Copy from a simulated cloth and Duplicate and Freeze (#2645), core side:
//! Copy in vertex or polygon mode takes a cloth as it is shown at the
//! current frame, a paste into an empty mesh item keeps that shape, torn
//! polygons stay out, and Duplicate and Freeze makes a new mesh item with
//! the shape while the cloth keeps simulating.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

const N: u32 = 9;
/// Simulated to this frame, the sheet lies draped over the box.
const DRAPED: i64 = 24;

/// A flat 1 m sheet of `N` × `N` points at y = 1 m, made cloth, over a
/// 0.5 m box collider: a bed spread in small. Gives the sheet.
fn bed_spread(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let block = e.scene.active().unwrap().id;
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.25, 0.);
    ok(e, &format!("operandi.physics.makeCollider item:{block}"));
    e.dispatch(Command::NewMesh).unwrap();
    let mut vertices = Vec::new();
    for j in 0..N {
        for i in 0..N {
            let u = i as f64 / (N - 1) as f64 - 0.5;
            let v = j as f64 / (N - 1) as f64 - 0.5;
            vertices.push(dvec3(u, 0., v));
        }
    }
    let mut faces = Vec::new();
    for j in 0..N - 1 {
        for i in 0..N - 1 {
            let a = j * N + i;
            faces.push(Face {
                vertices: vec![a, a + N, a + N + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    let item = e.scene.active_mut().unwrap();
    item.name = "Spread".into();
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = dvec3(0., 1., 0.);
    let sheet = item.id;
    ok(e, &format!("operandi.physics.cloth.make item:{sheet}"));
    sheet
}

fn simulate_to(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// Item `id`'s own points in world space.
fn own_world(e: &Editor, id: u64) -> Vec<DVec3> {
    let m = e.scene.world_matrix(id).unwrap();
    let item = e.scene.item(id).unwrap();
    item.mesh
        .vertices
        .iter()
        .map(|v| m.transform_point3(*v))
        .collect()
}

/// Item `id`'s points as the scene shows them, in world space.
fn shown_world(e: &Editor, id: u64) -> Vec<DVec3> {
    let m = e.scene.world_matrix(id).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let item = shown.item(id).unwrap();
    item.mesh
        .vertices
        .iter()
        .map(|v| m.transform_point3(*v))
        .collect()
}

fn furthest(a: &[DVec3], b: &[DVec3]) -> f64 {
    assert_eq!(a.len(), b.len(), "same point count");
    a.iter()
        .zip(b)
        .map(|(p, q)| p.distance(*q))
        .fold(0., f64::max)
}

/// Copies `picked` (points in Vertex mode, polygons in Polygon mode;
/// none = everything) from `sheet` and pastes into a new empty mesh item;
/// gives the new item.
fn copy_into_new_mesh(e: &mut Editor, sheet: u64, mode: Mode, picked: &[u32]) -> u64 {
    e.scene.select_item(Some(sheet));
    e.scene.selection.mode = mode;
    match mode {
        Mode::Vertex => e.scene.selection.vertices = picked.to_vec().into(),
        _ => e.scene.selection.faces = picked.to_vec().into(),
    }
    e.copy_selection().unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    let target = e.scene.active().unwrap().id;
    e.dispatch(Command::PasteSelection).unwrap();
    target
}

/// The user's report: Copy, then Paste into a new mesh item, snapped back
/// to the rest shape. It now keeps the draped shape.
#[test]
fn copy_from_a_simulated_cloth_pastes_its_shown_shape() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    let rest = own_world(&e, sheet);
    simulate_to(&mut e, DRAPED);
    let draped = shown_world(&e, sheet);
    assert!(furthest(&draped, &rest) > 0.3, "the sheet fell");
    let pasted = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &[]);
    assert!(furthest(&own_world(&e, pasted), &draped) < 1e-9);
    let item = e.scene.item(pasted).unwrap();
    assert_eq!(item.mesh.faces.len(), 64);
    assert!(!item.is_cloth(), "the paste is plain geometry");
    assert!(e.scene.item(sheet).unwrap().is_cloth(), "the cloth stays");
}

/// Selected polygons copy with their simulated points, and selected
/// points copy as loose points at their simulated places.
#[test]
fn copy_of_a_selection_takes_the_simulated_places() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    simulate_to(&mut e, DRAPED);
    let draped = shown_world(&e, sheet);
    let pasted = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &[0]);
    let mut got = own_world(&e, pasted);
    let mut want: Vec<DVec3> = [0, N, N + 1, 1]
        .iter()
        .map(|&v| draped[v as usize])
        .collect();
    let key = |p: &DVec3| (p.x, p.y, p.z);
    got.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
    want.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
    assert!(furthest(&got, &want) < 1e-9);

    let point = copy_into_new_mesh(&mut e, sheet, Mode::Vertex, &[N * N - 1]);
    let got = own_world(&e, point);
    assert!(furthest(&got, &[draped[(N * N - 1) as usize]]) < 1e-9);
}

/// Before the cloth is simulated (or on a frame it isn't), Copy takes the
/// mesh as it is, as before.
#[test]
fn copy_of_an_unsimulated_cloth_takes_its_own_mesh() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    let rest = own_world(&e, sheet);
    let pasted = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &[]);
    assert!(furthest(&own_world(&e, pasted), &rest) < 1e-9);
}

/// Duplicate and Freeze: a new mesh item, selected, with the draped shape
/// and no cloth; the cloth itself stays cloth with its simulation. One
/// undo step. Before simulating it is refused like Freeze Simulation.
#[test]
fn duplicate_and_freeze_keeps_the_cloth() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    let refused = err(
        &mut e,
        &format!("operandi.physics.cloth.freeze item:{sheet} duplicate:true"),
    );
    assert!(refused.contains("Simulate"), "{refused}");
    simulate_to(&mut e, DRAPED);
    let draped = shown_world(&e, sheet);
    let count = e.scene.items.len();
    ok(
        &mut e,
        &format!("operandi.physics.cloth.freeze item:{sheet} duplicate:true"),
    );
    assert_eq!(e.scene.items.len(), count + 1);
    let copy = e.scene.selection.item.unwrap();
    assert_ne!(copy, sheet);
    let item = e.scene.item(copy).unwrap();
    assert!(!item.is_cloth());
    assert_eq!(item.name, "Spread (2)");
    assert!(furthest(&own_world(&e, copy), &draped) < 1e-9);
    let cloth = e.scene.item(sheet).unwrap();
    assert!(cloth.is_cloth());
    assert_eq!(cloth.mesh.vertices, rest, "the cloth keeps its rest shape");
    assert!(
        furthest(&shown_world(&e, sheet), &draped) < 1e-9,
        "and still shows draped"
    );
    assert_eq!(e.history.undo.last().unwrap().label, "Duplicate and Freeze");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), count);
    assert!(e.scene.item(copy).is_none());
}

/// Polygons torn away by the simulation are left out of a copy, as they
/// are out of the shown mesh and out of a freeze.
#[test]
fn torn_polygons_stay_out_of_a_copy() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    let top: Vec<String> = (0..N).map(|i| i.to_string()).collect();
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.pin item:{sheet} points:[{}]",
            top.join(",")
        ),
    );
    for (name, value) in [("stiffness", 0.02), ("breakStretch", 0.1)] {
        ok(
            &mut e,
            &format!(
                "operandi.physics.cloth.set item:{sheet} attr:value name:{name} value:{value}"
            ),
        );
    }
    simulate_to(&mut e, 40);
    let shown = e
        .evaluated(Purpose::Final)
        .item(sheet)
        .unwrap()
        .mesh
        .faces
        .len();
    assert!(shown > 0 && shown < 64, "some polygons tore away: {shown}");
    let whole = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &[]);
    assert_eq!(e.scene.item(whole).unwrap().mesh.faces.len(), shown);
    let every: Vec<u32> = (0..64).collect();
    let all = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &every);
    assert_eq!(e.scene.item(all).unwrap().mesh.faces.len(), shown);
}

/// Copy depends on the scene and the frame, not on a loaded cache: a
/// reopened scene whose cache isn't read (yet) copies the same simulated
/// shape, as Freeze Simulation does (found in the app, where the commands
/// "time.set; copy" ran before the cache was shown).
#[test]
fn copy_without_a_loaded_cache_takes_the_simulated_shape() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    simulate_to(&mut e, DRAPED);
    let draped = shown_world(&e, sheet);
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut fresh = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Editor::default()
    };
    let t = fresh.scene.time.rate.tick_of(DRAPED);
    fresh.set_current_time(t, false).unwrap();
    let pasted = copy_into_new_mesh(&mut fresh, sheet, Mode::Polygon, &[]);
    assert!(furthest(&own_world(&fresh, pasted), &draped) < 1e-9);
}

/// Cut puts the simulated shape on the clipboard; the points that stay in
/// the cloth keep their own stored places (CPD-10).
#[test]
fn cut_takes_the_simulated_shape_and_leaves_the_stored_points() {
    let mut e = Editor::default();
    let sheet = bed_spread(&mut e);
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    simulate_to(&mut e, DRAPED);
    let draped = shown_world(&e, sheet);
    e.scene.select_item(Some(sheet));
    e.scene.selection.mode = Mode::Polygon;
    // The first polygon: only its corner point 0 belongs to no other.
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::CutSelection).unwrap();
    let left = e.scene.item(sheet).unwrap();
    assert_eq!(left.mesh.faces.len(), 63);
    assert_eq!(left.mesh.vertices, rest[1..], "stored places kept");
    e.dispatch(Command::NewMesh).unwrap();
    let target = e.scene.active().unwrap().id;
    e.dispatch(Command::PasteSelection).unwrap();
    let got = own_world(&e, target);
    assert_eq!(got.len(), 4);
    for want in [0, 1, N, N + 1].map(|v| draped[v as usize]) {
        assert!(got.iter().any(|p| p.distance(want) < 1e-9), "{want}");
    }
}

/// A cloth that is switched off, or whose solver is, copies its stored
/// points, also when it was simulated before (CPD-03). The caches are read
/// again first, as the app does on every redraw.
#[test]
fn a_switched_off_cloth_copies_its_stored_points() {
    for solver_too in [false, true] {
        let mut e = Editor::default();
        let sheet = bed_spread(&mut e);
        let rest = own_world(&e, sheet);
        simulate_to(&mut e, DRAPED);
        if solver_too {
            let solver = e.scene.dynamics_solvers().next().unwrap().id;
            ok(
                &mut e,
                &format!("operandi.physics.solver.set item:{solver} attr:enable value:false"),
            );
        } else {
            ok(
                &mut e,
                &format!("operandi.physics.cloth.set item:{sheet} attr:enable value:false"),
            );
        }
        e.physics_sync_now();
        e.physics_show_current(false);
        let pasted = copy_into_new_mesh(&mut e, sheet, Mode::Polygon, &[]);
        let off = furthest(&own_world(&e, pasted), &rest);
        assert!(off < 1e-9, "solver {solver_too}: {off}");
    }
}
