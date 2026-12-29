//! Constraints that follow other constraints, core side: `attr:follow`
//! and `attr:followRatio` (checked, undone, queried, a channel), a rope
//! over a pulley simulated through the scene adapter, a lost lead
//! reported, and saving with its native version.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;
use serde_json::{Value, json};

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

fn query(e: &mut Editor) -> Value {
    let answer = command_line::run_line(e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn add_box(e: &mut Editor, at: DVec3, density: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Load".into();
    item.mesh = cube_geometry(DVec3::ZERO, dvec3(0.2, 0.2, 0.2))
        .unwrap()
        .into();
    item.transform.translation = at;
    let id = item.id;
    ok(e, &format!("operandi.physics.makeDynamic item:{id}"));
    ok(
        e,
        &format!("operandi.physics.set item:{id} attr:density value:{density}"),
    );
    id
}

/// A vertical slider holding `body` to the world.
fn vertical_slider(e: &mut Editor, body: u64) -> u64 {
    e.scene.select_item(None);
    e.scene.toggle_item(body);
    ok(e, "operandi.physics.constraint.add type:slider");
    let id = e.scene.physics_constraints().map(|i| i.id).max().unwrap();
    // The slide runs along the item's X: turn it to point up.
    e.scene.item_mut(id).unwrap().transform.rotation = dvec3(0., 0., std::f64::consts::FRAC_PI_2);
    id
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn height(e: &Editor, id: u64) -> f64 {
    e.scene.world_matrix(id).unwrap().w_axis.y
}

/// Two loads, the first twice as heavy, on vertical slides; the second
/// slide follows the first by −1: a rope over a pulley.
fn pulley(e: &mut Editor) -> (u64, u64, u64, u64) {
    let heavy = add_box(e, dvec3(0., 3., 0.), 2000.);
    let light = add_box(e, dvec3(2., 3., 0.), 1000.);
    let a = vertical_slider(e, heavy);
    let b = vertical_slider(e, light);
    ok(
        e,
        &format!("operandi.physics.constraint.set item:{b} attr:follow value:{a}"),
    );
    (heavy, light, a, b)
}

#[test]
fn follow_is_checked_undone_and_queried() {
    let mut e = Editor::default();
    let (heavy, _, a, b) = pulley(&mut e);
    let c = e.scene.item(b).unwrap().physics_constraint().unwrap();
    assert_eq!((c.follow, c.follow_ratio), (Some(a), -1.0));
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.set item:{b} attr:follow value:{heavy}")
        )
        .contains("isn't a Dynamics Constraint")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.set item:{b} attr:follow value:{b}")
        )
        .contains("itself")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.set item:{b} attr:followRatio value:0")
        )
        .contains("can't be 0")
    );
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{b} attr:followRatio value:-2"),
    );
    let q = query(&mut e);
    let row = q["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["item"] == b)
        .unwrap()
        .clone();
    assert_eq!(
        (row["follow"].clone(), row["followRatio"].clone()),
        (json!(a), json!(-2.0))
    );
    ok(
        &mut e,
        &format!("item.channel item:{b} name:constraintFollowRatio value:-3"),
    );
    assert_eq!(
        e.scene
            .item(b)
            .unwrap()
            .physics_constraint()
            .unwrap()
            .follow_ratio,
        -3.0
    );
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene
            .item(b)
            .unwrap()
            .physics_constraint()
            .unwrap()
            .follow_ratio,
        -1.0
    );
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{b} attr:follow value:none"),
    );
    assert_eq!(
        e.scene
            .item(b)
            .unwrap()
            .physics_constraint()
            .unwrap()
            .follow,
        None
    );
}

#[test]
fn a_rope_over_a_pulley_lets_the_heavier_load_sink() {
    let mut e = Editor::default();
    let (heavy, light, _, _) = pulley(&mut e);
    ok(&mut e, "operandi.physics.simulate frame:25");
    go_to(&mut e, 25);
    // One second: the heavy load sinks g/3 / 2 ≈ 1.64 m, the light one
    // rises as far.
    let sank = 3.0 - height(&e, heavy);
    let rose = height(&e, light) - 3.0;
    assert!((sank - 1.635).abs() < 0.2, "sank {sank}");
    assert!((sank - rose).abs() < 0.05, "rose {rose}");
}

#[test]
fn a_lead_that_cant_be_followed_is_reported() {
    let mut e = Editor::default();
    let (heavy, _, a, b) = pulley(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{a} attr:type value:ball"),
    );
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = format!("{:?}", e.physics_problems(solver));
    assert!(problems.contains("can't follow"), "{problems}");
    let _ = (heavy, b);
}

#[test]
fn follow_saves_with_its_version_and_reopens() {
    let mut e = Editor::default();
    let (_, _, a, b) = pulley(&mut e);
    let version = operandi_core::scene_features::version_of("constraint_follow").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(b).unwrap().physics_constraint().unwrap().follow,
        Some(a)
    );
    let mut old = doc.clone();
    old["version"] = json!(version - 1);
    let refused = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(
        refused.to_string().contains(&version.to_string()),
        "{refused}"
    );
}
