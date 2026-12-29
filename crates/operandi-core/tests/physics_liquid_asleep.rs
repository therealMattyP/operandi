//! A liquid's Start Asleep (#2519): `operandi.physics.continuum.set
//! attr:asleep` gives every particle `sleep` 1, so a block of liquid
//! stands in the air until a moving body touches it; then all of it
//! falls. One undo step, and off takes the value away.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// A 0.4 m block of liquid at 1 m, asleep or not, and when `hammer` a box
/// dropped onto it from 2 m. The lowest particle's height at `frame`.
fn lowest_at(asleep: bool, hammer: bool, frame: i64) -> f64 {
    let mut e = Editor::default();
    let block = add_box(&mut e, dvec3(0., 1., 0.), 0.4);
    for line in [
        format!("operandi.physics.continuum.make item:{block} type:liquid"),
        format!(
            "operandi.physics.continuum.set item:{block} attr:domain value:[-0.6,0,-0.6,0.6,2.4,0.6]"
        ),
        format!("operandi.physics.continuum.set item:{block} attr:resolution value:0.05"),
        format!("operandi.physics.continuum.set item:{block} attr:asleep value:{asleep}"),
    ] {
        ok(&mut e, &line);
    }
    if hammer {
        let h = add_box(&mut e, dvec3(0., 2., 0.), 0.2);
        ok(&mut e, &format!("operandi.physics.makeDynamic item:{h}"));
    }
    ok(&mut e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.scene.particle_points.get(block).expect("simulated");
    (shown.data.positions.iter())
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn an_asleep_liquid_waits_in_the_air_until_hit() {
    // The block's bottom is at 0.8 m.
    let still = lowest_at(true, false, 24);
    assert!((still - 0.8).abs() < 0.05, "it stays put: {still}");
    let awake = lowest_at(false, false, 24);
    assert!(awake < 0.5, "awake it falls: {awake}");
    let hit = lowest_at(true, true, 24);
    assert!(hit < 0.7, "the box wakes it and it falls: {hit}");
}

#[test]
fn start_asleep_is_the_sleep_value_and_one_undo_step() {
    let mut e = Editor::default();
    let block = add_box(&mut e, DVec3::ZERO, 0.4);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{block} type:liquid"),
    );
    let sleep = |e: &Editor| {
        let c = e.scene.item(block).unwrap().continuum().unwrap();
        c.values.get("sleep").copied()
    };
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:asleep value:on"),
    );
    assert_eq!(sleep(&e), Some(1.0));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:asleep value:off"),
    );
    assert_eq!(sleep(&e), None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(sleep(&e), Some(1.0));
}
