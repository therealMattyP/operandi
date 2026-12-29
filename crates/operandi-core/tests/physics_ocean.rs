//! The Ocean mesh op and the Water force, core side: a scene a user builds
//! from nodes alone (a plane with an Ocean op, a dynamic box, a Water
//! force) whose waves move the plane with the scene's time and lay foam
//! on it as a weight map, and whose box floats on flat water and rides
//! the sea; the force's rows are one undo step each and it saves as its
//! own scene file version (`scene-features/water_force.feature`).
//! Names are Operandi's own design.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::*;
use serde_json::{Map, Value, json};

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn top(e: &Editor, item: u64) -> OpRef {
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    OpRef {
        item,
        op: stack.ops.last().unwrap().id,
    }
}

fn set_top(e: &mut Editor, item: u64, values: Value) {
    let Value::Object(values) = values else {
        panic!("values must be an object")
    };
    e.dispatch(Command::MeshOpSet {
        op: top(e, item),
        values,
    })
    .unwrap();
}

/// A flat 40 × 40 m sea of 32 × 32 quads at `at` with an Ocean op on it.
fn sea(e: &mut Editor, at: DVec3, ocean: Value) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().name = "Sea".into();
    e.scene.item_mut(id).unwrap().transform.translation = at;
    e.scene.select_item(Some(id));
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    set_top(
        e,
        id,
        json!({"sizeX": 40.0, "sizeY": 0.0, "sizeZ": 40.0, "segmentsX": 32, "segmentsY": 1, "segmentsZ": 32}),
    );
    e.dispatch(Command::MeshOpCreate("physics.ocean".into()))
        .unwrap();
    let mut values = Map::new();
    values.insert("size".into(), 40.0.into());
    values.insert("resolution".into(), 1.into()); // 64
    values.insert("cascades".into(), 1.into());
    if let Value::Object(more) = ocean {
        values.extend(more);
    }
    set_top(e, id, Value::Object(values));
    id
}

fn shown(e: &mut Editor, id: u64, frame: i64) -> Mesh {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let mesh: &Mesh = &scene.item(id).unwrap().mesh;
    mesh.clone()
}

fn heights(mesh: &Mesh) -> Vec<f64> {
    mesh.vertices.iter().map(|p| p.y).collect()
}

#[test]
fn the_ocean_moves_a_mesh_with_time_and_lays_foam() {
    let mut e = Editor::default();
    let id = sea(&mut e, DVec3::ZERO, json!({"windSpeed": 14.0, "chop": 1.4}));
    let a = shown(&mut e, id, 10);
    let b = shown(&mut e, id, 20);
    let again = shown(&mut e, id, 10);
    assert!(
        heights(&a).iter().any(|h| h.abs() > 0.05),
        "the sea has waves"
    );
    assert_ne!(heights(&a), heights(&b), "they move with time");
    assert_eq!(
        a.vertices, again.vertices,
        "the same time gives the same sea"
    );
    let foam = a.attributes.point_weights.get("foam").expect("a foam map");
    assert!(foam.values().all(|f| (0.0..=1.0).contains(f)));
    assert!(!foam.is_empty(), "a windy sea has foam somewhere");
    assert_eq!(a.faces.len(), b.faces.len(), "only points move");
}

/// Motion blur reads the scene across the open shutter, so the Ocean op
/// moves the waves between the shutter's samples: deformation blur with
/// no velocities needed.
#[test]
fn motion_blur_sees_the_waves_move_across_the_shutter() {
    let mut e = Editor::default();
    let id = sea(&mut e, DVec3::ZERO, json!({"windSpeed": 14.0}));
    shown(&mut e, id, 12);
    let blur = operandi_core::motion_blur::MotionBlur {
        enable: true,
        shutter: 1.0,
        ..Default::default()
    };
    let (now, rate) = (e.scene.time.current, e.scene.time.rate);
    let at = |k| {
        let scene = e.evaluated_at(blur.sample_time(now, rate, k, 3), Purpose::Final);
        heights(&scene.item(id).unwrap().mesh)
    };
    let (open, middle, close) = (at(0), at(1), at(2));
    assert_ne!(open, middle, "the waves move while the shutter is open");
    assert_ne!(middle, close);
    let step = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max)
    };
    assert!(
        step(&open, &close) < 0.5,
        "a frame moves them a little, not a whole wave"
    );
    assert_eq!(
        middle,
        heights(&shown(&mut e, id, 12)),
        "the middle is the frame itself"
    );
}

/// The waves are laid out in the world: moving the item sideways shows the
/// same sea at the same world places.
#[test]
fn the_sea_stays_put_when_the_item_moves() {
    let mut e = Editor::default();
    let here = sea(&mut e, DVec3::ZERO, json!({}));
    // 5 m is four of the plane's 1.25 m cells: its points sit on the same
    // world places as the first plane's.
    let there = sea(&mut e, dvec3(5.0, 0.0, 0.0), json!({}));
    let (a, b) = (shown(&mut e, here, 12), shown(&mut e, there, 12));
    let moved: Vec<DVec3> = b
        .vertices
        .iter()
        .map(|p| *p + dvec3(5.0, 0.0, 0.0))
        .collect();
    let shared = (a.vertices.iter())
        .filter(|p| p.x > -14.0 && p.x < 14.0)
        .filter(|p| moved.iter().any(|q| (**p - *q).length() < 1e-4))
        .count();
    let inside = a
        .vertices
        .iter()
        .filter(|p| p.x > -14.0 && p.x < 14.0)
        .count();
    assert!(
        shared * 10 >= inside * 9,
        "{shared} of {inside} points match"
    );
}

fn add_box(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Raft".into();
    item.mesh = cube_geometry(DVec3::ZERO, dvec3(2.0, 0.4, 1.0))
        .unwrap()
        .into();
    item.transform.translation = at;
    let id = item.id;
    ok(e, &format!("operandi.physics.makeDynamic item:{id}"));
    ok(
        e,
        &format!("operandi.physics.set item:{id} attr:density value:500"),
    );
    id
}

fn height_at(e: &mut Editor, id: u64, frame: i64) -> f64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    e.evaluated(Purpose::Final)
        .world_matrix(id)
        .unwrap()
        .w_axis
        .y
}

#[test]
fn a_water_force_floats_a_box_half_under() {
    let mut e = Editor::default();
    let raft = add_box(&mut e, dvec3(0.0, 1.0, 0.0));
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.force.add type:water position:[0,0.5,0]",
    );
    let y = height_at(&mut e, raft, 96);
    assert!(
        (y - 0.5).abs() < 0.06,
        "half as dense as water: centre at the water line, {y}"
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
}

#[test]
fn a_water_force_on_an_ocean_item_rides_its_waves() {
    let mut e = Editor::default();
    let sea_id = sea(&mut e, DVec3::ZERO, json!({"windSpeed": 9.0}));
    let raft = add_box(&mut e, dvec3(2.0, 0.3, 1.0));
    e.scene.select_item(Some(sea_id));
    ok(&mut e, "operandi.physics.force.add type:water");
    let force = e.scene.active().unwrap().id;
    let f = e
        .scene
        .item(force)
        .unwrap()
        .physics_force()
        .unwrap()
        .clone();
    assert_eq!(
        f.water,
        Some(sea_id),
        "a new Water force reads the picked sea"
    );
    let mut ys = Vec::new();
    for frame in [40, 50, 60, 70, 80] {
        ys.push(height_at(&mut e, raft, frame));
    }
    let (lo, hi) = ys
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &y| (a.min(y), b.max(y)));
    assert!(lo > -1.5 && hi < 1.5, "it stays at the surface: {ys:?}");
    assert!(hi - lo > 0.02, "it bobs with the waves: {ys:?}");
    // Without an Ocean op the item can't be floated on.
    let plain = {
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active().unwrap().id
    };
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:water value:{plain}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:3");
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver).join("\n");
    assert!(problems.contains("has no Ocean op"), "{problems}");
}

/// A raft dropped on the sea with Wake on leaves rings that the Ocean op
/// shows on the sea; with Wake off the sea is the ocean's alone. The
/// setting is one undo step and is saved.
#[test]
fn a_wake_shows_on_the_sea_it_floats_on() {
    let run = |wake: bool| {
        let mut e = Editor::default();
        let sea_id = sea(&mut e, DVec3::ZERO, json!({"windSpeed": 3.0}));
        let raft = add_box(&mut e, dvec3(0.0, 1.5, 0.0));
        e.scene.select_item(Some(sea_id));
        ok(&mut e, "operandi.physics.force.add type:water");
        let force = e.scene.active().unwrap().id;
        if wake {
            ok(
                &mut e,
                &format!("operandi.physics.force.set item:{force} attr:wake value:true"),
            );
            ok(
                &mut e,
                &format!("operandi.physics.force.set item:{force} attr:wakeSize value:30"),
            );
        }
        height_at(&mut e, raft, 30);
        let solver = e.scene.dynamics_solvers().next().unwrap().id;
        assert!(
            e.physics_problems(solver).is_empty(),
            "{:?}",
            e.physics_problems(solver)
        );
        let mesh = shown(&mut e, sea_id, 30);
        (e, force, mesh)
    };
    let (_, _, plain) = run(false);
    let (mut e, force, waked) = run(true);
    let near = |m: &Mesh| -> Vec<f64> {
        (m.vertices.iter())
            .filter(|p| p.x.abs() < 8.0 && p.z.abs() < 8.0)
            .map(|p| p.y)
            .collect()
    };
    let most = (near(&plain).iter().zip(near(&waked)))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    assert!(most > 0.005, "the raft's rings show on the sea: {most}");
    let far = |m: &Mesh| -> Vec<f64> {
        (m.vertices.iter())
            .filter(|p| p.x.abs() > 16.0)
            .map(|p| p.y)
            .collect()
    };
    assert_eq!(
        far(&plain),
        far(&waked),
        "outside the wake the sea is unchanged"
    );
    let f = e
        .scene
        .item(force)
        .unwrap()
        .physics_force()
        .unwrap()
        .clone();
    assert_eq!(f.wake.as_ref().map(|w| w.size), Some(30.0));
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.item(force).unwrap().physics_force().unwrap().wake,
        f.wake
    );
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let off = e.scene.item(force).unwrap().physics_force().unwrap();
    assert_eq!(off.wake, None, "each wake row is one undo step");
}

/// Spray and foam from nodes alone: a stormy sea, a Particles item with a
/// Water Crests emitter on it and a Water force. Particles are born only
/// on the sea, and the light foam that falls back floats near it; the
/// emitter's Crest Foam is one undo step and saves.
#[test]
fn water_crests_give_off_spray_that_floats_on_the_sea() {
    let mut e = Editor::default();
    let storm = json!({"windSpeed": 18.0, "chop": 1.4, "foamThreshold": 0.9});
    let sea_id = sea(&mut e, DVec3::ZERO, storm);
    e.scene.select_item(Some(sea_id));
    ok(&mut e, "operandi.physics.particles.add type:crests");
    let emitter = (e.scene.items.iter())
        .find(|i| i.particle_emitter().is_some())
        .unwrap()
        .id;
    let system = (e.scene.items.iter())
        .find(|i| i.is_particles())
        .unwrap()
        .id;
    let em = e
        .scene
        .item(emitter)
        .unwrap()
        .particle_emitter()
        .unwrap()
        .clone();
    assert_eq!(em.surface, Some(sea_id), "it emits from the selected sea");
    for (attr, value) in [("crestFoam", "0.2"), ("speed", "1"), ("lifetime", "0")] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{emitter} attr:{attr} value:{value}"),
        );
    }
    // Foam a fifth as dense as water.
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{system} attr:radius value:0.05"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{system} attr:mass value:0.1"),
    );
    e.scene.select_item(Some(sea_id));
    ok(&mut e, "operandi.physics.force.add type:water");
    ok(&mut e, "operandi.physics.simulate frame:60");
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
    let shown = shown(&mut e, system, 60);
    let points = &shown.vertices;
    assert!(points.len() > 20, "a storm throws spray: {}", points.len());
    assert!(
        points.iter().all(|p| p.x.abs() < 21.0 && p.z.abs() < 21.0),
        "born over the emitter's square"
    );
    let near = points.iter().filter(|p| p.y.abs() < 2.5).count();
    assert!(
        near * 10 >= points.len() * 9,
        "{near} of {} near the sea",
        points.len()
    );
    let f = |s: &Scene| {
        s.item(emitter)
            .unwrap()
            .particle_emitter()
            .unwrap()
            .crest_foam
    };
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(f(&back), 0.2);
    // Back past the three settings and the force: Crest Foam is undone alone.
    for _ in 0..6 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(f(&e.scene), physics_particles::CREST_FOAM);
}

#[test]
fn water_rows_are_one_undo_step_and_save_as_their_version() {
    let version = scene_features::version_of("water_force").expect("a feature");
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.force.add type:water");
    let force = e.scene.active().unwrap().id;
    let f = |s: &Scene| s.item(force).unwrap().physics_force().cloned().unwrap();
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:waterDensity value:1025"),
    );
    assert_eq!(f(&e.scene).water_density, 1025.0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(f(&e.scene).water_density, 1000.0);
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:waterDrag value:2"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(f(&back), f(&e.scene));
    assert_eq!(f(&back).kind, physics_forces::ForceType::Water);
    doc["version"] = (version - 1).into();
    let refused = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
}
