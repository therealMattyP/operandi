//! A Simulate that runs on its worker, seen from the app (physics_ui.rs):
//! the one Play started stops with playback, the Simulate button's runs
//! on, a stop gives a slow frame up after `STOP_GRACE`, and Cancel and
//! Clear Cache are there while it runs. What the job itself does is in
//! operandi-core/tests/physics_job.rs.
use std::time::{Duration, Instant};

use crate::physics_ui::{RunningJob, STOP_GRACE};
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_items::BodyRole;
use operandi_core::physics_runtime::{FrameStatus, JobEnd, JobProgress};

const SIZE: Vec2 = vec2(1440., 900.);

/// A box 3 m up, a dynamic body, with its solver selected.
fn setup() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let body = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().transform.translation = DVec3::new(0., 3., 0.);
    a.run(Command::Physics(PhysicsCommand::Make {
        items: vec![body],
        role: BodyRole::Dynamic,
    }));
    let solver = a.editor.scene.dynamics_solvers().next().unwrap().id;
    a.editor.scene.select_item(Some(solver));
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx, solver)
}

/// Redraws until the worker has left, so no test leaves a thread behind.
fn wait_out(a: &mut Operandi, ctx: &Context) {
    for _ in 0..4000 {
        a.physics_tick(ctx);
        if physics_ui::running_job(ctx).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the simulation never ended");
}

fn simulated(a: &Operandi, solver: u64) -> usize {
    let bars = a.editor.physics_cache_bars();
    let bar = bars.iter().find(|b| b.solver == solver).unwrap();
    (bar.frames.iter().skip(1))
        .filter(|&&f| f == FrameStatus::Valid)
        .count()
}

fn text_shapes(shape: &egui::Shape, text: &mut Vec<(String, Pos2)>) {
    match shape {
        egui::Shape::Text(s) => {
            text.push((s.galley.text().to_owned(), s.pos + s.galley.size() * 0.5))
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| text_shapes(s, text)),
        _ => {}
    }
}

/// The solver's tab drawn alone, with `events`: its texts and where.
fn tab(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 2400.))),
        events,
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.dynamics_solver_tab(ui));
    });
    let mut text = vec![];
    for shape in &out.shapes {
        text_shapes(&shape.shape, &mut text);
    }
    text
}

fn place(texts: &[(String, Pos2)], label: &str) -> Option<Pos2> {
    texts.iter().find(|(t, _)| t == label).map(|(_, at)| *at)
}

/// Draws the tab, then clicks the button called `label`.
fn click(a: &mut Operandi, ctx: &Context, label: &str) {
    let texts = tab(a, ctx, vec![]);
    let at = place(&texts, label).unwrap_or_else(|| panic!("no {label} in {texts:?}"));
    tab(a, ctx, vec![Event::PointerMoved(at)]);
    tab(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    tab(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
}

/// Play over a frame that isn't simulated starts a Simulate; stopping
/// playback stops it, whatever the worker is at (#1739).
#[test]
fn the_simulation_play_started_stops_with_playback() {
    let (mut a, ctx, _) = setup();
    a.run_command_line("operandi.time.play");
    assert!(a.physics_hold_playback(&ctx, 5), "{}", a.status);
    let job = physics_ui::running_job(&ctx).expect("play starts a simulation");
    assert!(job.for_play && !job.stopping());
    a.run_command_line("operandi.time.play stop:true");
    a.physics_tick(&ctx);
    assert!(job.stopping());
    wait_out(&mut a, &ctx);
}

/// While playback goes on, its simulation does too.
#[test]
fn the_simulation_play_started_runs_while_it_plays() {
    let (mut a, ctx, _) = setup();
    a.run_command_line("operandi.time.play");
    assert!(a.physics_hold_playback(&ctx, 5), "{}", a.status);
    let job = physics_ui::running_job(&ctx).unwrap();
    a.physics_tick(&ctx);
    assert!(!job.stopping());
    a.run_command_line("operandi.time.play stop:true");
    wait_out(&mut a, &ctx);
}

/// The Simulate button's run doesn't follow playback: it goes on to the
/// last frame with the timeline standing still.
#[test]
fn the_simulate_buttons_run_goes_on_without_playback() {
    let (mut a, ctx, solver) = setup();
    click(&mut a, &ctx, "Simulate");
    let job = physics_ui::running_job(&ctx).expect("Simulate starts a simulation");
    assert!(!job.for_play);
    a.physics_tick(&ctx);
    assert!(!job.stopping());
    wait_out(&mut a, &ctx);
    assert_eq!(a.status, "Simulation done");
    let bars = a.editor.physics_cache_bars();
    let total = bars
        .iter()
        .find(|b| b.solver == solver)
        .unwrap()
        .frames
        .len()
        - 1;
    assert_eq!(simulated(&a, solver), total);
}

/// Told to stop, a job waits `STOP_GRACE` for the frame on its way and
/// then gives it up. One that was never told is never given up.
#[test]
fn a_stop_gives_a_slow_frame_up_after_the_grace() {
    let job = RunningJob::new(false, JobProgress::default());
    let long = Instant::now() + STOP_GRACE * 10;
    job.give_up_late(long);
    assert!(!job.giving_up(), "nothing told it to stop");
    let before = Instant::now();
    job.stop();
    assert!(job.stopping());
    job.give_up_late(before);
    assert!(!job.giving_up(), "within the grace");
    job.give_up_late(long);
    assert!(job.giving_up());
}

/// Play that goes on within the grace takes the stop back, and the frame
/// on its way is kept. Once the frame is given up the stop stands.
#[test]
fn play_that_goes_on_takes_the_stop_back() {
    let long = Instant::now() + STOP_GRACE * 10;
    let job = RunningJob::new(true, JobProgress::default());
    job.stop();
    job.carry_on();
    assert!(!job.stopping());
    job.give_up_late(long);
    assert!(!job.giving_up());
    job.stop();
    job.give_up_late(long);
    job.carry_on();
    assert!(job.stopping() && job.giving_up());
}

/// A run that Cancel stopped says so; one that Clear Cache ended says
/// nothing over what Clear Cache said. Either way the job is let go.
#[test]
fn a_run_says_how_it_ended() {
    let (mut a, ctx, _) = setup();
    for (end, says) in [
        (Ok(JobEnd::Finished), "Simulation done"),
        (
            Ok(JobEnd::Stopped),
            "Simulation stopped; the frames done are kept",
        ),
        (Ok(JobEnd::Ended), "as it was"),
        (Err("the solver failed".to_string()), "the solver failed"),
    ] {
        let job = RunningJob::new(false, JobProgress::default());
        job.finish(end);
        physics_ui::keep_job(&ctx, job);
        a.status = "as it was".into();
        a.physics_tick(&ctx);
        assert!(physics_ui::running_job(&ctx).is_none());
        assert_eq!(a.status, says);
    }
}

/// While a Simulate runs the tab has Cancel and Clear Cache in place of
/// Simulate; Cancel tells the job to stop and then reads as stopping.
#[test]
fn cancel_and_clear_cache_are_there_while_it_simulates() {
    let (mut a, ctx, _) = setup();
    let job = RunningJob::new(false, JobProgress { done: 3, total: 9 });
    physics_ui::keep_job(&ctx, job.clone());
    let texts = tab(&mut a, &ctx, vec![]);
    for label in ["Cancel", "Clear Cache"] {
        assert!(place(&texts, label).is_some(), "{label}: {texts:?}");
    }
    assert!(place(&texts, "Simulate").is_none());
    assert!(place(&texts, "Stopping…").is_none());
    click(&mut a, &ctx, "Cancel");
    assert!(job.stopping());
    let texts = tab(&mut a, &ctx, vec![]);
    assert!(place(&texts, "Stopping…").is_some(), "{texts:?}");
    job.finish(Ok(JobEnd::Stopped));
    a.physics_tick(&ctx);
}

/// Clear Cache under a running Simulate ends it: nothing is simulated
/// again behind the user's back (#1739).
#[test]
fn clear_cache_ends_the_simulation_that_runs() {
    let (mut a, ctx, solver) = setup();
    click(&mut a, &ctx, "Simulate");
    assert!(physics_ui::running_job(&ctx).is_some());
    click(&mut a, &ctx, "Clear Cache");
    wait_out(&mut a, &ctx);
    assert_eq!(simulated(&a, solver), 0, "{}", a.status);
}

/// In the window, a typed `operandi.physics.simulate` runs on the worker
/// like the Simulate button: the line returns at once, the window keeps
/// drawing, and the run ends with every frame simulated.
#[test]
fn a_typed_simulate_runs_on_the_worker() {
    let (mut a, ctx, solver) = setup();
    a.simulate_in_background = true;
    a.execute("operandi.physics.simulate frame:30");
    assert_eq!(
        simulated(&a, solver),
        0,
        "nothing ran on the window's thread"
    );
    a.physics_tick(&ctx);
    assert!(
        physics_ui::running_job(&ctx).is_some(),
        "the worker runs it"
    );
    wait_out(&mut a, &ctx);
    assert_eq!(simulated(&a, solver), 30);
    assert_eq!(a.status, "Simulation done");
}

/// Through the MCP bridge `command_run` of Simulate starts the worker
/// too, and answers once the run has ended.
#[test]
fn an_mcp_simulate_answers_when_the_worker_is_done() {
    use serde_json::{Value, json};
    let (mut a, ctx, solver) = setup();
    a.simulate_in_background = true;
    let cell = std::sync::Arc::new(std::sync::Mutex::new(None::<Value>));
    let out = cell.clone();
    let line = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call",
        "params": {"name": "command_run",
            "arguments": {"command": "operandi.physics.simulate", "args": {"frame": 20}}}})
    .to_string();
    a.mcp_queue(&line, Box::new(move |v| *out.lock().unwrap() = v));
    assert!(cell.lock().unwrap().is_none(), "answered later");
    for _ in 0..4000 {
        a.physics_tick(&ctx);
        a.serve_mcp(&ctx);
        if cell.lock().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let answer = cell.lock().unwrap().clone().expect("an answer");
    let text = answer.to_string();
    assert!(text.contains("Simulation done"), "{text}");
    assert_eq!(simulated(&a, solver), 20);
    wait_out(&mut a, &ctx);
}

#[test]
fn simulate_lines_are_told_apart() {
    use physics_ui::simulate_line;
    assert_eq!(simulate_line("operandi.physics.simulate"), Some(None));
    assert_eq!(
        simulate_line("operandi.physics.simulate frame:12"),
        Some(Some(12))
    );
    assert_eq!(simulate_line("operandi.physics.simulate frame:x"), None);
    assert_eq!(simulate_line("operandi.physics.clearCache"), None);
}
