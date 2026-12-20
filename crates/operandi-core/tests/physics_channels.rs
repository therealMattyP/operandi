//! Physics settings as channels (the Dynamics Solver and Force,
//! physics_channels.rs; bodies, physics_body_channels.rs; Particle
//! Emitters, physics_emitter_channels.rs): read and set by name in one
//! undo step, typed for the Schematic's ports, keyable, and keyed values
//! reach the simulation (most at the solver's start frame, a force's
//! strength and an emitter's rate on every frame). Channel names are
//! Operandi's own provisional ones (PHYS-Q01, PHYS-Q24).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::animation::{self, ChannelKey};
use operandi_core::evaluate::Purpose;
use operandi_core::nodes::graph_model::PortType;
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

fn read(e: &mut Editor, item: u64, name: &str) -> String {
    command_line::run_line(e, &format!("item.channel item:{item} name:{name} value:?"))
        .expect("headless")
        .expect("answers")
        .expect("a value")
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn position(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

/// A dynamic 0.5 m box at `at` and the scene's Dynamics Solver.
fn floating(at: DVec3) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
        .unwrap()
        .into();
    item.transform.translation = at;
    let b = item.id;
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, b, solver)
}

/// Keys `name` of `item` to `value` at `frame`.
fn key(e: &mut Editor, item: u64, name: &str, frame: i64, value: f64) {
    go_to(e, frame);
    ok(
        e,
        &format!("item.channel item:{item} name:{name} value:{value}"),
    );
    ok(e, &format!("operandi.key.set channels:{item}:{name}"));
}

/// Every setting is a channel that reads the item, sets it in one undo
/// step through the Properties edit, and refuses what that edit refuses.
#[test]
fn solver_and_force_settings_are_channels_with_one_undo_step() {
    let (mut e, _, solver) = floating(DVec3::ZERO);
    assert_eq!(read(&mut e, solver, "solverSubsteps"), "4");
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverSubsteps value:8"),
    );
    assert_eq!(
        e.scene
            .item(solver)
            .unwrap()
            .dynamics_solver()
            .unwrap()
            .substeps,
        8
    );
    assert_eq!(e.history.undo.len(), undo + 1);
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverGravityY value:-3"),
    );
    let gravity = e
        .scene
        .item(solver)
        .unwrap()
        .dynamics_solver()
        .unwrap()
        .gravity;
    assert_eq!(gravity, dvec3(0., -3., 0.));
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverMethod value:avbd"),
    );
    assert_eq!(read(&mut e, solver, "solverMethod"), "avbd");
    let refused = err(
        &mut e,
        &format!("item.channel item:{solver} name:solverSubsteps value:0"),
    );
    assert!(refused.contains("Substeps"), "{refused}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&mut e, solver, "solverMethod"), "rapier");

    ok(&mut e, "operandi.physics.force.add type:vortex");
    let force = e.scene.physics_forces().next().unwrap().id;
    assert_eq!(read(&mut e, force, "forceType"), "vortex");
    ok(
        &mut e,
        &format!("item.channel item:{force} name:forceStrength value:2.5"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{force} name:forceFalloffSizeY value:3"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{force} name:forceFalloff value:cylinder"),
    );
    let f = e
        .scene
        .item(force)
        .unwrap()
        .physics_force()
        .unwrap()
        .clone();
    assert_eq!(f.strength, 2.5);
    assert_eq!(f.falloff_size, [1., 3., 1.]);
    assert_eq!(read(&mut e, force, "forceFalloff"), "cylinder");
    ok(
        &mut e,
        &format!("item.channel item:{force} name:forceSoftening value:50cm"),
    );
    assert_eq!(read(&mut e, force, "forceSoftening"), "0.5");
    ok(
        &mut e,
        &format!("item.channel item:{force} name:forceInward value:25%"),
    );
    assert_eq!(read(&mut e, force, "forceInward"), "0.25");
    let refused = err(
        &mut e,
        &format!("item.channel item:{force} name:forceInward value:2"),
    );
    assert!(refused.contains("Inward"), "{refused}");
    // A solver has no force channels and the other way round.
    let wrong = err(
        &mut e,
        &format!("item.channel item:{solver} name:forceStrength value:1"),
    );
    assert!(wrong.contains("forceStrength"), "{wrong}");
    let wrong = err(
        &mut e,
        &format!("item.channel item:{force} name:solverSeed value:1"),
    );
    assert!(wrong.contains("solverSeed"), "{wrong}");
}

/// A Schematic item node maps the channels with typed ports: numbers,
/// whole numbers for choices and counts, booleans for switches.
#[test]
fn channels_map_on_the_schematic_with_typed_ports() {
    let (mut e, _, solver) = floating(DVec3::ZERO);
    ok(&mut e, "operandi.physics.force.add type:wind");
    let force = e.scene.physics_forces().next().unwrap().id;
    let ty =
        |e: &Editor, item, name| rigging::rig_port_types::item_channel_type(&e.scene, item, name);
    assert_eq!(ty(&e, force, "forceStrength"), PortType::Number);
    assert_eq!(ty(&e, force, "forceType"), PortType::Integer);
    assert_eq!(ty(&e, force, "forceEnable"), PortType::Boolean);
    assert_eq!(ty(&e, solver, "solverGravityY"), PortType::Number);
    assert_eq!(ty(&e, solver, "solverSubsteps"), PortType::Integer);
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{force} channel:forceStrength as:input"),
    );
    let map = e
        .scene
        .animation
        .rig
        .node_maps
        .iter()
        .find(|m| m.item == force)
        .unwrap();
    assert_eq!(map.inputs, vec!["forceStrength".to_string()]);
}

/// Keys play back into the settings like any channel's.
#[test]
fn keyed_settings_pose_with_the_time() {
    let (mut e, _, _) = floating(DVec3::ZERO);
    ok(&mut e, "operandi.physics.force.add type:directional");
    let force = e.scene.physics_forces().next().unwrap().id;
    key(&mut e, force, "forceStrength", 0, 0.);
    key(&mut e, force, "forceStrength", 10, 10.);
    assert!(
        e.scene
            .animation
            .channels
            .contains_key(&ChannelKey::new(force, "forceStrength"))
    );
    go_to(&mut e, 5);
    let mid = e
        .scene
        .item(force)
        .unwrap()
        .physics_force()
        .unwrap()
        .strength;
    assert!(mid > 0. && mid < 10., "{mid}");
    go_to(&mut e, 10);
    let end = e
        .scene
        .item(force)
        .unwrap()
        .physics_force()
        .unwrap()
        .strength;
    assert!((end - 10.).abs() < 1e-9, "{end}");
    assert_eq!(
        animation::read(&e.scene, &ChannelKey::new(force, "forceStrength")),
        Some(end)
    );
}

/// A keyed force strength reaches the solver on every frame: the force is
/// off at the start frame and still pushes the box later on.
#[test]
fn a_keyed_force_strength_pushes_on_every_frame() {
    let (mut e, b, solver) = floating(DVec3::ZERO);
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverGravityY value:0"),
    );
    ok(
        &mut e,
        "operandi.physics.force.add type:directional position:[0,0,0]",
    );
    let force = e.scene.physics_forces().next().unwrap().id;
    key(&mut e, force, "forceStrength", 0, 0.);
    key(&mut e, force, "forceStrength", 6, 0.);
    key(&mut e, force, "forceStrength", 7, 20.);
    go_to(&mut e, 0);
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let y = position(&e, b).y;
    assert!(
        y > 0.5,
        "pushed up along the force's Y axis once keyed on: {y}"
    );
}

/// A keyed solver setting takes its value at the start frame, wherever
/// the current time is when the scene changes.
#[test]
fn a_keyed_solver_setting_is_read_at_the_start_frame() {
    let (mut e, b, solver) = floating(dvec3(0., 5., 0.));
    key(&mut e, solver, "solverGravityY", 0, -9.81);
    key(&mut e, solver, "solverGravityY", 30, 0.);
    go_to(&mut e, 30);
    ok(
        &mut e,
        &format!("transform.channel name:pos.X value:0.25 item:{b}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let y = position(&e, b).y;
    assert!(y < 4.0, "falls under the start frame's gravity: {y}");
}

/// A body's settings are channels on its item: one undo step each,
/// refused out of range, typed ports, and keys that pose the body.
#[test]
fn body_settings_are_channels() {
    let (mut e, b, _) = floating(DVec3::ZERO);
    assert_eq!(read(&mut e, b, "bodyType"), "dynamic");
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!("item.channel item:{b} name:bodyMass value:12"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{b} name:bodyMassMode value:mass"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{b} name:bodyBounce value:50%"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{b} name:bodyVelocityY value:3"),
    );
    assert_eq!(e.history.undo.len(), undo + 4);
    let body = e.scene.item(b).unwrap().physics_body().unwrap().clone();
    assert_eq!(body.mass, 12.);
    assert_eq!(body.restitution, 0.5);
    assert_eq!(body.velocity, dvec3(0., 3., 0.));
    assert_eq!(read(&mut e, b, "bodyMassMode"), "mass");
    let refused = err(
        &mut e,
        &format!("item.channel item:{b} name:bodyBounce value:2"),
    );
    assert!(refused.contains("Bounce"), "{refused}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&mut e, b, "bodyVelocityY"), "0");
    // A mesh without a body has no body channels.
    e.dispatch(Command::NewMesh).unwrap();
    let plain = e.scene.active().unwrap().id;
    let wrong = err(
        &mut e,
        &format!("item.channel item:{plain} name:bodyMass value:1"),
    );
    assert!(wrong.contains("bodyMass"), "{wrong}");
    let ty =
        |e: &Editor, item, name| rigging::rig_port_types::item_channel_type(&e.scene, item, name);
    assert_eq!(ty(&e, b, "bodyFriction"), PortType::Number);
    assert_eq!(ty(&e, b, "bodyType"), PortType::Integer);
    assert_eq!(ty(&e, b, "bodyMaySleep"), PortType::Boolean);
    key(&mut e, b, "bodyFriction", 0, 0.);
    key(&mut e, b, "bodyFriction", 10, 1.);
    go_to(&mut e, 5);
    let mid = e.scene.item(b).unwrap().physics_body().unwrap().friction;
    assert!(mid > 0. && mid < 1., "{mid}");
}

/// A Particle Emitter's settings are channels and map on its Schematic
/// node with typed ports.
#[test]
fn emitter_settings_are_channels() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,0,0]");
    let m = e.scene.particle_emitters().next().unwrap().id;
    assert_eq!(read(&mut e, m, "emitterRate"), "50");
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!("item.channel item:{m} name:emitterRate value:200"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{m} name:emitterShape value:box"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{m} name:emitterSizeY value:2"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{m} name:emitterSpeedRandom value:25%"),
    );
    assert_eq!(e.history.undo.len(), undo + 4);
    let emitter = e.scene.item(m).unwrap().particle_emitter().unwrap().clone();
    assert_eq!(emitter.rate, 200.);
    assert_eq!(emitter.extent, [0.5, 2., 0.5]);
    assert_eq!(emitter.speed_random, 0.25);
    assert_eq!(read(&mut e, m, "emitterShape"), "box");
    let refused = err(
        &mut e,
        &format!("item.channel item:{m} name:emitterRate value:-1"),
    );
    assert!(refused.contains("Rate"), "{refused}");
    let ty =
        |e: &Editor, item, name| rigging::rig_port_types::item_channel_type(&e.scene, item, name);
    assert_eq!(ty(&e, m, "emitterRate"), PortType::Number);
    assert_eq!(ty(&e, m, "emitterBurst"), PortType::Integer);
    assert_eq!(ty(&e, m, "emitterEnable"), PortType::Boolean);
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{m} channel:emitterRate as:input"),
    );
    let map = e
        .scene
        .animation
        .rig
        .node_maps
        .iter()
        .find(|n| n.item == m)
        .unwrap();
    assert_eq!(map.inputs, vec!["emitterRate".to_string()]);
}

/// How many particles Particles item `system` shows at `frame`.
fn particle_count(e: &mut Editor, system: u64, frame: i64) -> usize {
    go_to(e, frame);
    let shown = e.evaluated(Purpose::Final);
    shown.item(system).unwrap().mesh.vertices.len()
}

/// A keyed Emission Rate reaches the solver on every frame: the emitter
/// stays silent while keyed to 0 and emits once its key turns it on.
#[test]
fn a_keyed_emitter_rate_emits_on_every_frame() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,5,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    ok(
        &mut e,
        &format!("item.channel item:{m} name:emitterLifetime value:0"),
    );
    key(&mut e, m, "emitterRate", 0, 0.);
    key(&mut e, m, "emitterRate", 12, 0.);
    key(&mut e, m, "emitterRate", 13, 240.);
    go_to(&mut e, 0);
    ok(&mut e, "operandi.physics.simulate frame:24");
    assert_eq!(particle_count(&mut e, s, 10), 0, "silent while keyed to 0");
    let later = particle_count(&mut e, s, 24);
    assert!(later > 50, "emits once keyed on: {later}");
}
