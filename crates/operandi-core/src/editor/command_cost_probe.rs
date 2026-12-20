//! Opt-in timing of everyday commands on a 1M-quad mesh (streamline audit
//! step 3 baseline). Each step prints its time; speed PRs quote this table
//! before and after. Original analytic geometry only, never user scenes.
//!
//! `cargo test --release -p operandi-core --lib command_cost_probe -- --ignored --nocapture`
//! `OPERANDI_PROBE_N=300` changes the grid size; `OPERANDI_PROBE_ONLY=poly.flip`
//! runs only the steps whose name starts with it (selection steps always run).
use crate::{Command, Editor, Mode, SelectionOperation, Tool};
use glam::DVec3;
use std::time::Instant;

/// Default grid size: 1000 × 1000 = 1M quads.
const DEFAULT_N: u32 = 1000;
/// Polygons in the small selection the per-selection commands work on.
const SMALL: u32 = 100;
/// Preview frames in the Move drag.
const MOVE_FRAMES: u32 = 3;

struct Probe {
    only: Option<String>,
}

impl Probe {
    fn step(&self, e: &mut Editor, name: &str, f: impl FnOnce(&mut Editor)) {
        if self
            .only
            .as_deref()
            .is_some_and(|o| !name.starts_with("select") && !name.starts_with(o))
        {
            return;
        }
        let t = Instant::now();
        f(e);
        println!(
            "PROBE {name:<30} {:>9.1} ms",
            t.elapsed().as_secs_f64() * 1e3
        );
    }
}

fn line(e: &mut Editor, l: &str) {
    crate::command_line::run_line(e, l)
        .unwrap_or_else(|| panic!("{l}: not a command"))
        .unwrap_or_else(|err| panic!("{l}: {err}"));
}

fn pick(e: &mut Editor, faces: &[u32]) {
    *e.scene.selection.faces = faces.to_vec();
}

fn run(e: &mut Editor, c: Command) {
    e.dispatch(c).unwrap();
}

#[test]
#[ignore = "opt-in command cost baseline on a 1M-quad mesh (release)"]
fn command_cost_probe() {
    let n = std::env::var("OPERANDI_PROBE_N")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_N);
    let p = Probe {
        only: std::env::var("OPERANDI_PROBE_ONLY").ok(),
    };
    let mut e = Editor::default();
    run(&mut e, Command::NewMesh);
    e.scene.active_mut().unwrap().mesh = crate::sculpting::sculpt::speed_probe::wavy_grid(n).into();
    run(&mut e, Command::Mode(Mode::Polygon));
    // Scattered over ten rows near one edge of the grid.
    let small: Vec<u32> = (0..SMALL).map(|i| i * 7 + n * 10).collect();
    p.step(&mut e, "select 100 polygons", |e| pick(e, &small));
    p.step(&mut e, "poly.flip (100)", |e| line(e, "poly.flip"));
    p.step(&mut e, "undo", |e| run(e, Command::Undo));
    p.step(&mut e, "redo", |e| run(e, Command::Redo));
    p.step(&mut e, "hide.sel (100)", |e| line(e, "hide.sel"));
    p.step(&mut e, "unhide", |e| line(e, "unhide"));
    p.step(&mut e, "select 100 polygons", |e| pick(e, &small));
    p.step(&mut e, "delete (100)", |e| line(e, "delete"));
    p.step(&mut e, "undo", |e| run(e, Command::Undo));
    p.step(&mut e, "select 100 polygons", |e| pick(e, &small));
    p.step(&mut e, "Move 100 polygons (3 frames)", |e| {
        run(e, Command::Activate(Tool::Move));
        for k in 1..=MOVE_FRAMES {
            let mut params = e.session.live.as_ref().unwrap().params.clone();
            params.delta = DVec3::new(0., 0., 0.001 * k as f64);
            run(e, Command::Preview(params));
        }
        run(e, Command::Drop);
    });
    p.step(&mut e, "select all", |e| {
        run(e, Command::Selection(SelectionOperation::All))
    });
    p.step(&mut e, "poly.flip (all)", |e| line(e, "poly.flip"));
    p.step(&mut e, "undo", |e| run(e, Command::Undo));
    p.step(&mut e, "select none", |e| run(e, Command::ClearSelection));
}
