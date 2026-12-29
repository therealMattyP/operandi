//! A solver that panics while it steps (#2532): the run ends with an
//! error that says so, and the next Simulate runs. Before, the panic took
//! the worker thread down, the window kept "Simulating…" and refused
//! every later run until a restart.
use std::cell::Cell;

use glam::{DVec3, dvec3};

use crate::*;

thread_local! {
    /// The next step on this thread panics (headless Simulate steps on
    /// the thread that asked).
    static FAIL_NEXT: Cell<bool> = const { Cell::new(false) };
}

/// Called before each step: panics once when a test asked for it.
pub(super) fn fail_here() {
    if FAIL_NEXT.with(|f| f.replace(false)) {
        panic!("a test's failing step");
    }
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

#[test]
fn a_solver_that_panics_ends_the_run_and_the_next_one_runs() {
    let mut e = Editor::default();
    let ground = add_box(&mut e, dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(&mut e, "operandi.physics.solver.set attr:end value:10");
    ok(&mut e, "operandi.physics.simulate frame:4");

    FAIL_NEXT.with(|f| f.set(true));
    let failed = command_line::run_line(&mut e, "operandi.physics.simulate frame:10")
        .expect("headless")
        .expect_err("the failing step ends the run");
    assert!(failed.contains("stopped at frame 5"), "{failed}");
    assert!(failed.contains("a test's failing step"), "{failed}");

    ok(&mut e, "operandi.physics.simulate frame:10");
    let frames = &e.physics_cache_bars()[0].frames;
    assert!(
        frames
            .iter()
            .all(|f| *f == physics_runtime::FrameStatus::Valid),
        "every frame simulated after the failed run: {frames:?}"
    );
}
