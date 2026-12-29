//! Sand lands on the ground (issue: grains stopped well above a ground
//! plane). A flat one-polygon collider has no inside the grid can see, and
//! the automatic domain's floor sat a margin below the mesh, above a lower
//! ground; both left the material resting on air.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A flat 6 × 6 m one-polygon ground at height `y`, made a collider.
fn add_ground(e: &mut Editor, y: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Ground".into();
    let vertices = vec![
        dvec3(-3., 0., -3.),
        dvec3(-3., 0., 3.),
        dvec3(3., 0., 3.),
        dvec3(3., 0., -3.),
    ];
    let faces = vec![Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }];
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = dvec3(0., y, 0.);
    let id = item.id;
    ok(e, &format!("operandi.physics.makeCollider item:{id}"));
    id
}

/// A 0.4 m sand cube centred at height `y`, run to frame `frames`, in a
/// box or (`grow`) without one; the lowest grain's height then.
fn lowest_grain(ground: f64, y: f64, frames: i64, grow: bool) -> f64 {
    let mut e = Editor::default();
    add_ground(&mut e, ground);
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., y, 0.);
    let block = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{block} type:sand"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:grow value:{grow}"),
    );
    // Coarse: of finer sand this fast, a few grains in a hundred pass
    // through a ground without any thickness.
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:resolution value:0.05"),
    );
    ok(&mut e, &format!("operandi.physics.simulate frame:{frames}"));
    let t = e.scene.time.rate.tick_of(frames);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let world = scene.world_matrix(block).unwrap();
    scene
        .item(block)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p).y)
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn sand_lands_on_a_flat_ground_inside_the_domain() {
    for grow in [true, false] {
        let low = lowest_grain(0.0, 0.5, 30, grow);
        assert!(low > -0.02 && low < 0.08, "on the ground: {low}");
    }
}

#[test]
fn sand_falls_to_a_ground_below_the_automatic_domain() {
    let low = lowest_grain(0.0, 2.0, 40, false);
    assert!(low > -0.02 && low < 0.08, "on the ground: {low}");
}

#[test]
fn growing_sand_falls_to_a_ground_far_below() {
    // 6 m down at 12 m/s at the end; its first box reached 1 m.
    let low = lowest_grain(-5.0, 1.2, 40, true);
    assert!(low > -5.05 && low < -4.9, "on the ground: {low}");
}

/// Water poured on a one-polygon ground, facing up or down, lies on it
/// (it fell through: the liquid's grid saw only bodies with an inside).
#[test]
fn water_lies_on_a_flat_ground() {
    for turn in [0.0, std::f64::consts::PI] {
        let mut e = Editor::default();
        let ground = add_ground(&mut e, 0.0);
        e.scene.item_mut(ground).unwrap().transform.rotation = dvec3(turn, 0., 0.);
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
            .unwrap()
            .into();
        item.transform.translation = dvec3(0., 0.5, 0.);
        let block = item.id;
        ok(
            &mut e,
            &format!("operandi.physics.continuum.make item:{block} type:liquid"),
        );
        ok(&mut e, "operandi.physics.simulate frame:30");
        let t = e.scene.time.rate.tick_of(30);
        e.set_current_time(t, false).unwrap();
        let scene = e.evaluated(Purpose::Final);
        let world = scene.world_matrix(block).unwrap();
        // Some of the splash runs off the ground's edges, 3 m out.
        let on: Vec<DVec3> = (scene.item(block).unwrap().mesh.vertices.iter())
            .map(|p| world.transform_point3(*p))
            .filter(|p| p.x.abs() < 2.9 && p.z.abs() < 2.9)
            .collect();
        let low = on.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let high = on.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        assert!(on.len() > 4000, "on the ground: {}", on.len());
        assert!(low > -0.001 && low < 0.02, "on the ground: {low}");
        assert!(high < 0.4, "it spread: {high}");
    }
}

/// How high a 0.3 m wooden box dropped on a block of sand lies after 40
/// frames.
fn box_on_sand(push: bool) -> f64 {
    let mut e = Editor::default();
    add_ground(&mut e, 0.0);
    let mut cube = |size: DVec3, y: f64| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
        item.transform.translation = dvec3(0., y, 0.);
        item.id
    };
    let sand = cube(dvec3(0.8, 0.4, 0.8), 0.2);
    let wood = cube(DVec3::splat(0.3), 0.65);
    for line in [
        format!("operandi.physics.continuum.make item:{sand} type:sand"),
        format!("operandi.physics.continuum.set item:{sand} attr:pushBodies value:{push}"),
        format!("operandi.physics.makeDynamic item:{wood}"),
        "operandi.physics.simulate frame:40".into(),
    ] {
        ok(&mut e, &line);
    }
    let t = e.scene.time.rate.tick_of(40);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    scene
        .world_matrix(wood)
        .unwrap()
        .transform_point3(DVec3::ZERO)
        .y
}

#[test]
fn a_box_lands_on_sand_that_pushes_bodies() {
    let on = box_on_sand(true);
    assert!((0.25..0.6).contains(&on), "held by the sand: {on}");
    let off = box_on_sand(false);
    assert!(off < 0.2, "through it to the ground: {off}");
}
