//! Opt-in timing baseline (QA plan, provisional): the same work every run,
//! timed several times, so runs on one machine can be compared over time.
//! Covers saving, opening, undo/redo, a few whole-mesh geometry commands
//! and evaluating an animated, rigged scene.
//!
//! `cargo test --release --locked -p operandi-app perf_baseline -- --ignored --nocapture`
//!
//! Each line it prints starts with `PERF` and is one JSON object (name,
//! median, fastest and slowest milliseconds, how many runs), so a scheduled
//! run can keep the numbers and draw a trend. The median of
//! [`REPEATS`] runs is the number to compare; the spread says how noisy
//! the machine was. Nothing here asserts a time: a timing limit in the
//! ordinary test run fails on a busy machine, not on a slow change.
use crate::command_contract_tests::{Setup, commands};
use crate::*;
use operandi_core::persistence;
use std::time::Instant;

/// Runs per measurement; the median is reported.
const REPEATS: usize = 7;
/// Grid side for the big mesh: 200 x 200 quads, 40,000 polygons, about
/// the size of a detailed prop.
const GRID: u32 = 200;
/// Frames evaluated for the animated scene.
const FRAMES: usize = 24;

/// Whole-mesh geometry commands, by registry name; each runs on the grid
/// with every polygon selected and is undone before the next run.
const GEOMETRY: &[&str] = &["poly.bevel", "poly.extrude", "poly.subdivide", "poly.triple"];

/// Times `run` [`REPEATS`] times (after `setup` each time, untimed) and
/// prints its `PERF` line.
fn measure<S>(name: &str, mut setup: impl FnMut() -> S, mut run: impl FnMut(S)) {
    let mut ms: Vec<f64> = (0..REPEATS)
        .map(|_| {
            let state = setup();
            let t = Instant::now();
            run(state);
            t.elapsed().as_secs_f64() * 1000.
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "PERF {{\"name\":\"{name}\",\"median_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3},\"runs\":{REPEATS}}}",
        ms[REPEATS / 2],
        ms[0],
        ms[REPEATS - 1]
    );
}

/// The app with a `GRID` x `GRID` quad grid as its only mesh, every
/// polygon selected.
fn grid_app() -> Operandi {
    let mut a = Setup::Nothing.app();
    let n = GRID;
    let points: Vec<[f64; 3]> = (0..=n)
        .flat_map(|j| (0..=n).map(move |i| [i as f64 * 0.01, j as f64 * 0.01, 0.]))
        .collect();
    let polygons: Vec<Vec<u32>> = (0..n)
        .flat_map(|j| {
            (0..n).map(move |i| {
                let a = j * (n + 1) + i;
                vec![a, a + 1, a + n + 2, a + n + 1]
            })
        })
        .collect();
    a.editor
        .set_mesh_data(None, points, Some(polygons))
        .expect("the grid is a valid mesh");
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = (0..n * n).collect::<Vec<u32>>().into();
    a
}

/// Saving and opening the grid scene.
fn persistence_costs() {
    let a = grid_app();
    measure("save 40k-polygon scene", || (), |()| {
        persistence::encode(&a.editor.scene).expect("saves");
    });
    let bytes = persistence::encode(&a.editor.scene).expect("saves");
    measure("open 40k-polygon scene", || (), |()| {
        persistence::decode(&bytes).expect("opens");
    });
}

/// Each geometry command on the whole grid, then its undo and redo.
fn geometry_costs() {
    let lines: Vec<(&str, String)> = commands()
        .into_iter()
        .filter(|(name, _)| GEOMETRY.contains(name))
        .collect();
    for (name, line) in lines {
        measure(&format!("{name} on 40k polygons"), grid_app, |mut a| {
            a.execute(&line);
        });
        let ran = || {
            let mut a = grid_app();
            a.execute(&line);
            a
        };
        measure(&format!("undo {name}"), ran, |mut a| a.execute("Undo"));
        let undone = || {
            let mut a = ran();
            a.execute("Undo");
            a
        };
        measure(&format!("redo {name}"), undone, |mut a| a.execute("Redo"));
    }
}

/// A character rig and a keyed item, evaluated at every frame of a second.
fn evaluation_costs() {
    let mut a = Setup::Polygons.app();
    for line in [
        "operandi.acs.rigAdd height:1.8",
        "operandi.key.add channel:1:pos.Y frame:0 value:0",
        "operandi.key.add channel:1:pos.Y frame:24 value:1",
    ] {
        a.execute(line);
    }
    measure(
        &format!("evaluate rigged scene, {FRAMES} frames"),
        || (),
        |()| {
            for f in 0..FRAMES {
                let t = operandi_core::time_tick::Tick::from_seconds(f as f64 / FRAMES as f64);
                let posed = operandi_core::animation::evaluate_at(&a.editor.scene, t);
                std::hint::black_box(&posed);
            }
        },
    );
    measure("evaluate rigged scene for display", || (), |()| {
        let shown = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
        std::hint::black_box(&shown);
    });
}

#[test]
#[ignore = "opt-in timing baseline: cargo test --release --locked -p operandi-app perf_baseline -- --ignored --nocapture"]
fn perf_baseline() {
    persistence_costs();
    geometry_costs();
    evaluation_costs();
}
