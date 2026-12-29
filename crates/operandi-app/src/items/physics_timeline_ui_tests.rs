//! The simulation's buttons in the timeline (physics_timeline_ui.rs).
use crate::physics_ui::{self, RunningJob};
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_items::BodyRole;
use operandi_core::physics_runtime::{FrameStatus, JobEnd, JobProgress};

/// A dynamic box with nothing selected: no physics tab is in reach.
fn setup() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let body = a.editor.scene.active().unwrap().id;
    a.run(Command::Physics(PhysicsCommand::Make {
        items: vec![body],
        role: BodyRole::Dynamic,
    }));
    a.editor.scene.select_item(None);
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, vec2(400., 100.), vec![]);
    (a, ctx)
}

fn texts_of(shape: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            out.push((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts_of(s, out)),
        _ => {}
    }
}

/// The whole timeline `width` wide: its texts and where they are.
fn timeline(a: &mut Operandi, ctx: &Context, width: f32) -> Vec<(String, Rect)> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 300.))),
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.timeline_ui(ui));
    });
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_owned(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut texts = vec![];
    out.shapes.iter().for_each(|s| walk(&s.shape, &mut texts));
    texts
}

/// The buttons drawn alone in a row `width` wide: their texts and places.
fn row(a: &mut Operandi, ctx: &Context, width: f32, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 60.))),
        events,
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| ui.horizontal(|ui| a.timeline_simulation(ui)));
    });
    let mut texts = vec![];
    for s in &out.shapes {
        texts_of(&s.shape, &mut texts);
    }
    texts
}

fn labels(texts: &[(String, Pos2)]) -> Vec<&str> {
    texts.iter().map(|(t, _)| t.as_str()).collect()
}

fn click(a: &mut Operandi, ctx: &Context, label: &str) {
    let texts = row(a, ctx, 800., vec![]);
    let at = (texts.iter().find(|(t, _)| t == label))
        .unwrap_or_else(|| panic!("no {label} in {texts:?}"))
        .1;
    row(a, ctx, 800., vec![Event::PointerMoved(at)]);
    row(a, ctx, 800., vec![pointer(at, true, Modifiers::NONE)]);
    row(a, ctx, 800., vec![pointer(at, false, Modifiers::NONE)]);
}

fn simulated(a: &Operandi) -> usize {
    (a.editor.physics_cache_bars().iter())
        .flat_map(|b| b.frames.iter().skip(1))
        .filter(|&&f| f == FrameStatus::Valid)
        .count()
}

#[test]
fn a_scene_without_a_solver_has_no_simulation_buttons() {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    assert!(row(&mut a, &ctx, 800., vec![]).is_empty());
}

#[test]
fn the_buttons_simulate_and_clear_with_nothing_selected() {
    let (mut a, ctx) = setup();
    assert_eq!(
        labels(&row(&mut a, &ctx, 800., vec![])),
        ["Simulate", "Clear Cache"]
    );
    click(&mut a, &ctx, "Simulate");
    assert!(simulated(&a) > 0, "{}", a.status);
    click(&mut a, &ctx, "Clear Cache");
    assert_eq!(simulated(&a), 0, "{}", a.status);
}

#[test]
fn a_running_simulation_shows_its_progress_and_cancel() {
    let (mut a, ctx) = setup();
    let job = RunningJob::new(false, JobProgress { done: 3, total: 9 });
    physics_ui::keep_job(&ctx, job.clone());
    assert_eq!(
        labels(&row(&mut a, &ctx, 800., vec![])),
        ["Cancel", "Clear Cache", "Simulating 3 of 9"]
    );
    // Too narrow for the progress: the buttons stay.
    assert_eq!(
        labels(&row(&mut a, &ctx, 220., vec![])),
        ["Cancel", "Clear Cache"]
    );
    click(&mut a, &ctx, "Cancel");
    assert!(job.stopping());
    let texts = row(&mut a, &ctx, 800., vec![]);
    assert!(labels(&texts).contains(&"Stopping…"), "{texts:?}");
    job.finish(Ok(JobEnd::Stopped));
    a.physics_tick(&ctx);
    assert!(physics_ui::running_job(&ctx).is_none());
}

/// Play started the simulation: Cancel stops playback too, or the next
/// frame would take the stop back.
#[test]
fn cancel_stops_the_playback_that_simulates() {
    let (mut a, ctx) = setup();
    a.run_command_line("operandi.time.play");
    let job = RunningJob::new(true, JobProgress { done: 0, total: 9 });
    physics_ui::keep_job(&ctx, job.clone());
    click(&mut a, &ctx, "Cancel");
    assert!(job.stopping());
    assert!(a.editor.anim.playing.is_none());
    job.finish(Ok(JobEnd::Stopped));
    a.physics_tick(&ctx);
}

/// `operandi.physics.cancel` stops the worker from a line, and says so
/// when nothing runs, without stopping the next simulation.
#[test]
fn the_cancel_command_stops_a_running_simulation() {
    let (mut a, ctx) = setup();
    a.run_command_line("operandi.physics.cancel");
    assert!(
        a.status.contains("No simulation is running"),
        "{}",
        a.status
    );
    a.editor.scene.time.end = a.editor.scene.time.rate.tick_of(100_000);
    a.start_physics_job(&ctx, false);
    let job = physics_ui::running_job(&ctx).unwrap();
    for _ in 0..2000 {
        if a.editor.physics.simulating() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    a.run_command_line("operandi.physics.cancel");
    a.physics_tick(&ctx);
    assert!(job.stopping(), "{}", a.status);
    for _ in 0..4000 {
        a.physics_tick(&ctx);
        if physics_ui::running_job(&ctx).is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(a.status, "Simulation stopped; the frames done are kept");
}

/// In the real row nothing of it reaches the gear at the right end: with
/// the extended buttons on, what doesn't fit is left out.
#[test]
fn the_buttons_never_cover_the_gear() {
    let (mut a, ctx) = setup();
    let progress = JobProgress {
        done: 3,
        total: 250,
    };
    let job = RunningJob::new(false, progress);
    physics_ui::keep_job(&ctx, job.clone());
    let all = ["Cancel", "Clear Cache", "Simulating 3 of 250"];
    for (extended, width, shown) in [
        (false, 1200., 3),
        (true, 1000., 0),
        (true, 1250., 0),
        (true, 1360., 1),
        (true, 1420., 2),
        (true, 1600., 3),
    ] {
        a.timeline.extended = extended;
        timeline(&mut a, &ctx, width);
        let texts = timeline(&mut a, &ctx, width);
        let find = |t: &str| texts.iter().find(|(text, _)| text == t).map(|(_, r)| *r);
        let found: Vec<Rect> = all.iter().filter_map(|t| find(t)).collect();
        assert_eq!(found.len(), shown, "{extended} {width}: {texts:?}");
        if let Some(last) = found.last() {
            let gear = find("⚙").expect("the gear");
            assert!(last.max.x < gear.min.x, "{width}: {last:?} {gear:?}");
        }
    }
    job.finish(Ok(JobEnd::Stopped));
    a.physics_tick(&ctx);
}
