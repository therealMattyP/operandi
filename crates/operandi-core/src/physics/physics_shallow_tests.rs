//! The Shallow Water World item (physics_shallow.rs) as a user builds it
//! with commands: a new item's box and settings, still water that stays
//! still and shows its depth, a light block that floats and a heavy one
//! that sinks, and a linked item that pours.
use glam::{DVec3, dvec3};
use serde_json::{Value, json};

use crate::evaluate::Purpose;
use crate::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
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

/// A collider far outside the water (so the scene has a Dynamics Solver),
/// and a new Shallow Water item with `settings` set one by one.
fn pool(settings: &[(&str, Value)]) -> (Editor, u64) {
    let mut e = Editor::default();
    let wall = add_block(&mut e, "Wall", dvec3(10., 0., 0.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{wall}"),
    );
    ok(
        &mut e,
        "operandi.physics.world.add kind:shallow_water links:[]",
    );
    let w = e.scene.world_items().next().unwrap().id;
    for (attr, value) in settings {
        ok(
            &mut e,
            &format!("operandi.physics.world.set item:{w} attr:{attr} value:{value}"),
        );
    }
    (e, w)
}

fn link(e: &mut Editor, w: u64, items: &[u64]) {
    let list: Vec<String> = items.iter().map(u64::to_string).collect();
    let line = format!(
        "operandi.physics.world.set item:{w} attr:links value:[{}]",
        list.join(",")
    );
    ok(e, &line);
}

/// The water item's shown mesh at the current frame: its points and its
/// "depth" weight per point.
fn shown_depths(e: &mut Editor, w: u64) -> (Vec<DVec3>, Vec<f64>) {
    let shown = e.evaluated(Purpose::Final);
    let mesh = &shown.item(w).unwrap().mesh;
    let points: Vec<DVec3> = mesh.vertices.clone();
    let depth = mesh.attributes.point_weights["depth"]
        .values()
        .copied()
        .collect();
    (points, depth)
}

fn water_volume(e: &Editor, w: u64, frame: i64) -> f64 {
    let state = e.physics_world_frame(w, frame).unwrap();
    let grid = state.grids.iter().find(|g| g.is_water_surface()).unwrap();
    let cell = f64::from(grid.cell * grid.cell);
    let depth = grid
        .values
        .get(operandi_physics::solver_world::WATER_DEPTH)
        .unwrap();
    depth.iter().map(|&d| f64::from(d)).sum::<f64>() * cell
}

#[test]
fn a_new_shallow_water_item_is_a_box_with_the_solver_s_defaults() {
    let (e, w) = pool(&[]);
    let item = e.scene.item(w).unwrap();
    assert_eq!(item.name, "Shallow Water");
    let world = item.world_item().unwrap();
    assert_eq!(world.kind, "shallow_water");
    let cell = world.settings["cellSize"].as_f64().unwrap();
    assert!((cell - 0.05).abs() < 1e-6, "{cell}");
    let (low, high) = item.mesh.bounds().unwrap();
    assert_eq!((low, high), (dvec3(-1., 0., -1.), dvec3(1., 0.5, 1.)));
    assert_eq!(e.scene.world_problem(w), None);
}

const LAST: i64 = 24;

#[test]
fn still_water_stays_still_and_shows_its_depth() {
    let (mut e, w) = pool(&[("cellSize", json!(0.1)), ("fillHeight", json!(0.2))]);
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    go_to(&mut e, LAST);
    let (points, depth) = shown_depths(&mut e, w);
    assert_eq!(points.len(), 20 * 20);
    assert!(depth.iter().all(|d| (d - 0.2).abs() < 1e-3), "{depth:?}");
    assert!(points.iter().all(|p| (p.y - 0.2).abs() < 1e-3));
    assert!((water_volume(&e, w, LAST) - 0.8).abs() < 1e-3);
}

/// Where the block's centre is after `LAST` frames in 0.3 m of water
/// over a floor collider (the water's bed, and what stops a sinking
/// block), started half under.
fn block_height_after(density: f64) -> f64 {
    let (mut e, w) = pool(&[("cellSize", json!(0.05)), ("fillHeight", json!(0.3))]);
    let floor = add_block(&mut e, "Floor", dvec3(0., -0.2, 0.));
    e.scene.item_mut(floor).unwrap().mesh = cube_geometry(DVec3::ZERO, dvec3(2.4, 0.4, 2.4))
        .unwrap()
        .into();
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let block = add_block(&mut e, "Block", dvec3(0., 0.3, 0.));
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{block}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{block} attr:density value:{density}"),
    );
    link(&mut e, w, &[]);
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    go_to(&mut e, LAST);
    e.scene.world_matrix(block).unwrap().w_axis.y
}

#[test]
fn a_light_block_floats_and_a_heavy_one_sinks() {
    // Half as dense as water: 0.2 m of 0.4 m under, centre at 0.3 m.
    let light = block_height_after(500.0);
    assert!((light - 0.3).abs() < 0.06, "{light}");
    // Two and a half times as dense: rests on the floor, centre at 0.2 m.
    let heavy = block_height_after(2500.0);
    assert!((heavy - 0.2).abs() < 0.03, "{heavy}");
}

#[test]
fn a_linked_item_pours_its_rate() {
    let (mut e, w) = pool(&[
        ("cellSize", json!(0.1)),
        ("sourceRate", json!(2.0)),
        ("sourceRadius", json!(0.2)),
    ]);
    let tap = add_block(&mut e, "Tap", dvec3(0., 0.4, 0.));
    link(&mut e, w, &[tap]);
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    let seconds = LAST as f64 / e.scene.time.rate.as_f64();
    let poured = water_volume(&e, w, LAST);
    // 2 L/s over the run, give or take a frame.
    let want = 0.002 * seconds;
    assert!(
        (poured - want).abs() < 0.002 / 12.0 + 1e-4,
        "{poured} vs {want}"
    );
}
