//! A liquid as a field, core side: a rule reads `depth()` of a liquid
//! item, so a bubble made on a pool's floor rises to the surface; a
//! Smoke Flow force may name a liquid, whose flow then carries what is
//! in it; a field function of the wrong kind of item is refused. Names
//! are Operandi's own design (PHYS-Q30, PHYS-Q50).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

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

/// The pool's surface, metres up.
const SURFACE: f64 = 0.3;

/// A still pool [`SURFACE`] deep in a 1 m domain and one particle made
/// `y` m up on frame 2, with drag. Gives the editor, the pool and the
/// Particles item.
fn pool(y: f64) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let size = dvec3(1.0, SURFACE, 1.0);
    let water = add_box(&mut e, "Pool", dvec3(0., SURFACE / 2.0, 0.), size);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{water} type:liquid"),
    );
    for what in [
        "domain value:[-0.5,0,-0.5,0.5,1,0.5]",
        "resolution value:0.05",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{water} attr:{what}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.particles.add position:[0,{y},0]"),
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    for attr in ["drag value:4", "collide value:off"] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{attr}"),
        );
    }
    let emitter = e.scene.particle_emitters().next().unwrap().id;
    for attr in [
        "rate value:0",
        "burst value:1",
        "start value:2",
        "end value:2",
        "speed value:0",
        "lifetime value:0",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{emitter} attr:{attr}"),
        );
    }
    (e, water, s)
}

/// The particle's height on `frame`.
fn height(e: &mut Editor, s: u64, frame: i64) -> f64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let points = &shown.item(s).unwrap().mesh.vertices;
    assert_eq!(points.len(), 1, "the particle on frame {frame}");
    points[0].y
}

fn problems(e: &mut Editor) -> String {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    e.physics_sync();
    e.physics_problems(solver).join("\n")
}

#[test]
fn a_rule_reading_depth_lifts_a_bubble_to_the_surface() {
    let (mut e, _, s) = pool(0.04);
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:under to:\"if(depth(Pool) > 0, 1, 0)\""),
    );
    ok(
        &mut e,
        "operandi.physics.force.add type:directional position:[0,0,0]",
    );
    let force = e.scene.active().unwrap().id;
    for attr in [
        "strength value:19.62",
        "ignoreMass value:on",
        "byValue value:under",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{force} attr:{attr}"),
        );
    }
    let at = height(&mut e, s, 40);
    assert!(problems(&mut e).is_empty(), "{}", problems(&mut e));
    assert!(
        (at - SURFACE).abs() < 0.08,
        "at the surface ({SURFACE} m): {at}"
    );
}

#[test]
fn a_flow_force_may_follow_a_liquid() {
    let (mut e, water, s) = pool(0.15);
    let sunk = height(&mut e, s, 8);
    ok(
        &mut e,
        "operandi.physics.force.add type:flow position:[0,0,0]",
    );
    let force = e.scene.active().unwrap().id;
    for attr in [format!("domain value:{water}"), "strength value:50".into()] {
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{force} attr:{attr}"),
        );
    }
    let held = height(&mut e, s, 8);
    assert!(problems(&mut e).is_empty(), "{}", problems(&mut e));
    assert!(
        held > sunk + 0.03,
        "the still pool holds it: {held}, without: {sunk}"
    );
}

#[test]
fn depth_of_something_not_a_liquid_is_refused() {
    let (mut e, _, s) = pool(0.04);
    add_box(&mut e, "Crate", dvec3(3., 0.5, 0.), DVec3::splat(0.2));
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:under to:\"depth(Crate)\""),
    );
    height(&mut e, s, 3);
    assert!(problems(&mut e).contains("Crate"), "{}", problems(&mut e));
}
