//! An emitter's Burst with the automatic start: the solver's start frame
//! is never stepped, so the burst comes on the frame after it instead of
//! being lost.
#![cfg(feature = "physics")]
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// How many particles live at `frame`, simulating to it.
fn alive_at(e: &mut Editor, frame: i64) -> u64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let answer = command_line::run_line(e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    let q: Value = serde_json::from_str(&answer).unwrap();
    q["particles"][0]["particles"].as_u64().unwrap()
}

#[test]
fn a_burst_with_the_automatic_start_emits() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in ["rate value:0", "burst value:3", "lifetime value:0"] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    assert_eq!(alive_at(&mut e, 5), 3, "the burst comes");
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:start value:3"),
    );
    assert_eq!(alive_at(&mut e, 2), 0, "a later start waits");
    assert_eq!(alive_at(&mut e, 5), 3, "and bursts on its frame");
}
