//! An Instancer's copies joined one to the next, core side: `attr:link`
//! (checked, queried, undone), a chain of linked copies keeping its
//! spacing as it drapes over a ridge while unlinked copies come apart, a
//! closed loop, the Link pattern joining nothing itself, and saving as
//! its native version.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::replicator::{self};
use operandi_core::scene::Transform;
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

const SPACING: f64 = 0.25;

/// A floor, a thin ridge 1 m up across the middle, and an Instancer
/// putting 0.2 m cubes on `places`, made Dynamic. Returns (editor,
/// solver, instancer).
fn scene_with(places: &[DVec3]) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.5, 0.), dvec3(40., 1., 40.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let ridge = add_box(&mut e, "Ridge", dvec3(0., 0.95, 0.), dvec3(0.3, 0.1, 2.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ridge}"),
    );
    let proto = add_box(&mut e, "Link", dvec3(50., 0., 0.), dvec3(0.2, 0.2, 0.2));
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = {
        let item = e.scene.active_mut().unwrap();
        item.name = "Points".into();
        let places: Vec<Transform> = (places.iter())
            .map(|&p| Transform {
                translation: p,
                ..Transform::default()
            })
            .collect();
        item.mesh = replicator::cloud(&places).into();
        item.id
    };
    let rep = e.scene.add_replicator().unwrap();
    {
        let r = e
            .scene
            .item_mut(rep)
            .unwrap()
            .replicator
            .as_deref_mut()
            .unwrap();
        r.point_source = cloud;
        r.prototype = proto;
    }
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, solver, rep)
}

/// A row of `n` places along X at y = 1.3, centred over the ridge.
fn row(n: usize) -> Vec<DVec3> {
    let first = -(n as f64 - 1.0) * SPACING / 2.0;
    (0..n)
        .map(|k| dvec3(first + k as f64 * SPACING, 1.3, 0.))
        .collect()
}

/// A Ball constraint made on the Instancer as the Link pattern.
fn link_with_ball(e: &mut Editor, rep: u64) -> u64 {
    e.scene.select_item(None);
    e.scene.toggle_item(rep);
    ok(e, "operandi.physics.constraint.add type:ball");
    let link = e.scene.physics_constraints().map(|i| i.id).max().unwrap();
    ok(
        e,
        &format!("operandi.physics.set item:{rep} attr:link value:{link}"),
    );
    link
}

fn places(e: &Editor, rep: u64) -> Vec<DVec3> {
    (replicator::copies(&e.scene, rep, false).iter())
        .map(|c| c.world.w_axis.truncate())
        .collect()
}

fn gaps(p: &[DVec3]) -> Vec<f64> {
    p.windows(2).map(|w| w[0].distance(w[1])).collect()
}

#[test]
fn link_is_checked_queried_and_undone() {
    let (mut e, _, rep) = scene_with(&row(4));
    let floor = e.scene.items.iter().find(|i| i.name == "Floor").unwrap().id;
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.set item:{rep} attr:link value:{floor}")
        )
        .contains("Dynamics Constraint")
    );
    let link = link_with_ball(&mut e, rep);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{rep} attr:linkClosed value:on"),
    );
    let answer = command_line::run_line(&mut e, "operandi.physics.query")
        .unwrap()
        .unwrap()
        .unwrap();
    let q: Value = serde_json::from_str(&answer).unwrap();
    let row = q["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["item"] == rep)
        .unwrap()
        .clone();
    assert_eq!(
        (row["link"].clone(), row["linkClosed"].clone()),
        (json!(link), json!(true))
    );
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.item(rep).unwrap().physics_body().unwrap().link,
        None
    );
}

#[test]
fn linked_copies_keep_their_spacing_as_they_drape() {
    let (mut e, solver, rep) = scene_with(&row(8));
    link_with_ball(&mut e, rep);
    ok(&mut e, "operandi.physics.simulate frame:48");
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
    go_to(&mut e, 48);
    let p = places(&e, rep);
    // A ball link holds its two copies by the point halfway between
    // them: they can fold together (closer) but never pull apart.
    for g in gaps(&p) {
        assert!(g < SPACING + 0.03, "a link stretched: {g}");
    }
    // The ends hang down either side of the ridge.
    assert!(p[0].y < 0.8 && p[7].y < 0.8, "ends: {} {}", p[0], p[7]);
    // Unlinked, the same copies fall apart.
    let (mut e, _, rep) = scene_with(&row(8));
    ok(&mut e, "operandi.physics.simulate frame:48");
    go_to(&mut e, 48);
    let apart = gaps(&places(&e, rep)).into_iter().fold(0.0, f64::max);
    assert!(
        apart > SPACING + 0.1,
        "unlinked copies stay together: {apart}"
    );
}

#[test]
fn a_closed_loop_joins_the_last_copy_to_the_first() {
    // Eight copies on a ring on the floor, closed: the ring keeps its
    // last gap as well.
    let ring: Vec<DVec3> = (0..8)
        .map(|k| {
            let a = k as f64 * std::f64::consts::TAU / 8.0;
            dvec3(3.0 + 0.33 * a.cos(), 0.1, 0.33 * a.sin())
        })
        .collect();
    let (mut e, solver, rep) = scene_with(&ring);
    link_with_ball(&mut e, rep);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{rep} attr:linkClosed value:on"),
    );
    ok(&mut e, "operandi.physics.simulate frame:24");
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
    go_to(&mut e, 24);
    let p = places(&e, rep);
    let start = ring[0].distance(ring[7]);
    assert!(
        (p[0].distance(p[7]) - start).abs() < 0.04,
        "{} against {start}",
        p[0].distance(p[7])
    );
}

#[test]
fn links_save_with_their_version_and_reopen() {
    let (mut e, _, rep) = scene_with(&row(3));
    let link = link_with_ball(&mut e, rep);
    let version = operandi_core::scene_features::version_of("replica_links").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(rep).unwrap().physics_body().unwrap().link,
        Some(link)
    );
    let mut old = doc.clone();
    old["version"] = json!(version - 1);
    let refused = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(
        refused.to_string().contains(&version.to_string()),
        "{refused}"
    );
}
