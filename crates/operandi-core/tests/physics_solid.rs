//! Solid soft bodies, core side: a cloth with Solid on is filled with
//! tetrahedra, lands on a collider and keeps its shape and volume with no
//! Keep Shape or pressure, shows exactly its own mesh points, and its
//! settings undo, check their ranges, show in the query, save and reopen
//! (left out of the file at their defaults) and save as their version.
//! Names and defaults are provisional (PHYS-Q15).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;
use serde_json::Value;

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

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A 40 cm box on a floor collider, made a solid soft body (VBD).
fn solid_on_floor(e: &mut Editor) -> u64 {
    let floor = add_box(e, "Floor", dvec3(0., -0.25, 0.), dvec3(4., 0.5, 4.));
    ok(e, &format!("operandi.physics.makeCollider item:{floor}"));
    let solid = add_box(e, "Solid", dvec3(0., 0.4, 0.), dvec3(0.4, 0.4, 0.4));
    ok(e, &format!("operandi.physics.cloth.make item:{solid}"));
    for set in [
        "attr:solid value:true",
        "attr:tetSize value:0.1",
        "attr:method value:vbd",
    ] {
        ok(e, &format!("operandi.physics.cloth.set item:{solid} {set}"));
    }
    solid
}

#[test]
fn a_solid_box_lands_and_keeps_its_shape() {
    let mut e = Editor::default();
    let solid = solid_on_floor(&mut e);
    let own = e.scene.item(solid).unwrap().mesh.vertices.len();
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let shown = e
        .evaluated(Purpose::Final)
        .item(solid)
        .unwrap()
        .mesh
        .clone();
    assert_eq!(shown.vertices.len(), own, "only the mesh's own points show");
    let world = e.scene.world_matrix(solid).unwrap();
    let points: Vec<DVec3> = shown
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect();
    let start: Vec<DVec3> = (e.scene.item(solid).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect();
    assert_ne!(points, start, "it was simulated");
    let (lo, hi) = points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let size = hi - lo;
    assert!(lo.y > -0.03 && lo.y < 0.05, "it rests on the floor: {lo:?}");
    for (axis, s) in [("x", size.x), ("y", size.y), ("z", size.z)] {
        assert!((s - 0.4).abs() < 0.04, "its {axis} size stays: {size:?}");
    }
}

#[test]
fn an_open_mesh_cant_be_solid_and_says_so() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    let mut mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4)).unwrap();
    let mut faces = mesh.faces.to_vec();
    faces.pop();
    mesh.faces = faces.into();
    item.mesh = mesh.into();
    item.transform.translation = dvec3(0., 1., 0.);
    let id = item.id;
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{id} attr:solid value:true"),
    );
    let _ = command_line::run_line(&mut e, "operandi.physics.simulate frame:5");
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("closed mesh")),
        "{problems:?}"
    );
}

#[test]
fn solid_settings_undo_check_query_and_save() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Solid", DVec3::ZERO, DVec3::splat(0.4));
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    let version = scene_features::version_of("solid_cloth").expect("a feature");
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        !plain.to_string().contains("tetSize"),
        "the default is left out"
    );
    assert!(plain["version"].as_u64().unwrap() < u64::from(version));

    for set in [
        "attr:solid value:true",
        "attr:tetSize value:0.08",
        "attr:density value:600",
        "attr:stiffness value:20000",
        "attr:poisson value:0.3",
        "attr:cage value:true",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} {set}"),
        );
    }
    let s = e.scene.item(id).unwrap().cloth().unwrap().solid.clone();
    assert!(s.on && s.cage);
    assert_eq!(
        (s.tet_size, s.density, s.stiffness, s.poisson),
        (0.08, 600.0, 2.0e4, 0.3)
    );
    let q = answer(&mut e, "operandi.physics.query");
    let fill = &q["cloths"][0]["fill"];
    assert_eq!(fill["solid"], true, "{q}");
    assert_eq!(fill["stiffness"], 20000.0);

    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().cloth(),
        e.scene.item(id).unwrap().cloth()
    );

    e.dispatch(Command::Undo).unwrap();
    let c = e.scene.item(id).unwrap().cloth().unwrap().clone();
    assert!(!c.solid.cage);
    for _ in 0..5 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(
        e.scene
            .item(id)
            .unwrap()
            .cloth()
            .unwrap()
            .solid
            .is_default()
    );

    for bad in [
        "attr:poisson value:0.5",
        "attr:stiffness value:0",
        "attr:density value:0",
        "attr:tetSize value:0",
    ] {
        let refused = err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} {bad}"),
        );
        assert!(refused.contains("between"), "{bad}: {refused}");
    }
}

/// A detailed sphere with Cage on simulates on a coarse cage and shows
/// all of its own points.
#[test]
fn a_caged_sphere_lands_whole() {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.25, 0.), dvec3(4., 0.5, 4.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    let mut mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4)).unwrap();
    for _ in 0..3 {
        mesh = subdivision::subdivide(&mesh, &Default::default()).unwrap();
    }
    let own = mesh.vertices.len();
    item.mesh = mesh.into();
    item.transform.translation = dvec3(0., 0.5, 0.);
    let id = item.id;
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    for set in [
        "attr:solid value:true",
        "attr:cage value:true",
        "attr:tetSize value:0.1",
        "attr:method value:vbd",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} {set}"),
        );
    }
    ok(&mut e, "operandi.physics.simulate frame:30");
    go_to(&mut e, 30);
    let shown = e.evaluated(Purpose::Final).item(id).unwrap().mesh.clone();
    assert_eq!(shown.vertices.len(), own);
    let world = e.scene.world_matrix(id).unwrap();
    let low = (shown.vertices.iter())
        .map(|p| world.transform_point3(*p).y)
        .fold(f64::MAX, f64::min);
    assert!(low > -0.02 && low < 0.03, "it rests on the floor: {low}");
}

/// Make Solid Body starts a closed mesh filled, with VBD, caged once the
/// mesh is detailed; refuses an open mesh and undoes in one step.
#[test]
fn make_solid_body_fills_closed_meshes_only() {
    let mut e = Editor::default();
    let small = add_box(&mut e, "Small", dvec3(0., 1., 0.), DVec3::splat(0.4));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{small} preset:solidBody"),
    );
    let c = e.scene.item(small).unwrap().cloth().unwrap().clone();
    assert!(c.solid.on && !c.solid.cage);
    assert_eq!(c.method, physics_cloth::ClothMethod::Vbd);

    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    let mesh = segmented_cube(DVec3::ZERO, DVec3::splat(0.4), [16; 3]).unwrap();
    assert!(mesh.vertices.len() >= physics_cloth_solid::CAGE_FROM_POINTS);
    item.mesh = mesh.into();
    let detailed = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{detailed} preset:solidBody"),
    );
    let c = e.scene.item(detailed).unwrap().cloth().unwrap();
    assert!(c.solid.on && c.solid.cage, "a detailed mesh starts caged");
    e.dispatch(Command::Undo).unwrap();
    assert!(
        e.scene.item(detailed).unwrap().cloth().is_none(),
        "one undo step"
    );

    let open = add_box(&mut e, "Open", dvec3(1., 1., 0.), DVec3::splat(0.4));
    let item = e.scene.item_mut(open).unwrap();
    let mut mesh = (*item.mesh).clone();
    let mut faces = mesh.faces.to_vec();
    faces.pop();
    mesh.faces = faces.into();
    item.mesh = mesh.into();
    let refused = err(
        &mut e,
        &format!("operandi.physics.cloth.make item:{open} preset:solidBody"),
    );
    assert!(refused.contains("closed"), "{refused}");
    assert!(e.scene.item(open).unwrap().cloth().is_none());
}
