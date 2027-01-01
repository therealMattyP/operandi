//! World items (physics_world.rs) with the test kind "test_drip"
//! (`operandi-physics` test_worlds.rs: the item's points fall `drop` a
//! frame, and each linked item gets a "wet" weight of the frame number):
//! add, set and undo, refusals, save and reopen, and with the simulation,
//! the item's points, a linked body's weight map, the kind's extra and
//! the cache file.
use glam::{DVec3, dvec3};
use serde_json::{Value, json};

use operandi_physics as op;

use crate::evaluate::Purpose;
use crate::physics::physics_world_kinds::TEST_KIND;
use crate::*;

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

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A 0.4 m cube mesh item centred at `at`.
fn add_block(e: &mut Editor, name: &str, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// A floor collider, and a drip at 2 m reading it.
fn drip() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let floor = add_block(&mut e, "Floor", DVec3::ZERO);
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.world.add kind:{TEST_KIND} links:{floor}"),
    );
    let w = e.scene.world_items().next().unwrap().id;
    let item = e.scene.item_mut(w).unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 2., 0.);
    (e, floor, w)
}

fn settings(e: &Editor, id: u64) -> Value {
    e.scene
        .item(id)
        .unwrap()
        .world_item()
        .unwrap()
        .settings
        .clone()
}

#[test]
fn add_set_and_undo_are_one_step_each() {
    let (mut e, floor, w) = drip();
    let item = e.scene.item(w).unwrap();
    assert_eq!(item.name, "Test Drip");
    let world = item.world_item().unwrap();
    assert_eq!(
        (world.kind.as_str(), &world.links[..]),
        (TEST_KIND, &[floor][..])
    );
    assert_eq!(world.settings, json!({ "drop": 0.1 }));
    ok(
        &mut e,
        &format!("operandi.physics.world.set item:{w} attr:drop value:0.25"),
    );
    assert_eq!(settings(&e, w), json!({ "drop": 0.25 }));
    ok(
        &mut e,
        &format!("operandi.physics.world.set item:{w} attr:enable value:false"),
    );
    assert!(!e.scene.item(w).unwrap().world_item().unwrap().enabled);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(w).unwrap().world_item().unwrap().enabled);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, w), json!({ "drop": 0.1 }));
    // null takes the kind's default again.
    ok(
        &mut e,
        &format!("operandi.physics.world.set item:{w} attr:drop value:null"),
    );
    assert_eq!(settings(&e, w), json!({}));
    // An object typed on the line: the tokenizer takes its braces off.
    ok(
        &mut e,
        &format!(r#"operandi.physics.world.set item:{w} attr:sides value:{{"maxX":true}}"#),
    );
    assert_eq!(settings(&e, w), json!({ "sides": { "maxX": true } }));
    let query: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(query["worlds"][0]["kind"], TEST_KIND);
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let (mut e, floor, w) = drip();
    let before = e.scene.clone();
    assert!(err(&mut e, "operandi.physics.world.add kind:no_such").contains("no_such"));
    assert!(
        err(
            &mut e,
            "operandi.physics.world.add kind:test_drip links:999"
        )
        .contains("999")
    );
    let set = format!("operandi.physics.world.set item:{floor} attr:drop value:1");
    assert!(err(&mut e, &set).contains("World"));
    let solver = format!("operandi.physics.world.set item:{w} attr:solver value:{floor}");
    assert!(err(&mut e, &solver).contains("Dynamics Solver"));
    assert_eq!(e.scene, before);
}

#[test]
fn a_world_item_saves_and_reopens_with_its_feature_s_version() {
    let (e, _, w) = drip();
    let version = scene_features::version_of("world_items").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(w).unwrap().world_item(),
        e.scene.item(w).unwrap().world_item()
    );
    doc["version"] = (version - 1).into();
    let old = serde_json::to_vec(&doc).unwrap();
    assert!(
        persistence::decode(&old)
            .unwrap_err()
            .contains(&version.to_string())
    );
}

#[test]
fn a_world_that_simulates_nothing_says_why() {
    let mut e = Editor::default();
    ok(
        &mut e,
        &format!("operandi.physics.world.add kind:{TEST_KIND} links:[]"),
    );
    let w = e.scene.world_items().next().unwrap().id;
    assert!(
        e.scene
            .world_problem(w)
            .unwrap()
            .contains("Dynamics Solver")
    );
    e.scene.item_mut(w).unwrap().world_item_mut().unwrap().kind = "gone".into();
    assert!(e.scene.world_problem(w).unwrap().contains("gone"));
}

const LAST: i64 = 5;

#[test]
fn a_simulated_world_shows_its_points_and_wets_its_links() {
    let (mut e, floor, w) = drip();
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    go_to(&mut e, LAST);
    // The item's points, world space, 0.1 m down each frame.
    let data = &e.scene.particle_points.get(w).expect("simulated").data;
    assert_eq!(data.len(), 8);
    let low = data.positions.iter().fold(f64::MAX, |a, p| a.min(p.y));
    let low_at = |f: i64| {
        let frame = e.physics_world_frame(w, f).unwrap();
        let p = frame.points.unwrap().positions;
        p.iter().fold(f32::MAX, |a, p| a.min(p[1])) as f64
    };
    assert!((low - low_at(LAST)).abs() < 1e-6, "{low}");
    assert!((low_at(LAST - 1) - low_at(LAST) - 0.1).abs() < 1e-5);
    assert!(low < 1.8 - 0.3, "{low}");
    // The floor shows the "wet" weight of this frame on its own points.
    let shown = e.evaluated(Purpose::Final);
    let mesh = &shown.item(floor).unwrap().mesh;
    assert_eq!(mesh.vertices.len(), 8);
    let wet = &mesh.attributes.point_weights["wet"];
    assert_eq!(wet.len(), 8);
    assert!(wet.values().all(|&v| v == LAST as f64));
    // The kind's extra hook gave the solver the item's name.
    let state = e.physics_world_frame(w, LAST).unwrap();
    assert_eq!(
        String::from_utf8(state.state).unwrap(),
        r#"{"name":"Test Drip"}"#
    );
}

#[test]
fn a_world_reopens_with_the_scene_s_cache() {
    let (mut e, _, w) = drip();
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    go_to(&mut e, LAST);
    let points = e
        .scene
        .particle_points
        .get(w)
        .unwrap()
        .data
        .positions
        .clone();
    let dir = std::env::temp_dir().join(format!("operandi-world-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drip.opscene");
    persistence::save(&path, &e.scene).unwrap();
    e.physics_save_cache(&path).unwrap();
    let mut opened = Editor {
        scene: persistence::load(&path).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&path);
    go_to(&mut opened, LAST);
    assert_eq!(
        opened.scene.particle_points.get(w).unwrap().data.positions,
        points
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_link_carries_its_body_and_its_place() {
    let (mut e, floor, w) = drip();
    let marker = add_block(&mut e, "Marker", dvec3(3., 0., 0.));
    ok(
        &mut e,
        &format!("operandi.physics.world.set item:{w} attr:links value:[{floor},{marker}]"),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let setup = crate::physics_adapter::build_setup(&e.scene, solver)
        .unwrap()
        .unwrap();
    let desc = &setup.setup.worlds[0];
    let item: op::solver_world::ItemDesc<Value> = desc.read().unwrap();
    assert_eq!(item.links[0].body, Some(op::BodyId(floor)));
    assert_eq!(item.links[1].body, None);
    assert_eq!(item.links[1].pose_at(7).unwrap().position, [3.0, 0.0, 0.0]);
    assert_eq!(item.mesh.unwrap().positions.len(), 8);
    assert_eq!(item.item.bounds[0][1], 1.8);
}

#[test]
fn a_link_carries_its_uvs_when_every_face_has_them() {
    let (mut e, floor, w) = drip();
    let uvs = |e: &Editor| {
        let solver = e.scene.dynamics_solvers().next().unwrap().id;
        let setup = crate::physics_adapter::build_setup(&e.scene, solver)
            .unwrap()
            .unwrap();
        let item: op::solver_world::ItemDesc<Value> = setup.setup.worlds[0].read().unwrap();
        let mesh = item.links[0].mesh.clone().unwrap();
        (mesh.triangles.len(), mesh.uvs)
    };
    assert!(uvs(&e).1.is_empty(), "the cube has none");
    let _ = w;
    let mesh = &mut e.scene.item_mut(floor).unwrap().mesh;
    let mut faces = (*mesh.faces).clone();
    for f in &mut faces {
        f.uv = Some(
            (0..f.vertices.len())
                .map(|k| glam::dvec2(k as f64 * 0.25, 0.5))
                .collect(),
        );
    }
    mesh.faces = faces.into();
    let (triangles, uvs) = uvs(&e);
    assert_eq!(uvs.len(), triangles * 3, "one per corner");
    // A quad's two triangles: corners 0, 1, 2 and 0, 2, 3.
    assert_eq!(
        &uvs[..6],
        &[
            [0.0, 0.5],
            [0.25, 0.5],
            [0.5, 0.5],
            [0.0, 0.5],
            [0.5, 0.5],
            [0.75, 0.5]
        ]
    );
}
