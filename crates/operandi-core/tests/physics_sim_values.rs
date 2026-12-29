//! Simulation values on a Particle Emitter and a Material Body, core side
//! (physics_values.rs): the `attr:value` commands and what they refuse,
//! particles that stick to a body or sleep, Material Body points that
//! sleep or swell, a liquid that reports it can't take them, and save and reopen
//! as version 162. Names and defaults are Operandi's own provisional ones
//! (PHYS-Q29).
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

/// A point emitter at y = 1 making particles for frames 1 to 3 that live
/// forever, with a collider floor at y = 0. Gives the Particles item and
/// the emitter.
fn emitting(e: &mut Editor) -> (u64, u64) {
    let floor = add_box(e, "Floor", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(e, &format!("operandi.physics.makeCollider item:{floor}"));
    e.scene.select_item(None);
    ok(e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in ["lifetime value:0", "end value:3", "speed value:0"] {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    (s, m)
}

fn emitter_values(e: &Editor, m: u64) -> Vec<(String, f64)> {
    let v = &e.scene.item(m).unwrap().particle_emitter().unwrap().values;
    v.iter().map(|(k, v)| (k.clone(), *v)).collect()
}

#[test]
fn values_are_set_removed_checked_and_undone() {
    let mut e = Editor::default();
    let (_, m) = emitting(&mut e);
    let set = |e: &mut Editor, rest: &str| {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:value {rest}"),
        );
    };
    set(&mut e, "name:stick value:1");
    set(&mut e, "name:heat value:0.25");
    assert_eq!(
        emitter_values(&e, m),
        [("heat".into(), 0.25), ("stick".into(), 1.0)]
    );
    set(&mut e, "name:heat value:none");
    assert_eq!(emitter_values(&e, m), [("stick".into(), 1.0)]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(emitter_values(&e, m).len(), 2);
    for (rest, says) in [
        ("name:stuck value:1", "stuck"),
        ("name:stuckX value:1", "stuck"),
        ("name:swollen value:1", "stuck"),
        ("name:\"a b\" value:1", "letters"),
        ("value:1", "name"),
        ("name:x value:nan", "finite"),
    ] {
        let text = format!("operandi.physics.emitter.set item:{m} attr:value {rest}");
        let message = err(&mut e, &text);
        assert!(message.contains(says), "{rest}: {message}");
    }
    let q: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(q["emitters"][0]["values"]["stick"], 1.0);
}

/// Without values the particles fall to the floor; with sleep they stay
/// where they were made.
#[test]
fn sleeping_particles_stay_where_they_are_made() {
    let lowest = |sleep: bool| {
        let mut e = Editor::default();
        let (s, m) = emitting(&mut e);
        if sleep {
            ok(
                &mut e,
                &format!("operandi.physics.emitter.set item:{m} attr:value name:sleep value:1"),
            );
        }
        let pts = points_at(&mut e, s, 30);
        assert!(!pts.is_empty());
        pts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
    };
    let fell = lowest(false);
    let held = lowest(true);
    assert!(fell < 0.2, "without sleep they land: {fell}");
    assert!(held > 0.95, "with sleep they stay at y = 1: {held}");
}

/// Particles with stick 1 that land on a sliding dynamic plank ride it
/// away; without they stay behind.
#[test]
fn sticking_particles_ride_the_body_they_land_on() {
    let run = |stick: bool| {
        let mut e = Editor::default();
        let (s, m) = emitting(&mut e);
        let floor = e.scene.items.iter().find(|i| i.name == "Floor").unwrap().id;
        let emitter = e.scene.item_mut(m).unwrap();
        emitter.transform.translation = dvec3(0., 0.4, 0.);
        // A plank resting on the floor, sliding along +X without friction.
        let plank = add_box(&mut e, "Plank", dvec3(0., 0.05, 0.), dvec3(2., 0.1, 2.));
        ok(
            &mut e,
            &format!("operandi.physics.makeDynamic item:{plank}"),
        );
        for (item, set) in [
            (plank, "velocity value:[1,0,0]"),
            (plank, "friction value:0"),
            (floor, "friction value:0"),
        ] {
            ok(
                &mut e,
                &format!("operandi.physics.set item:{item} attr:{set}"),
            );
        }
        // Frictionless particles too: friction and rolling resistance
        // would carry loose ones along as well.
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:friction value:0"),
        );
        if stick {
            ok(
                &mut e,
                &format!("operandi.physics.emitter.set item:{m} attr:value name:stick value:1"),
            );
        }
        let pts = points_at(&mut e, s, 30);
        assert!(!pts.is_empty());
        pts.iter().map(|p| p.x).sum::<f64>() / pts.len() as f64
    };
    let loose = run(false);
    let stuck = run(true);
    // The plank slides about 1.2 m in 30 frames.
    assert!(
        stuck > loose + 0.5,
        "stuck ones ride along: {loose} -> {stuck}"
    );
}

/// A sand body whose points sleep keeps its shape in the air.
#[test]
fn sleeping_material_points_hold_still() {
    let lowest = |sleep: bool| {
        let mut e = Editor::default();
        let id = add_box(&mut e, "Sand", dvec3(0., 1., 0.), DVec3::splat(0.4));
        ok(
            &mut e,
            &format!("operandi.physics.continuum.make item:{id} type:sand"),
        );
        ok(
            &mut e,
            &format!(
                "operandi.physics.continuum.set item:{id} attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]"
            ),
        );
        if sleep {
            ok(
                &mut e,
                &format!("operandi.physics.continuum.set item:{id} attr:value name:sleep value:1"),
            );
        }
        let pts = points_at(&mut e, id, 20);
        assert!(!pts.is_empty());
        pts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
    };
    let fell = lowest(false);
    let held = lowest(true);
    assert!(fell < 0.6, "awake sand falls: {fell}");
    assert!(held > 0.75, "asleep it stays near y = 0.8: {held}");
}

/// Sand told to swell grows: its grains push apart, so it ends wider than
/// the same sand as made (PHYS-Q64). A swell added from the list starts
/// at 1, as made.
#[test]
fn swelling_sand_pushes_apart() {
    let width = |swell: Option<f64>| {
        let mut e = Editor::default();
        let id = add_box(&mut e, "Sand", dvec3(0., 0.2, 0.), DVec3::splat(0.4));
        ok(
            &mut e,
            &format!("operandi.physics.continuum.make item:{id} type:sand"),
        );
        ok(
            &mut e,
            &format!(
                "operandi.physics.continuum.set item:{id} attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]"
            ),
        );
        if let Some(v) = swell {
            ok(
                &mut e,
                &format!(
                    "operandi.physics.continuum.set item:{id} attr:value name:swell value:{v}"
                ),
            );
        }
        let pts = points_at(&mut e, id, 12);
        let xs = pts.iter().map(|p| p.x);
        xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
    };
    let made = width(None);
    let swollen = width(Some(1.5));
    assert!(swollen > made * 1.2, "{made} -> {swollen}");
    assert_eq!(physics_values::start_of("swell"), 1.0);
}

/// A liquid takes values and rules (PHYS-Q41): a rule that takes out
/// the liquid above a height leaves none there.
#[test]
fn a_liquid_takes_values_and_rules() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Water", dvec3(0., 1., 0.), DVec3::splat(0.4));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:value name:heat value:1"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add target:{id} when:\"@y > 1 && @heat > 0\" set:remove to:1"
        ),
    );
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(problems.is_empty(), "{problems:?}");
    let pts = points_at(&mut e, id, 3);
    assert!(!pts.is_empty(), "the lower half stays");
    assert!(pts.iter().all(|p| p.y <= 1.0), "none above y = 1");
}

#[test]
fn values_save_as_version_162_and_older_files_refuse_them() {
    let mut e = Editor::default();
    let (_, m) = emitting(&mut e);
    assert!(version(&e).0 < 162);
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:value name:stick value:0.5"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 162);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(m).unwrap().particle_emitter(),
        e.scene.item(m).unwrap().particle_emitter()
    );
    doc["version"] = 161.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("162"));
}
