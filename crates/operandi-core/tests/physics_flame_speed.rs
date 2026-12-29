//! A Smoke Domain's Flame Speed (PHYS-Q66): metres a second the flame moves
//! on through fuel beside it. The setting is one undo step, a channel and a
//! command attr, refused out of range, it reaches the solver, and it saves
//! as its own native version (`scene-features/flame_speed.feature`).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_smoke::MAX_FLAME_SPEED;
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

/// A fire source box at y = 0.4 in a 1.275 m domain with 0.085 m voxels
/// (not the sizes of the other fire tests: the same setup in a test running
/// beside them would share their folder of shown frames); returns the
/// domain.
fn fire(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.4, 0.);
    let source = item.id;
    ok(
        e,
        &format!("operandi.physics.smoke.source item:{source} type:fire"),
    );
    let d = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.085", "size value:[1.275,1.275,1.275]"] {
        ok(
            e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    d
}

fn speed(e: &Editor, d: u64) -> f64 {
    e.scene.item(d).unwrap().smoke_domain().unwrap().flame_speed
}

#[test]
fn flame_speed_is_one_undo_step_a_channel_and_refused_out_of_range() {
    let mut e = Editor::default();
    let d = fire(&mut e);
    assert_eq!(speed(&e, d), 0.0, "a new fire catches only from the air");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:flameSpeed value:0.4"),
    );
    assert_eq!(speed(&e, d), 0.4);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(speed(&e, d), 0.0);
    let too_fast = MAX_FLAME_SPEED * 2.0;
    for bad in ["-1".to_string(), too_fast.to_string(), "nan".to_string()] {
        err(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:flameSpeed value:{bad}"),
        );
    }
    assert_eq!(speed(&e, d), 0.0);
    ok(
        &mut e,
        &format!("item.channel item:{d} name:smokeFlameSpeed value:1.5"),
    );
    assert_eq!(speed(&e, d), 1.5);
}

/// The bytes of frame `to`'s VDB file, simulated with `flame_speed`.
fn frame_bytes(flame_speed: &str, to: i64) -> Vec<u8> {
    let mut e = Editor::default();
    let d = fire(&mut e);
    if flame_speed != "0" {
        let set =
            format!("operandi.physics.smoke.set item:{d} attr:flameSpeed value:{flame_speed}");
        ok(&mut e, &set);
    }
    ok(&mut e, &format!("operandi.physics.simulate frame:{to}"));
    let t = e.scene.time.rate.tick_of(to);
    e.set_current_time(t, false).unwrap();
    let file = e.scene.smoke_files.get(d).expect("simulated").clone();
    std::fs::read(file).unwrap()
}

/// The setting reaches the solver. (How the flame moves on through fuel is
/// tested in the physics crate, `flame_speed_tests.rs`.)
#[test]
fn a_flame_speed_reaches_the_solver() {
    assert_ne!(frame_bytes("0", 6), frame_bytes("2", 6));
}

#[test]
fn flame_speed_saves_as_its_version_and_older_files_refuse_it() {
    let version = scene_features::version_of("flame_speed").expect("a feature");
    let mut e = Editor::default();
    let d = fire(&mut e);
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < u64::from(version));
    assert!(!plain.to_string().contains("flameSpeed"), "0 isn't written");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:flameSpeed value:0.4"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(d).unwrap().smoke_domain(),
        e.scene.item(d).unwrap().smoke_domain()
    );
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    let refused = persistence::decode(&older).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
}
