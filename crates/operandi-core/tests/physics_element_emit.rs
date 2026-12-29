//! Particle Emitters that emit from elements (Element Values), core
//! side: the commands and what they refuse, sparks born from particles
//! and from a dynamic body where a rule sets a value, sources the solver
//! can't use reported on its tab, and save and reopen as version 192.
//! Names are Operandi's own provisional ones (PHYS-Q49).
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

fn set(e: &mut Editor, emitter: u64, attr: &str) {
    ok(
        e,
        &format!("operandi.physics.emitter.set item:{emitter} attr:{attr}"),
    );
}

/// Five particles made on frame 2 at (0, 1, 0) that live to the end, and
/// a second emitter of the same system that emits from them by `burst`,
/// two per particle. Gives the Particles item and both emitters.
fn bursting() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let first = e.scene.particle_emitters().next().unwrap().id;
    for attr in [
        "rate value:0",
        "burst value:5",
        "start value:2",
        "end value:2",
        "lifetime value:0",
    ] {
        set(&mut e, first, attr);
    }
    ok(&mut e, &format!("operandi.physics.emitter.add system:{s}"));
    let sparks = e.scene.active().unwrap().id;
    for attr in [
        "type value:elements",
        "byValue value:burst",
        "rate value:2",
        "lifetime value:0",
    ] {
        set(&mut e, sparks, attr);
    }
    (e, s, first, sparks)
}

/// How many particles item `s` shows on `frame`.
fn count(e: &mut Editor, s: u64, frame: i64) -> usize {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    shown.item(s).unwrap().mesh.vertices.len()
}

fn problems(e: &mut Editor) -> Vec<String> {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    e.physics_sync();
    e.physics_problems(solver)
}

#[test]
fn particles_burst_into_more_where_a_rule_sets_the_value() {
    let (mut e, s, _, _) = bursting();
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:burst to:\"frame == 5\""),
    );
    assert_eq!(count(&mut e, s, 5), 5, "set at the end of frame 5");
    assert_eq!(count(&mut e, s, 6), 15, "two new ones from each");
    assert_eq!(count(&mut e, s, 9), 15, "only once");
}

#[test]
fn a_dynamic_body_emits_where_its_value_is_set() {
    let (mut e, s, first, sparks) = bursting();
    set(&mut e, first, "enable value:off");
    let body = add_box(&mut e, "Kernel", dvec3(3., 2., 0.), 0.1);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    set(&mut e, sparks, &format!("eventSystem value:{body}"));
    set(&mut e, sparks, "rate value:3");
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{body} set:burst to:\"frame == 4\""),
    );
    assert!(problems(&mut e).is_empty(), "{:?}", problems(&mut e));
    assert_eq!(count(&mut e, s, 4), 0);
    assert_eq!(count(&mut e, s, 6), 3, "three from the kernel");
}

#[test]
fn element_emitters_check_what_they_are_given() {
    let (mut e, _, _, sparks) = bursting();
    let plain = add_box(&mut e, "Plain", dvec3(5., 0., 0.), 1.0);
    let said = err(
        &mut e,
        &format!("operandi.physics.emitter.set item:{sparks} attr:eventSystem value:{plain}"),
    );
    assert!(said.contains("isn't a Particles item, cloth"), "{said}");
    let said = err(
        &mut e,
        &format!("operandi.physics.emitter.set item:{sparks} attr:byValue value:\"a b\""),
    );
    assert!(!said.is_empty());
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{plain}"),
    );
    set(&mut e, sparks, &format!("eventSystem value:{plain}"));
    let got = problems(&mut e);
    assert!(
        got.iter()
            .any(|p| p.contains("Plain isn't simulated by this solver")),
        "a collider has no elements: {got:?}"
    );
    set(&mut e, sparks, "eventSystem value:none");
    set(&mut e, sparks, "byValue value:none");
    let got = problems(&mut e);
    assert!(
        got.iter().any(|p| p.contains("Emit by Value")),
        "the value is needed: {got:?}"
    );
}

#[test]
fn element_emitters_save_as_version_192_and_older_files_refuse_them() {
    let (mut e, _, _, sparks) = bursting();
    set(&mut e, sparks, "inheritValues value:off");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 192);
    let back = persistence::decode(&bytes).unwrap();
    let emitter = |scene: &Scene| scene.item(sparks).unwrap().particle_emitter().cloned();
    assert_eq!(emitter(&back), emitter(&e.scene));
    let m = emitter(&back).unwrap();
    assert_eq!(m.by_value.as_deref(), Some("burst"));
    assert!(!m.inherit_values);
    doc["version"] = 191.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("192"));
    e.dispatch(Command::Undo).unwrap();
    let m = e
        .scene
        .item(sparks)
        .unwrap()
        .particle_emitter()
        .unwrap()
        .clone();
    assert!(m.inherit_values, "Inherit Values is one undo step");
}
