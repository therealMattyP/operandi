//! Physics forces, goals and events, core side (physics stage 3): the
//! Dynamics Force item and its commands (force.add, force.set), goals on
//! bodies, save and reopen, and all of it simulated through the scene
//! adapter. Names and defaults are Operandi's own provisional ones
//! (PHYS-Q12).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_forces::{FalloffKind, ForceType};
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn select(e: &mut Editor, items: &[u64]) {
    e.scene.select_item(None);
    for &id in items {
        e.scene.toggle_item(id);
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn position(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn forces(e: &Editor) -> Vec<u64> {
    e.scene.physics_forces().map(|i| i.id).collect()
}

/// A dynamic 0.5 m box at `at` in a scene without gravity.
fn floating(at: DVec3) -> (Editor, u64) {
    let mut e = Editor::default();
    let b = add_box(&mut e, "Box", at, DVec3::splat(0.5));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,0,0]",
    );
    select(&mut e, &[]);
    (e, b)
}

/// Add places a force at the selection's middle (or position:), selects
/// it, and is one undo step; an unknown type is refused.
#[test]
fn add_places_and_selects_a_force_in_one_undo_step() {
    let (mut e, b) = floating(dvec3(2., 1., 0.));
    select(&mut e, &[b]);
    ok(&mut e, "operandi.physics.force.add type:wind");
    let [id] = forces(&e)[..] else {
        panic!("one force")
    };
    let f = e.scene.item(id).unwrap().physics_force().unwrap();
    assert_eq!(f.kind, ForceType::Wind);
    assert!(f.enabled);
    assert!(position(&e, id).distance(dvec3(2., 1., 0.)) < 1e-9);
    assert_eq!(e.scene.selection.item, Some(id));
    ok(
        &mut e,
        "operandi.physics.force.add type:vortex position:[0,5,0]",
    );
    assert!(position(&e, forces(&e)[1]).distance(dvec3(0., 5., 0.)) < 1e-9);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(forces(&e).is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(forces(&e), vec![id]);
    assert!(err(&mut e, "operandi.physics.force.add type:gust").contains("type is"));
    assert_eq!(forces(&e).len(), 1);
}

/// Settings edit by command, out-of-range values and non-bodies are
/// refused, undo puts them back, and the query lists them.
#[test]
fn force_settings_edit_check_undo_and_query() {
    let (mut e, b) = floating(DVec3::ZERO);
    ok(&mut e, "operandi.physics.force.add type:turbulence");
    let id = forces(&e)[0];
    let f = |e: &Editor| e.scene.item(id).unwrap().physics_force().unwrap().clone();
    ok(&mut e, "operandi.physics.force.set attr:strength value:12");
    ok(&mut e, "operandi.physics.force.set attr:octaves value:4");
    ok(
        &mut e,
        "operandi.physics.force.set attr:falloff value:cylinder",
    );
    ok(
        &mut e,
        "operandi.physics.force.set attr:falloffSize value:[2,3,1]",
    );
    ok(&mut e, "operandi.physics.force.set attr:curve value:smooth");
    ok(
        &mut e,
        &format!("operandi.physics.force.set attr:bodies value:[{b}]"),
    );
    let now = f(&e);
    assert_eq!(now.strength, 12.0);
    assert_eq!(now.octaves, 4);
    assert_eq!(now.falloff, FalloffKind::Cylinder);
    assert_eq!(now.falloff_size, [2.0, 3.0, 1.0]);
    assert_eq!(now.bodies, vec![b]);
    assert!(err(&mut e, "operandi.physics.force.set attr:octaves value:20").contains("Octaves"));
    assert!(err(&mut e, "operandi.physics.force.set attr:inward value:2").contains("Inward"));
    assert!(
        err(
            &mut e,
            "operandi.physics.force.set attr:falloffSize value:[0,1,1]"
        )
        .contains("falloff size")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.force.set attr:bodies value:[{id}]")
        )
        .contains("isn't a physics body")
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(f(&e).bodies.is_empty());
    let q = answer(&mut e, "operandi.physics.query");
    let listed = &q["forces"][0];
    assert_eq!(listed["item"], id);
    assert_eq!(listed["type"], "turbulence");
    assert_eq!(listed["falloff"], "cylinder");
    select(&mut e, &[b]);
    assert!(
        err(&mut e, "operandi.physics.force.set attr:strength value:1")
            .contains("Select Dynamics Forces")
    );
}

/// Changing a force's Type gives untouched settings the new type's
/// starting values (a Wind made a Vortex pushes like a new Vortex), keeps
/// the ones the person set, and undo puts the old ones back.
#[test]
fn a_new_type_brings_its_own_starting_values() {
    let (mut e, _) = floating(DVec3::ZERO);
    ok(&mut e, "operandi.physics.force.add type:wind");
    let id = forces(&e)[0];
    let f = |e: &Editor| e.scene.item(id).unwrap().physics_force().unwrap().clone();
    ok(&mut e, "operandi.physics.force.set attr:type value:vortex");
    let vortex = physics_forces::PhysicsForce::new(ForceType::Vortex);
    assert_eq!(f(&e).kind, ForceType::Vortex);
    assert_eq!(f(&e).strength, vortex.strength);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(f(&e).kind, ForceType::Wind);
    assert_eq!((f(&e).strength, f(&e).speed), (2.0, 5.0));
    ok(&mut e, "operandi.physics.force.set attr:strength value:3");
    ok(
        &mut e,
        "operandi.physics.force.set attr:type value:turbulence",
    );
    assert_eq!(f(&e).strength, 3.0, "a value the person set stays");
    assert_eq!(
        f(&e).speed,
        1.0,
        "Wind's untouched speed becomes Turbulence's"
    );
}

/// A force and a goal save and reopen with every setting, as native
/// version 102.
#[test]
fn forces_and_goals_save_and_reopen() {
    let (mut e, b) = floating(DVec3::ZERO);
    ok(&mut e, "operandi.physics.force.add type:newton");
    let id = forces(&e)[0];
    ok(
        &mut e,
        "operandi.physics.force.set attr:softening value:0.25",
    );
    ok(&mut e, "operandi.physics.force.set attr:invert value:on");
    let goal = e.scene.add_locator().unwrap();
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goal value:{goal}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goalStrength value:40"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goalTurn value:on"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 102);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().physics_force(),
        e.scene.item(id).unwrap().physics_force()
    );
    let body = back.item(b).unwrap().physics_body().unwrap();
    assert_eq!(body.goal, Some(goal));
    assert_eq!(body.goal_stiffness, 40.0);
    assert!(body.goal_turn);
}

/// A wind along +X (the force turned a quarter about Z) blows a floating
/// box along; switched off it doesn't; a sphere falloff that misses the
/// box leaves it alone, and scaling the force item grows the sphere.
#[test]
fn a_wind_blows_a_box_until_switched_off_or_out_of_reach() {
    let run = |setup: &dyn Fn(&mut Editor, u64)| {
        let (mut e, b) = floating(dvec3(0., 2., 0.));
        ok(
            &mut e,
            "operandi.physics.force.add type:wind position:[0,2,0]",
        );
        let id = forces(&e)[0];
        e.scene.item_mut(id).unwrap().transform.rotation =
            dvec3(0., 0., -std::f64::consts::FRAC_PI_2);
        ok(&mut e, "operandi.physics.force.set attr:speed value:4");
        setup(&mut e, id);
        ok(&mut e, "operandi.physics.simulate frame:24");
        go_to(&mut e, 24);
        position(&e, b).x
    };
    let blown = run(&|_, _| {});
    assert!(blown > 0.5, "blown along +X: {blown}");
    let off = run(&|e, _| ok(e, "operandi.physics.force.set attr:enable value:off"));
    assert!(off.abs() < 1e-6, "{off}");
    let far = |e: &mut Editor, id: u64| {
        e.scene.item_mut(id).unwrap().transform.translation = dvec3(10., 2., 0.);
        ok(e, "operandi.physics.force.set attr:falloff value:sphere");
    };
    let missed = run(&far);
    assert!(missed.abs() < 1e-6, "{missed}");
    let grown = run(&|e: &mut Editor, id: u64| {
        far(e, id);
        e.scene.item_mut(id).unwrap().transform.scale = DVec3::splat(20.);
    });
    assert!(grown > 0.1, "reached by the scaled falloff: {grown}");
}

/// A body with a goal is pulled to the goal locator and held there, under
/// gravity.
#[test]
fn a_goal_pulls_a_body_to_its_locator() {
    let mut e = Editor::default();
    let b = add_box(&mut e, "Box", dvec3(0., 2., 0.), DVec3::splat(0.5));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    let goal = e.scene.add_locator().unwrap();
    e.scene.item_mut(goal).unwrap().transform.translation = dvec3(3., 1., 0.);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goal value:{goal}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goalStrength value:400"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goalDamping value:40"),
    );
    ok(&mut e, "operandi.physics.simulate frame:72");
    go_to(&mut e, 72);
    let p = position(&e, b);
    assert!(p.distance(dvec3(3., 1., 0.)) < 0.05, "at its goal: {p}");
    // A goal on itself is a problem, not a crash.
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:goal value:{b}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:1");
    let q = answer(&mut e, "operandi.physics.query");
    let problems = q["solvers"][0]["cache"]["problems"].to_string();
    assert!(problems.contains("own goal"), "{q}");
}

/// A box dropped on a collider lands once: one impact event, on the frame
/// it lands, naming both items.
#[test]
fn a_landing_is_one_impact_event() {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.5, 0.), dvec3(10., 1., 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let b = add_box(&mut e, "Box", dvec3(0., 1.25, 0.), DVec3::splat(0.5));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    ok(&mut e, "operandi.physics.simulate frame:36");
    let events = answer(&mut e, "operandi.physics.events");
    let list = events["events"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{events}");
    let ev = &list[0];
    assert_eq!(ev["type"], "impact");
    let mut items: Vec<u64> = serde_json::from_value(ev["items"].clone()).unwrap();
    items.sort_unstable();
    assert_eq!(items, vec![floor.min(b), floor.max(b)]);
    // Falling 1 m takes about 0.45 s: frame 11 or 12 at 24 fps.
    let frame = ev["frame"].as_i64().unwrap();
    assert!((10..=14).contains(&frame), "{frame}");
    let soft = answer(&mut e, "operandi.physics.events minImpulse:1e9");
    assert!(soft["events"].as_array().unwrap().is_empty());
    assert!(err(&mut e, "operandi.physics.events minImpulse:-1").contains("minImpulse"));
}

/// Scale by Value (PHYS-Q42): set, checked, listed, saved as native
/// version 190 (older files refuse it), and a body, which has no values,
/// isn't pushed by such a force.
#[test]
fn scale_by_value_is_set_saved_and_leaves_bodies_alone() {
    let (mut e, b) = floating(dvec3(0., 2., 0.));
    ok(
        &mut e,
        "operandi.physics.force.add type:directional position:[0,2,0]",
    );
    let id = forces(&e)[0];
    ok(
        &mut e,
        "operandi.physics.force.set attr:byValue value:windy",
    );
    let says = err(
        &mut e,
        "operandi.physics.force.set attr:byValue value:\"a b\"",
    );
    assert!(says.contains("Scale by Value"), "{says}");
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["forces"][0]["byValue"], "windy");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 190);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().physics_force(),
        e.scene.item(id).unwrap().physics_force()
    );
    doc["version"] = 189.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("190"));
    let start = position(&e, b);
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    assert!((position(&e, b) - start).length() < 1e-6, "not pushed");
    ok(&mut e, "operandi.physics.force.set attr:byValue value:none");
    assert_eq!(
        e.scene.item(id).unwrap().physics_force().unwrap().by_value,
        None
    );
}
