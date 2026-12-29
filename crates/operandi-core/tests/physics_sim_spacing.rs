//! Particles that keep apart and the Surface force, core side: the
//! commands and their undo, particles from one point spreading out,
//! particles pulled onto a mesh's surface, the problem a Surface force
//! without a mesh reports, and save and reopen as version 165. Names and
//! defaults are Operandi's own provisional ones (PHYS-Q32).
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// The world-space points item `id` shows at `frame`, simulating to it.
fn points_at(e: &mut Editor, id: u64, frame: i64) -> Vec<DVec3> {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let world = scene.world_matrix(id).unwrap();
    (scene.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

fn version(e: &Editor) -> (u64, Value, Vec<u8>) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    (doc["version"].as_u64().unwrap(), doc, bytes)
}

/// A point emitter at `at` making particles for frames 1 to 3 that live
/// forever and start still, with no gravity. Gives the Particles item and
/// the emitter.
fn emitting(e: &mut Editor, at: DVec3) -> (u64, u64) {
    e.scene.select_item(None);
    ok(
        e,
        &format!(
            "operandi.physics.particles.add position:[{},{},{}]",
            at.x, at.y, at.z
        ),
    );
    ok(e, "operandi.physics.solver.set attr:gravity value:[0,0,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in [
        "lifetime value:0",
        "end value:3",
        "speed value:0",
        "rate value:600",
    ] {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    (s, m)
}

fn widest(points: &[DVec3], from: DVec3) -> f64 {
    points.iter().map(|p| p.distance(from)).fold(0.0, f64::max)
}

#[test]
fn particles_from_one_point_spread_out_when_they_keep_apart() {
    let at = dvec3(0., 1., 0.);
    let mut e = Editor::default();
    let (s, _) = emitting(&mut e, at);
    let together = points_at(&mut e, s, 20);
    assert!(together.len() > 20, "{} particles", together.len());
    assert!(widest(&together, at) < 0.01, "{}", widest(&together, at));

    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:keepApart value:on"),
    );
    let system = |e: &Editor| e.scene.item(s).unwrap().particles().unwrap().keep_apart;
    assert!(system(&e));
    let apart = points_at(&mut e, s, 20);
    assert_eq!(apart.len(), together.len());
    assert!(widest(&apart, at) > 0.1, "{}", widest(&apart, at));
    assert!(apart.iter().all(|p| p.is_finite()));

    e.dispatch(Command::Undo).unwrap();
    assert!(!system(&e));
}

#[test]
fn a_surface_force_pulls_particles_onto_a_mesh() {
    let mut e = Editor::default();
    let cube = add_box(&mut e, "Cube", dvec3(0., 1., 0.), DVec3::ONE);
    let (s, _) = emitting(&mut e, dvec3(1.5, 1., 0.));
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.force.add type:surface");
    let force = e.scene.active().unwrap().id;
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("needs a mesh")),
        "{problems:?}"
    );

    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:surface value:{cube}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:drag value:3"),
    );
    let points = points_at(&mut e, s, 60);
    assert!(points.len() > 20);
    let problems = e.physics_problems(solver);
    assert!(problems.is_empty(), "{problems:?}");
    for p in &points {
        // The +X face of the cube is at x = 0.5.
        assert!((p.x - 0.5).abs() < 0.1, "on the surface: {p:?}");
    }

    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:surface value:none"),
    );
    let force_surface = |e: &Editor| {
        e.scene
            .item(force)
            .unwrap()
            .physics_force()
            .unwrap()
            .surface
    };
    assert_eq!(force_surface(&e), None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(force_surface(&e), Some(cube));
}

#[test]
fn keep_apart_saves_as_version_165_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let (s, _) = emitting(&mut e, DVec3::ZERO);
    assert!(version(&e).0 < 165);
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:keepApart value:on"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 165);
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(s).unwrap().particles().unwrap().keep_apart);
    doc["version"] = 164.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("165"));
}

#[test]
fn a_surface_force_saves_as_version_165() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.force.add type:surface");
    assert_eq!(version(&e).0, 165);
}
