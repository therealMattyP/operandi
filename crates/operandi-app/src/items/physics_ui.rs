//! Rigid-body physics in the app (physics handoff spec, stages 0 and 1,
//! app side): the Physics tab of mesh and locator items, the Dynamics
//! Solver's tab with Simulate (on a worker thread, with progress and
//! Cancel), Clear Cache and Bake to Keys, the cache bar under the
//! timeline's ruler, and the per-frame refresh of the simulated poses.
//!
//! Every edit goes through `Command::Physics` or an `operandi.physics.*`
//! line, the same operations scripts and the MCP bridge use (UIC-225).
//! Labels and defaults are provisional (PHYS-Q01, PHYS-Q02). Physics is
//! on by default since 2026-12-09 (maintainer). Without the `physics`
//! feature a body or solver still shows its settings, and Simulate says
//! the build has none.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_estimate;
use operandi_core::physics_items::{
    BodyEdit, BodyRole, ColliderChoice, DynamicsSolver, MassMode, PhysicsBody, SolverCompute,
    SolverEdit, SolverMethod, TIME_SCALE_RANGE, solver_range,
};
use operandi_core::physics_runtime::{self, FrameStatus, JobEnd, JobPace, JobProgress};

/// The Properties tab of a mesh or locator for its physics body.
pub(crate) const PHYSICS_TAB: &str = "Physics";
/// The Properties tab of a Dynamics Solver item.
pub(crate) const SOLVER_TAB: &str = "Dynamics Solver";

/// How often a running Simulate repaints the app, at least.
const JOB_REPAINT: std::time::Duration = std::time::Duration::from_millis(100);

/// How long a Simulate that was told to stop may take to finish the
/// frame on its way. Past it the frame is given up: Cancel, or stopping
/// playback, never waits for a frame of many seconds. A frame given up
/// costs its own time again when the simulation goes on, so a quick one
/// is better finished.
pub(crate) const STOP_GRACE: std::time::Duration = std::time::Duration::from_millis(500);
/// Once building the solvers' setups has taken this long, a change's
/// setups are built on a thread of their own: a scene with a big
/// collision mesh would hold the window that long on every change.
/// Quicker scenes keep showing a change in the same redraw.
const SLOW_BUILD: std::time::Duration = std::time::Duration::from_millis(4);
/// How soon the app looks again while that thread builds.
const BUILD_REPAINT: std::time::Duration = std::time::Duration::from_millis(30);
/// A cache file written in less than this says nothing in the status
/// line: every save of a small scene would.
const SAVE_TOLD: std::time::Duration = std::time::Duration::from_secs(1);

/// What Cancel does, on the solver's tab and at the timeline.
pub(crate) const CANCEL_TIP: &str = "Stops the simulation; the frames done are kept. A frame that \
    takes longer than a moment is given up and simulated again later";

/// Why a body row is greyed.
const MASS_MODE_ONLY: &str = "Only used when Mass Mode says so";
const LOCATOR_ONLY: &str = "Only used by locators: a mesh's shape comes from its points";
const DYNAMIC_ONLY: &str = "Only used by dynamic bodies";

/// The registered command a physics tab's button or row runs (UIC-164):
/// buttons their own, the body rows `operandi.physics.set` and the solver
/// rows `operandi.physics.solver.set` (through `Command::Physics`).
#[cfg(test)]
pub(crate) fn control_command(tab: &str, label: &str) -> Option<&'static str> {
    let button = match label {
        "Make Dynamic" => Some("operandi.physics.makeDynamic"),
        "Make Kinematic" => Some("operandi.physics.makeKinematic"),
        "Make Collider" => Some("operandi.physics.makeCollider"),
        "Remove Physics" => Some("operandi.physics.remove"),
        "Simulate" => Some("operandi.physics.simulate"),
        "Cancel" => Some("operandi.physics.cancel"),
        "Clear Cache" => Some("operandi.physics.clearCache"),
        "Bake to Keys" => Some("operandi.physics.bake"),
        "Freeze Simulation" | "Duplicate and Freeze"
            if tab == crate::physics_cloth_ui::CLOTH_TAB =>
        {
            Some("operandi.physics.cloth.freeze")
        }
        "Freeze Simulation" => Some("operandi.physics.replicas.freeze"),
        "Make Cloth" => Some("operandi.physics.cloth.make"),
        "Remove Cloth" => Some("operandi.physics.cloth.remove"),
        "Pin Selected Points" | "Unpin Selected Points" => Some("operandi.physics.cloth.pin"),
        "Remove Material" => Some("operandi.physics.continuum.remove"),
        "Remove Smoke" => Some("operandi.physics.smoke.remove"),
        "Add Particle Surface" => Some("operandi.physics.surface.add"),
        "Freeze Surface" => Some("operandi.physics.surface.freeze"),
        "Add Whitewater" => Some("operandi.physics.whitewater.add"),
        "Export VDB Sequence…" => Some("operandi.physics.smoke.export"),
        "Add Dynamics Solver" => Some("operandi.physics.solver.add"),
        "Add Rule" => Some("operandi.physics.rule.add"),
        _ => None,
    };
    match tab {
        _ if button.is_some() => button,
        PHYSICS_TAB if label != "Name" => Some("operandi.physics.set"),
        SOLVER_TAB
            if matches!(label, "Target" | "When" | "Set" | "To") || label.starts_with("Rule ") =>
        {
            Some("operandi.physics.rule.set")
        }
        SOLVER_TAB if label != "Name" => Some("operandi.physics.solver.set"),
        crate::physics_constraint_ui::CONSTRAINT_TAB if label != "Name" => {
            Some("operandi.physics.constraint.set")
        }
        crate::physics_force_ui::FORCE_TAB if label != "Name" => Some("operandi.physics.force.set"),
        crate::physics_cloth_ui::CLOTH_TAB if label != "Name" => Some("operandi.physics.cloth.set"),
        crate::physics_continua_ui::MATERIAL_TAB if label != "Name" => {
            Some("operandi.physics.continuum.set")
        }
        crate::items::physics_surface_ui::SURFACE_TAB if label != "Name" => {
            Some("operandi.physics.surface.set")
        }
        crate::items::physics_world_ui::WORLD_TAB if label != "Name" => {
            Some("operandi.physics.world.set")
        }
        crate::items::physics_whitewater_ui::WHITEWATER_TAB if label != "Name" => {
            Some("operandi.physics.whitewater.set")
        }
        crate::physics_smoke_ui::DOMAIN_TAB if label != "Name" => {
            Some("operandi.physics.smoke.set")
        }
        crate::physics_smoke_ui::SOURCE_TAB if label != "Name" => {
            Some("operandi.physics.smoke.sourceSet")
        }
        crate::physics_particle_ui::PARTICLES_TAB if label != "Name" => {
            Some("operandi.physics.particles.set")
        }
        crate::physics_particle_ui::EMITTER_TAB if label != "Name" => {
            Some("operandi.physics.emitter.set")
        }
        _ => None,
    }
}

/// Why the physics commands are greyed in a build without physics.
const NO_PHYSICS: &str = "This build of Operandi has no physics";

/// The physics commands' answers (UIC-03): greyed, with the reason,
/// without the `physics` feature (so Animate > Dynamics hides there, its
/// form shows only when Add Dynamics Solver can run) or when nothing they
/// act on is selected.
pub(crate) fn physics_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    fn state(why: Option<&str>) -> CommandState {
        CommandState {
            unavailable: why.map(str::to_owned),
            on: false,
            title: None,
        }
    }
    fn built() -> Option<&'static str> {
        (!cfg!(feature = "physics")).then_some(NO_PHYSICS)
    }
    fn picked(
        a: &Operandi,
        test: fn(&operandi_core::Item) -> bool,
        none: &'static str,
    ) -> Option<&'static str> {
        let scene = &a.editor.scene;
        let any = scene
            .picked_items()
            .iter()
            .filter_map(|&id| scene.item(id))
            .any(test);
        built().or((!any).then_some(none))
    }
    let makes = [
        "operandi.physics.makeDynamic",
        "operandi.physics.makeKinematic",
        "operandi.physics.makeCollider",
    ];
    for line in makes {
        r.answer(line, |a, _| {
            state(picked(
                a,
                |i| i.can_be_body(),
                "Select a mesh, locator or Instancer",
            ))
        })
        .unwrap_or_else(|e| panic!("{e}"));
    }
    r.answer("operandi.physics.remove", |a, _| {
        state(picked(
            a,
            |i| i.physics_body().is_some(),
            "Select a physics body",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.replicas.freeze", |a, _| {
        state(picked(
            a,
            |i| i.replicator.is_some() && i.physics_body().is_some(),
            "Select an Instancer that is a physics body",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.cloth.make", |a, _| {
        state(picked(
            a,
            // polygon_count: a menu state must not open a packed mesh.
            |i| i.can_be_cloth() && !i.is_cloth() && i.mesh.polygon_count() > 0,
            "Select a mesh with polygons or lines",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    for line in [
        "operandi.physics.cloth.remove",
        "operandi.physics.cloth.freeze",
    ] {
        r.answer(line, |a, _| {
            state(picked(a, |i| i.is_cloth(), "Select a cloth mesh"))
        })
        .unwrap_or_else(|e| panic!("{e}"));
    }
    r.answer("operandi.physics.continuum.make", |a, _| {
        state(picked(
            a,
            // polygon_count: a menu state must not open a packed mesh.
            |i| {
                i.can_be_cloth()
                    && (i.common.physics.is_none() || i.is_continuum())
                    && i.mesh.polygon_count() > 0
            },
            "Select a closed mesh without other physics",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.continuum.remove", |a, _| {
        state(picked(
            a,
            |i| i.is_continuum(),
            "Select a sand, snow, soil or liquid mesh",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.smoke.source", |a, _| {
        state(picked(
            a,
            |i| i.can_be_smoke_source() || i.smoke_source().is_some(),
            "Select a mesh or locator without other physics",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.smoke.remove", |a, _| {
        state(picked(
            a,
            |i| i.smoke_domain().is_some() || i.smoke_source().is_some(),
            "Select a Smoke Domain or a smoke source",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    crate::items::physics_surface_ui::surface_answers(r);
    crate::items::physics_whitewater_ui::whitewater_answers(r);
    r.answer("operandi.physics.smoke.add", |_, _| state(built()))
        .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.shatter", |a, _| {
        state(picked(
            a,
            // polygon_count: a menu state must not open a packed mesh.
            |i| {
                i.is_mesh()
                    && !i.is_particles()
                    && i.replicator.is_none()
                    && i.mesh.polygon_count() > 0
            },
            "Select a closed mesh",
        ))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.world.add", |_, _| state(built()))
        .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.solver.add", |_, _| state(built()))
        .unwrap_or_else(|e| panic!("{e}"));
    for line in [
        "operandi.physics.simulate",
        "operandi.physics.clearCache",
        "operandi.physics.bake",
    ] {
        r.answer(line, |a, _| {
            let none = a.editor.scene.dynamics_solvers().next().is_none();
            state(built().or(none.then_some("The scene has no Dynamics Solver")))
        })
        .unwrap_or_else(|e| panic!("{e}"));
    }
    r.answer("operandi.physics.cancel", |a, _| {
        let idle = !a.editor.physics.simulating();
        state(built().or(idle.then_some("No simulation is running")))
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

/// `operandi.physics.simulate` asked for by a line while the window runs
/// (`Operandi::simulate_in_background`): started on the worker at the next
/// redraw, where the window's context is at hand.
#[derive(Default)]
pub(crate) struct SimulateAsk {
    /// Waiting to start: the frame to simulate to (`None`: each solver's
    /// last frame).
    pub(crate) waiting: Option<Option<i64>>,
    /// How the last asked-for Simulate ended (its status line), or why it
    /// couldn't start: the MCP bridge answers with it.
    pub(crate) ended: Option<std::result::Result<String, String>>,
    /// An asked-for Simulate is running.
    pub(crate) running: bool,
}

/// The frame of an `operandi.physics.simulate` line: `Some(None)` for the
/// whole range, `Some(Some(frame))` with `frame:`, `None` for any other
/// line or a `frame:` that isn't a whole number (the core parser then
/// reports it).
pub(crate) fn simulate_line(line: &str) -> Option<Option<i64>> {
    let mut words = line.split_whitespace();
    if words.next()? != "operandi.physics.simulate" {
        return None;
    }
    let mut to = None;
    for word in words {
        let value = word.strip_prefix("frame:")?;
        to = Some(value.parse::<i64>().ok()?);
    }
    Some(to)
}

/// A Simulate running on its worker thread, kept in egui's memory.
#[derive(Clone)]
pub(crate) struct RunningJob {
    /// Stops it after the frame on its way, which is kept.
    cancel: Arc<AtomicBool>,
    /// Stops it at once: the frame on its way is given up.
    abort: Arc<AtomicBool>,
    /// When it was told to stop (`RunningJob::stop`).
    asked: Arc<Mutex<Option<Instant>>>,
    /// Play started it (`physics_hold_playback`): it stops when playback
    /// does. One the Simulate button started runs to the last frame.
    pub(crate) for_play: bool,
    /// How far it is, and how fast it goes.
    progress: Arc<Mutex<(JobProgress, JobPace)>>,
    finished: Arc<Mutex<Option<std::result::Result<JobEnd, String>>>>,
}

impl RunningJob {
    /// A job at `start` that nothing has told to stop.
    pub(crate) fn new(for_play: bool, start: JobProgress) -> RunningJob {
        let pace = JobPace::starting(start.done, Instant::now());
        RunningJob {
            cancel: Arc::new(AtomicBool::new(false)),
            abort: Arc::new(AtomicBool::new(false)),
            asked: Arc::new(Mutex::new(None)),
            for_play,
            progress: Arc::new(Mutex::new((start, pace))),
            finished: Arc::new(Mutex::new(None)),
        }
    }

    /// Stops it after the frame on its way. A frame that takes longer
    /// than `STOP_GRACE` from now is given up instead (`give_up_late`),
    /// so a stop never waits for a heavy frame.
    pub(crate) fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut asked) = self.asked.lock() {
            asked.get_or_insert_with(Instant::now);
        }
    }

    /// Whether it was told to stop.
    pub(crate) fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Takes a `stop` back while the frame on its way isn't given up
    /// yet: play that goes on within the grace finds its simulation
    /// still running. If the worker has left already, the job ends and
    /// the next look starts a new one.
    pub(crate) fn carry_on(&self) {
        if self.abort.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut asked) = self.asked.lock() {
            *asked = None;
        }
        self.cancel.store(false, Ordering::Relaxed);
    }

    /// Each redraw: gives the frame on its way up once it was told to
    /// stop `STOP_GRACE` ago.
    pub(crate) fn give_up_late(&self, now: Instant) {
        let late = (self.asked.lock().ok())
            .and_then(|asked| *asked)
            .is_some_and(|asked| now.saturating_duration_since(asked) >= STOP_GRACE);
        if late {
            self.abort.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the frame on its way is being given up.
    #[cfg(all(test, feature = "physics"))]
    pub(crate) fn giving_up(&self) -> bool {
        self.abort.load(Ordering::Relaxed)
    }

    /// How far it is and how fast it goes, for the progress texts.
    pub(crate) fn progress(&self) -> (JobProgress, JobPace) {
        self.progress.lock().map(|p| *p).unwrap_or_default()
    }

    /// The worker's last word: how the run ended. `physics_tick` reads
    /// it and lets the job go.
    pub(crate) fn finish(&self, result: std::result::Result<JobEnd, String>) {
        if let Ok(mut f) = self.finished.lock() {
            *f = Some(result);
        }
    }
}

fn job_id() -> Id {
    Id::new("physics-simulate-job")
}

/// Keeps `job` as the Simulate that runs.
pub(crate) fn keep_job(ctx: &Context, job: RunningJob) {
    ctx.data_mut(|d| d.insert_temp(job_id(), job));
}

pub(crate) fn running_job(ctx: &Context) -> Option<RunningJob> {
    ctx.data(|d| d.get_temp::<RunningJob>(job_id()))
}

/// What the shown poses were last refreshed for: the cache's revision,
/// the undo history and the current time.
type Shown = (u64, u64, usize, usize, i64);

/// How much memory the simulation caches may take for their frames'
/// points, cloth and voxels, all solvers together: a quarter of the
/// computer's memory, 1 GB at least and 32 GB at most (read once; 2 GB
/// when the size isn't known). Frames past it are kept in a file in the
/// system's temporary folder and read back when they are shown.
fn cache_budget() -> u64 {
    const GB: u64 = 1 << 30;
    static BUDGET: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| {
        let total = sysinfo::System::new().ok().map_or(0, |mut s| {
            s.refresh_memory_specifics(sysinfo::MemoryRefreshKind::nothing().with_ram());
            s.total_memory()
        });
        match total {
            0 => 2 * GB,
            total => (total / 4).clamp(GB, 32 * GB),
        }
    })
}

impl Operandi {
    /// Lets the editor build slow setups, and read an opened scene's
    /// cache file, on a thread of their own (`SLOW_BUILD`). Every redraw
    /// and before a scene's cache is loaded: a new editor starts without.
    /// The app's own tests read a change's result in the same redraw, so
    /// they build in place.
    pub(crate) fn physics_build_on_a_thread(&self) {
        let slow = (!cfg!(test)).then_some(SLOW_BUILD);
        self.editor.physics.build_in_background(slow);
    }

    /// Each frame: refreshes the simulated poses when a cache, the
    /// document or the time changed (a worker's frames, undo, redo), and
    /// reports a finished Simulate.
    pub(crate) fn physics_tick(&mut self, ctx: &Context) {
        self.editor.physics.default_cache_budget(cache_budget());
        self.physics_build_on_a_thread();
        self.physics_saves_tick(ctx);
        // Taken even with nothing running, so it never stops a later one.
        let cancel = self.editor.physics.take_cancel();
        if let Some(job) = running_job(ctx) {
            if cancel {
                self.cancel_simulation(&job);
            }
            // The simulation Play started stops with playback.
            if job.for_play && self.editor.anim.playing.is_none() && !job.stopping() {
                job.stop();
            }
            job.give_up_late(Instant::now());
            let done = job.finished.lock().ok().and_then(|mut f| f.take());
            match done {
                Some(result) => {
                    ctx.data_mut(|d| d.remove::<RunningJob>(job_id()));
                    let failed = result.is_err();
                    match result {
                        Ok(JobEnd::Finished) => self.status = "Simulation done".into(),
                        Ok(JobEnd::Stopped) => {
                            self.status = "Simulation stopped; the frames done are kept".into();
                        }
                        // Clear Cache or another scene ended it and said so.
                        Ok(JobEnd::Ended) => {}
                        Err(e) => self.status = e,
                    }
                    if std::mem::take(&mut self.physics_ask.running) {
                        let said = self.status.clone();
                        self.physics_ask.ended = Some(if failed { Err(said) } else { Ok(said) });
                    }
                }
                None => ctx.request_repaint_after(JOB_REPAINT),
            }
        }
        self.start_asked_simulate(ctx);
        self.physics_awake.hold(running_job(ctx).is_some());
        let scene = &self.editor.scene;
        if scene.dynamics_solvers().next().is_none() && scene.physics_poses.is_empty() {
            return;
        }
        let h = &self.editor.history;
        let shown: Shown = (
            self.editor.physics_revision(),
            h.history_mark,
            h.undo.len(),
            h.redo.len(),
            scene.time.current.0,
        );
        let id = Id::new("physics-shown");
        let mut last = ctx.data(|d| d.get_temp::<Shown>(id));
        if last != Some(shown) {
            self.editor.physics_show_current(false);
            let after = (
                self.editor.physics_revision(),
                shown.1,
                shown.2,
                shown.3,
                shown.4,
            );
            ctx.data_mut(|d| d.insert_temp(id, after));
            last = Some(after);
        }
        // Setups built on their own thread come in without a redraw of
        // their own: look again soon while it builds, or when it got
        // through since what is shown was read.
        let behind = last.is_some_and(|s| s.0 != self.editor.physics_revision());
        if self.editor.physics.building() || behind {
            ctx.request_repaint_after(BUILD_REPAINT);
        }
    }

    /// After a save to `path`: the cache beside it (`<scene>.opsim`). It
    /// is written on a thread of its own (core physics_save.rs), so the
    /// window doesn't stand still while a big cache is packed;
    /// `physics_saves_tick` tells how it went. The app's own tests find
    /// the file written in their next line, so they write it here.
    pub(crate) fn physics_after_save(&mut self, path: &std::path::Path) {
        self.editor.physics.save_in_background(!cfg!(test));
        match self.editor.physics_save_cache(path) {
            Ok(Some(warning)) => self.status = warning,
            Ok(None) => {}
            Err(e) => self.status = format!("Scene saved; the simulation cache was not: {e}"),
        }
    }

    /// Each frame: tells of the cache files written in the background.
    /// One that took a while says when it is through, a failed or very
    /// large one always does; while one is written the window looks
    /// again soon, for the Dynamics Solver's Cache File row.
    fn physics_saves_tick(&mut self, ctx: &Context) {
        for ended in physics_runtime::take_cache_saves_ended() {
            match ended.result {
                Ok(Some(warning)) => self.status = warning,
                Ok(None) if ended.seconds >= SAVE_TOLD.as_secs_f64() => {
                    self.status = "Simulation cache saved".into();
                }
                Ok(None) => {}
                Err(e) => {
                    self.status = format!("Scene saved; the simulation cache was not: {e}");
                }
            }
        }
        if physics_runtime::cache_save_progress().is_some() {
            ctx.request_repaint_after(JOB_REPAINT);
        }
    }

    /// The Physics tab of a mesh or locator (UIC-100..124 rows).
    pub(crate) fn physics_body_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        // The tab shows only on bodies (property_tabs); items become bodies
        // through Animate > Dynamics or the operandi.physics.make* commands.
        let Some(body) = item.physics_body().cloned() else {
            return;
        };
        let mut next = body.clone();
        // UIC-112: each row but the solver and goal links is a channel
        // (physics_body_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Body", false, |ui| {
            body_role_rows(ui, item.id, &mut next, &light);
        });
        crate::form::rows::section(ui, "Mass and Contact", false, |ui| {
            mass_rows(ui, item.id, &mut next, &light);
        });
        crate::form::rows::section(ui, "Start Motion", false, |ui| {
            motion_rows(ui, &mut next, item.can_be_body() && !item.is_mesh(), &light);
        });
        let goals: Vec<(Option<u64>, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.can_be_body())
            .map(|i| (Some(i.id), i.name.clone()))
            .collect();
        // An Instancer's copies have no goal (stage 5): each would need its own.
        if item.replicator.is_none() {
            crate::form::rows::section(ui, "Goal", false, |ui| {
                crate::physics_force_ui::goal_rows(ui, item.id, &mut next, &goals, &light);
            });
        }
        if item.replicator.is_some() {
            let links: Vec<(Option<u64>, String)> = std::iter::once((None, "Nothing".to_string()))
                .chain(
                    (self.editor.scene.physics_constraints()).map(|i| (Some(i.id), i.name.clone())),
                )
                .collect();
            let mut add = false;
            crate::form::rows::section(ui, "Link Copies", false, |ui| {
                add = link_rows(ui, item.id, &mut next, &links);
            });
            if add {
                self.run_command_line(&format!(
                    "operandi.physics.constraint.add type:ball bodyA:{}",
                    item.id
                ));
                if let Some(link) = self.editor.scene.physics_constraints().map(|i| i.id).max() {
                    self.run_command_line(&format!(
                        "operandi.physics.set item:{} attr:link value:{link}",
                        item.id
                    ));
                }
                return;
            }
        }
        let solvers: Vec<(Option<u64>, String)> = std::iter::once((None, "First Solver".into()))
            .chain(
                self.editor
                    .scene
                    .dynamics_solvers()
                    .map(|s| (Some(s.id), s.name.clone())),
            )
            .collect();
        let choices: Vec<(Option<u64>, &str)> =
            solvers.iter().map(|(id, n)| (*id, n.as_str())).collect();
        crate::option_row::choice(
            ui,
            &format!("physics-solver-{}", item.id),
            "Solver",
            &mut next.solver,
            &choices,
        )
        .response
        .on_hover_text("The Dynamics Solver that simulates this body");
        if item.replicator.is_some()
            && crate::option_row::button(ui, "Freeze Simulation")
                .on_hover_text(
                    "Write where the copies are now into the Point Source and stop simulating them",
                )
                .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::FreezeReplicas {
                items: self.editor.scene.picked_items(),
            }));
            return;
        }
        if crate::option_row::button(ui, "Remove Physics").clicked() {
            self.run(Command::Physics(PhysicsCommand::Remove {
                items: self.editor.scene.picked_items(),
            }));
            return;
        }
        if let Some(edit) = body_change(&body, &next) {
            self.run(Command::Physics(PhysicsCommand::EditBody {
                items: self.editor.scene.picked_items(),
                edit,
            }));
        }
        self.physics_problems_rows(ui, item.id);
    }

    /// A body's or solver's problems (shapes the solver refused).
    fn physics_problems_rows(&self, ui: &mut Ui, item: u64) {
        let solver = self.editor.scene.item(item).and_then(|i| {
            self.editor
                .scene
                .solver_of(i)
                .or(i.is_dynamics_solver().then_some(i.id))
        });
        if let Some(solver) = solver {
            for problem in self.editor.physics_problems(solver) {
                ui.colored_label(theme::error(), problem);
            }
        }
    }

    /// The Dynamics Solver tab: its settings, then Simulate, Clear Cache
    /// and Bake to Keys.
    pub(crate) fn dynamics_solver_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(solver) = item.dynamics_solver().cloned() else {
            return;
        };
        let mut next = solver.clone();
        let (start, end) = solver_range(&self.editor.scene, &solver);
        let uses = self.editor.scene.solver_uses(item.id);
        // UIC-112: each row but the frame range is a channel
        // (physics_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        // Three parts, by what each setting reaches (Leo, 2026-12-09); the
        // channel names stay, so a later item per solver can take them.
        crate::form::rows::section(ui, "Solver", false, |ui| {
            solver_rows(ui, &mut next, (start, end), &light);
        });
        crate::form::rows::section(ui, "Rigid Bodies", false, |ui| {
            rigid_solver_rows(ui, &mut next, uses, &light);
        });
        crate::form::rows::section(ui, "Particles, Smoke and Materials", false, |ui| {
            compute_solver_rows(ui, &mut next, uses, &light);
        });
        if uses.has_own_steps() {
            ui.label(own_steps_note(uses))
                .on_hover_text("Their step settings are on their own items' tabs");
        }
        if let Some(edit) = solver_change(&solver, &next) {
            self.run(Command::Physics(PhysicsCommand::EditSolver {
                item: item.id,
                edit,
            }));
        }
        crate::form::rows::section(ui, "Rules", false, |ui| {
            self.rules_rows(ui, item.id, &solver.rules);
        });
        crate::form::rows::section(ui, "Simulation", false, |ui| {
            self.simulation_rows(ui, item.id);
        });
        if crate::option_row::button(ui, "Add Dynamics Solver").clicked() {
            self.run(Command::Physics(PhysicsCommand::AddSolver));
        }
        self.physics_problems_rows(ui, item.id);
    }

    /// Simulate (or Cancel with its progress), Clear Cache, Bake to Keys.
    fn simulation_rows(&mut self, ui: &mut Ui, solver: u64) {
        let bar = self
            .editor
            .physics_cache_bars()
            .into_iter()
            .find(|b| b.solver == solver);
        let summary = bar.as_ref().map_or_else(
            || "Nothing to simulate yet".to_string(),
            |b| {
                let valid = b
                    .frames
                    .iter()
                    .skip(1)
                    .filter(|&&f| f == FrameStatus::Valid)
                    .count();
                let stale = b
                    .frames
                    .iter()
                    .filter(|&&f| f == FrameStatus::Stale)
                    .count();
                let total = b.frames.len().saturating_sub(1);
                format!("{valid} of {total} frames simulated, {stale} out of date")
            },
        );
        crate::option_row::value(ui, "Cache", &summary);
        let size = crate::physics_continua_ui::paced(ui, (solver, "estimated size"), || {
            physics_estimate::cache_text(&self.editor.scene, solver)
        });
        if let Some(size) = size {
            crate::option_row::value(ui, "Estimated Size", &size).on_hover_text(
                "What the materials and smoke of this solver start with, for its whole \
                 frame range. Smoke usually takes less, unless it grows out of its box",
            );
        }
        if let Some(size) = self.editor.physics.cache_size_text() {
            crate::option_row::value(ui, "Cache Size", &size).on_hover_text(
                "Past a quarter of the computer's memory, the frames looked at longest ago \
                 move to a file in the system's temporary folder",
            );
        }
        if let Some(save) = physics_runtime::cache_save_progress() {
            let percent = save.done * 100 / save.total.max(1);
            let file = save.path.file_name().unwrap_or_default().to_string_lossy();
            let text = format!("Saving {file}, {percent} %");
            crate::option_row::value(ui, "Cache File", &text).on_hover_text(
                "The simulation cache is being written beside the scene. You can keep \
                 working; quitting waits until it is written",
            );
        }
        if let Some(job) = running_job(ui.ctx()) {
            let (p, pace) = job.progress();
            let stopping = job.stopping();
            let text = match stopping {
                true => "Stopping…".to_string(),
                false => pace.text(p),
            };
            crate::option_row::value(ui, "Simulating", &text);
            let why = stopping.then_some("Already stopping");
            let cancel = ui.gated_ui(why, |ui| {
                crate::option_row::button(ui, "Cancel").on_hover_text(CANCEL_TIP)
            });
            if cancel.inner.clicked() {
                self.cancel_simulation(&job);
            }
            self.clear_cache_row(ui, true);
            return;
        }
        if crate::option_row::button(ui, "Simulate")
            .on_hover_text(
                "Simulates every solver over its frame range; the frames already done are kept",
            )
            .clicked()
        {
            self.start_physics_job(ui.ctx(), false);
        }
        self.clear_cache_row(ui, false);
        if crate::option_row::button(ui, "Bake to Keys")
            .on_hover_text("Writes the simulated motion of every dynamic body as position and rotation keys (one undo step)")
            .clicked()
        {
            self.run_command_line("operandi.physics.bake");
        }
    }

    /// Cancel: stops `job`, and playback when that started it (play that
    /// goes on would take the stop back at the next frame).
    pub(crate) fn cancel_simulation(&mut self, job: &RunningJob) {
        if job.for_play {
            self.editor.anim.playing = None;
            self.editor.anim.play_start = None;
        }
        job.stop();
    }

    /// Live play: whether playback should hold before `frame` because a
    /// solver hasn't simulated it yet. Simulates on a worker (started here
    /// when none runs) instead of on the window's thread, so a heavy
    /// solver slows playback down but never freezes the window. Plays on
    /// when the worker can't start (it then has nothing to wait for).
    pub(crate) fn physics_hold_playback(&mut self, ctx: &Context, frame: i64) -> bool {
        if self.editor.scene.dynamics_solvers().next().is_none() {
            return false;
        }
        if self.editor.physics.building() {
            // A change's setups are on their way: starting a Simulate now
            // would wait for them on this thread.
            ctx.request_repaint_after(BUILD_REPAINT);
            return true;
        }
        if self.editor.physics_ready_at(frame) {
            return false;
        }
        match running_job(ctx) {
            None => self.start_physics_job(ctx, true),
            // It was stopping with playback a moment ago: play goes on.
            Some(job) if job.for_play => job.carry_on(),
            Some(_) => {}
        }
        running_job(ctx).is_some()
    }

    /// Clear Cache. While a Simulate runs it ends that too.
    fn clear_cache_row(&mut self, ui: &mut Ui, simulating: bool) {
        let hover = match simulating {
            true => "Stops the simulation and forgets every simulated frame",
            false => "Forgets every simulated frame",
        };
        if crate::option_row::button(ui, "Clear Cache")
            .on_hover_text(hover)
            .clicked()
        {
            self.run_command_line("operandi.physics.clearCache");
        }
    }

    /// Starts Simulate on a worker thread: over every solver's frame
    /// range, or, `for_play`, for as long as playback goes on.
    pub(crate) fn start_physics_job(&mut self, ctx: &Context, for_play: bool) {
        self.start_physics_job_to(ctx, for_play, None);
    }

    /// Starts Simulate on a worker thread up to `to` (`None`: every
    /// solver's last frame). Whether it started.
    pub(crate) fn start_physics_job_to(
        &mut self,
        ctx: &Context,
        for_play: bool,
        to: Option<i64>,
    ) -> bool {
        let job = match self.editor.physics_job(to) {
            Ok(job) => job,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        let running = RunningJob::new(for_play, job.progress());
        let worker = running.clone();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("physics-simulate".into())
            .spawn(move || {
                // Whatever happens in the run, the job is told how it
                // ended, so a failed run never leaves "Simulating…" up and
                // every later Simulate refused (#2532).
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    job.run_until(&worker.cancel, &worker.abort, |p| {
                        if let Ok(mut shared) = worker.progress.lock() {
                            shared.0 = p;
                            shared.1.record(p, std::time::Instant::now());
                        }
                        repaint.request_repaint();
                    })
                }))
                .unwrap_or_else(|_| Err("The simulation stopped: it failed unexpectedly".into()));
                worker.finish(result);
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => {
                keep_job(ctx, running);
                self.status = "Simulating…".into();
                true
            }
            Err(e) => {
                self.status = format!("Couldn't start the simulation: {e}");
                false
            }
        }
    }

    /// An `operandi.physics.simulate` line in the window: kept for the
    /// worker (`SimulateAsk`), so the window stays usable and the run can
    /// be cancelled. Whether it was one.
    pub(crate) fn ask_simulate(&mut self, line: &str) -> bool {
        if !self.simulate_in_background {
            return false;
        }
        let Some(to) = simulate_line(line) else {
            return false;
        };
        self.physics_ask.waiting = Some(to);
        self.status = "Simulating…".into();
        true
    }

    /// Starts the Simulate a line asked for (`SimulateAsk`). A Simulate
    /// that Play started gives way to it; one already running for the
    /// whole range is the one asked for.
    fn start_asked_simulate(&mut self, ctx: &Context) {
        let Some(to) = self.physics_ask.waiting.take() else {
            return;
        };
        self.physics_ask.ended = None;
        if let Some(job) = running_job(ctx) {
            if !job.for_play {
                self.physics_ask.ended = Some(Err("A simulation is already running".into()));
                return;
            }
            // Play's simulation stops; the line's starts once it has.
            job.stop();
            self.physics_ask.waiting = Some(to);
            ctx.request_repaint_after(JOB_REPAINT);
            return;
        }
        if self.start_physics_job_to(ctx, false, to) {
            self.physics_ask.running = true;
        } else {
            self.physics_ask.ended = Some(Err(self.status.clone()));
        }
    }
}

/// Type and Collision Shape.
fn body_role_rows(ui: &mut Ui, id: u64, next: &mut PhysicsBody, light: RowLights) {
    let new = PhysicsBody::default();
    light(&["bodyType"], next.role != new.role);
    let roles: Vec<(BodyRole, &str)> = BodyRole::ALL
        .into_iter()
        .map(|r| (r, &r.make_label()["Make ".len()..]))
        .collect();
    crate::option_row::choice(ui, &format!("physics-type-{id}"), "Type", &mut next.role, &roles)
        .response
        .on_hover_text("Dynamic: the solver moves it. Kinematic: its animation moves it and it pushes others. Collider: it never moves");
    let shapes: Vec<(ColliderChoice, &str)> = ColliderChoice::ALL
        .into_iter()
        .map(|c| (c, c.label()))
        .collect();
    light(&["bodyShape"], next.shape != new.shape);
    crate::option_row::choice(
        ui,
        &format!("physics-shape-{id}"),
        "Collision Shape",
        &mut next.shape,
        &shapes,
    )
    .response
    .on_hover_text("The shape the solver uses; Mesh only for kinematic bodies and colliders");
}

/// Mass Mode, Density, Mass, Friction, Bounce, Margin.
fn mass_rows(ui: &mut Ui, id: u64, next: &mut PhysicsBody, light: RowLights) {
    let new = PhysicsBody::default();
    let modes = [(MassMode::Density, "Density"), (MassMode::Mass, "Mass")];
    light(&["bodyMassMode"], next.mass_mode != new.mass_mode);
    crate::option_row::choice(
        ui,
        &format!("physics-mass-mode-{id}"),
        "Mass Mode",
        &mut next.mass_mode,
        &modes,
    )
    .response
    .on_hover_text("Weigh the body by its density and volume, or give its mass");
    let by_density = next.mass_mode == MassMode::Density;
    light(&["bodyDensity"], next.density != new.density);
    number(
        ui,
        "Density",
        &mut next.density,
        (!by_density).then_some(MASS_MODE_ONLY),
        "kg/m³",
    );
    light(&["bodyMass"], next.mass != new.mass);
    number(
        ui,
        "Mass",
        &mut next.mass,
        by_density.then_some(MASS_MODE_ONLY),
        "kg",
    );
    light(&["bodyFriction"], next.friction != new.friction);
    number(
        ui,
        "Friction",
        &mut next.friction,
        None,
        "0 slides freely; 1 grips",
    );
    light(&["bodyBounce"], next.restitution != new.restitution);
    number(
        ui,
        "Bounce",
        &mut next.restitution,
        None,
        "0 stops dead; 1 bounces back fully",
    );
    light(&["bodyMargin"], next.margin != new.margin);
    crate::option_row::field_row(ui, "Collision Margin", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.margin)
                .speed(0.001)
                .range(0.0..=1.0)
                .distance(),
        )
        .on_hover_text("How far from the surface contacts start");
    });
}

/// Start Velocity, Start Spin, Allow Sleep, Collider Size.
fn motion_rows(ui: &mut Ui, next: &mut PhysicsBody, locator: bool, light: RowLights) {
    let new = PhysicsBody::default();
    let dynamic = next.role == BodyRole::Dynamic;
    ui.gated_ui((!dynamic).then_some(DYNAMIC_ONLY), |ui| {
        light(
            &["bodyVelocityX", "bodyVelocityY", "bodyVelocityZ"],
            next.velocity != new.velocity,
        );
        vector(
            ui,
            "Start Velocity",
            &mut next.velocity,
            "Speed at the first frame, m/s",
        );
        light(
            &["bodySpinX", "bodySpinY", "bodySpinZ"],
            next.spin != new.spin,
        );
        vector(
            ui,
            "Start Spin",
            &mut next.spin,
            "Turning speed at the first frame, radians/s",
        );
        light(
            &["bodyLinearDamping"],
            next.linear_damping != new.linear_damping,
        );
        number(
            ui,
            "Linear Damping",
            &mut next.linear_damping,
            None,
            "How fast its motion dies away, per second; 0 keeps it",
        );
        light(
            &["bodyAngularDamping"],
            next.angular_damping != new.angular_damping,
        );
        number(
            ui,
            "Angular Damping",
            &mut next.angular_damping,
            None,
            "How fast its spin dies away, per second; 0 keeps it",
        );
        light(
            &["bodyGravityScale"],
            next.gravity_scale != new.gravity_scale,
        );
        crate::option_row::field_row(ui, "Gravity Scale", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.gravity_scale)
                    .speed(0.01)
                    .range(-100.0..=100.0)
                    .max_decimals(3),
            )
            .on_hover_text("How much of the solver's gravity pulls it; 0 floats, 1 falls normally");
        });
        light(&["bodyMaySleep"], next.may_sleep != new.may_sleep);
        crate::option_row::check(ui, "Allow Sleep", &mut next.may_sleep)
            .on_hover_text("A body at rest stops being simulated until something touches it");
        light(&["bodyStartAsleep"], next.start_asleep != new.start_asleep);
        crate::option_row::check(ui, "Start Asleep", &mut next.start_asleep)
            .on_hover_text("It stays where it is, even in the air, until something hits it");
        light(&["bodyReshape"], next.reshape != new.reshape);
        crate::option_row::check(ui, "Reshape Each Frame", &mut next.reshape).on_hover_text(
            "After every simulated frame its Mesh Stack runs on the shape it has, with a weight \
             map \"hit\" on the polygons that touch something; the result is its next shape",
        );
    });
    crate::option_row::field_row(ui, "Temperature", |ui| {
        let range = operandi_core::physics_items::BODY_TEMPERATURE_RANGE;
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.temperature)
                .speed(1.0)
                .range(range)
                .suffix(" K"),
        )
        .on_hover_text(
            "Kelvin above the air: melting material that touches it takes on this \
             temperature (a hot plate, a cold mould). 0 neither heats nor cools",
        );
    });
    ui.gated_ui((!locator).then_some(LOCATOR_ONLY), |ui| {
        light(&["bodySize"], next.size != new.size);
        crate::option_row::field_row(ui, "Collider Size", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.size)
                    .speed(0.01)
                    .range(0.001..=1000.0)
                    .distance(),
            )
            .on_hover_text("A locator body's size: the box's side or the sphere's diameter");
        });
    });
}

/// Enable, Start/End Frame (Auto follows the scene), Gravity, Seed,
/// Checkpoint Every: what every kind of simulation reads.
fn solver_rows(ui: &mut Ui, next: &mut DynamicsSolver, (start, end): (i64, i64), light: RowLights) {
    let new = DynamicsSolver::default();
    light(&["solverEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("A disabled solver moves nothing");
    for (label, value, shown) in [
        ("Start Frame", &mut next.start, start),
        ("End Frame", &mut next.end, end),
    ] {
        let mut auto = value.is_none();
        crate::option_row::check(ui, &format!("{label}: Scene Range"), &mut auto)
            .on_hover_text("Follow the scene's time range");
        let mut frame = value.unwrap_or(shown);
        ui.gated_ui(auto.then_some("Follows the scene's time range"), |ui| {
            crate::option_row::field_row(ui, label, |ui| {
                ui.add(crate::numeric_tab::DragValue::new(&mut frame).speed(0.2));
            });
        });
        *value = (!auto).then_some(frame);
    }
    light(
        &["solverGravityX", "solverGravityY", "solverGravityZ"],
        next.gravity != new.gravity,
    );
    vector(
        ui,
        "Gravity",
        &mut next.gravity,
        "m/s². Pulls on everything this solver simulates",
    );
    light(&["solverTimeScale"], next.time_scale != new.time_scale);
    crate::option_row::field_row(ui, "Time Scale", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.time_scale)
                .range(TIME_SCALE_RANGE)
                .speed(0.01),
        )
        .on_hover_text(
            "Simulated time per frame: 1 is real time, 0.1 ten times slower (slow motion). \
             Key it to ease in and out",
        );
    });
    light(&["solverSeed"], next.seed != new.seed);
    crate::option_row::field_row(ui, "Seed", |ui| {
        ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(1.0))
            .on_hover_text(
                "The random numbers of particles and of how liquid, sand, snow and soil \
                 fill their meshes",
            );
    });
    light(
        &["solverCheckpoint"],
        next.checkpoint_interval != new.checkpoint_interval,
    );
    crate::option_row::field_row(ui, "Checkpoint Every", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.checkpoint_interval)
                .range(1..=1000)
                .speed(0.2),
        )
        .on_hover_text("Frames between saved solver states, which a change resumes from");
    });
}

const NO_RIGID: &str = "This solver has no Dynamic bodies";
const NO_STEPPED: &str = "This solver has no Dynamic bodies or particles";
const NO_GPU_SIMULATION: &str = "This solver has no particles, smoke or material bodies";

/// Method, Iterations and Substeps: the rigid-body solver's own, greyed
/// while the solver has nothing they reach (UIC-92).
fn rigid_solver_rows(
    ui: &mut Ui,
    next: &mut DynamicsSolver,
    uses: operandi_core::physics_items::SolverUses,
    light: RowLights,
) {
    let new = DynamicsSolver::default();
    ui.gated_ui((!uses.rigid).then_some(NO_RIGID), |ui| {
        let methods: Vec<(SolverMethod, &str)> = SolverMethod::ALL
            .into_iter()
            .map(|m| (m, m.label()))
            .collect();
        light(&["solverMethod"], next.method != new.method);
        crate::option_row::choice(
            ui,
            "physics-solver-method",
            "Method",
            &mut next.method,
            &methods,
        )
        .response
        .on_hover_text(
            "Rigid bodies only: Rapier, or AVBD for steadier tall stacks and heavy bodies on \
             light ones",
        );
        light(&["solverIterations"], next.iterations != new.iterations);
        crate::option_row::field_row(ui, "Iterations", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.iterations)
                    .range(1..=64)
                    .speed(0.1),
            )
            .on_hover_text("Rigid bodies only: contact passes per step, more for tall stacks");
        });
    });
    ui.gated_ui((!uses.steps_shared()).then_some(NO_STEPPED), |ui| {
        light(&["solverSubsteps"], next.substeps != new.substeps);
        crate::option_row::field_row(ui, "Substeps", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.substeps)
                    .range(1..=64)
                    .speed(0.1),
            )
            .on_hover_text(
                "Steps per frame for rigid bodies and particles: more for fast or small ones. \
                 Cloth and smoke set their own; liquid, sand, snow and soil pick theirs",
            );
        });
    });
}

/// Compute: where particles, smoke and material bodies run.
fn compute_solver_rows(
    ui: &mut Ui,
    next: &mut DynamicsSolver,
    uses: operandi_core::physics_items::SolverUses,
    light: RowLights,
) {
    let new = DynamicsSolver::default();
    ui.gated_ui(
        (!uses.particles && !uses.smoke && !uses.mpm).then_some(NO_GPU_SIMULATION),
        |ui| {
            let computes: Vec<(SolverCompute, &str)> = SolverCompute::ALL
                .into_iter()
                .map(|c| (c, c.label()))
                .collect();
            light(&["solverCompute"], next.compute != new.compute);
            crate::option_row::choice(
                ui,
                "physics-solver-compute",
                "Compute",
                &mut next.compute,
                &computes,
            )
            .response
            .on_hover_text(
                "The graphics card moves particles and smoke and solves air pressure. \
             Particles affected by forces or hull and mesh colliders stay on the CPU. \
             Smoke sources, burning and forces stay on the CPU. \
             Position Based material bodies run on the card unless a force \
             reaches them or they have rest layers.",
            );
        },
    );
}

/// The line naming the members whose step settings live on their items.
fn own_steps_note(uses: operandi_core::physics_items::SolverUses) -> String {
    let names: Vec<&str> = [
        (uses.cloth, "Cloth"),
        (uses.smoke, "Smoke"),
        (uses.flip, "Liquid"),
        (uses.mpm, "Sand, Snow, Soil, Slurry and Jelly"),
    ]
    .into_iter()
    .filter_map(|(has, name)| has.then_some(name))
    .collect();
    format!(
        "{}: steps and quality are set on their own items",
        names.join(", ")
    )
}

/// A number row 0 or more, greyed with `why` (UIC-92).
fn number(ui: &mut Ui, label: &str, value: &mut f64, why: Option<&str>, hint: &str) {
    ui.gated_ui(why, |ui| {
        crate::option_row::field_row(ui, label, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(value)
                    .speed(0.01)
                    .range(0.0..=1.0e6)
                    .max_decimals(3),
            )
            .on_hover_text(hint);
        });
    });
}

fn vector(ui: &mut Ui, label: &str, value: &mut DVec3, hint: &str) {
    let mut v = value.to_array();
    crate::option_row::vector(ui, label, &["X", "Y", "Z"], hint, |ui, k| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut v[k])
                .speed(0.05)
                .max_decimals(3),
        );
    });
    *value = DVec3::from_array(v);
}

/// The one setting the panel changed this frame, as an edit.
/// An Instancer's Link Copies rows: the constraint each pair of
/// neighbouring copies is joined with, and Closed Loop. Whether Add Link
/// Constraint was clicked.
fn link_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut PhysicsBody,
    links: &[(Option<u64>, String)],
) -> bool {
    let choices: Vec<(Option<u64>, &str)> = links.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(ui, &format!("physics-link-{id}"), "Link With", &mut next.link, &choices)
        .response
        .on_hover_text("Join each copy to the next with a constraint like this one: its type, limits, motor and breaking, turned on the copy as the constraint item is turned");
    ui.gated_ui(
        next.link
            .is_none()
            .then_some("Pick a Link constraint first"),
        |ui| {
            crate::option_row::check(ui, "Closed Loop", &mut next.link_closed)
                .on_hover_text("Join the last copy back to the first: a track or a necklace");
        },
    );
    next.link.is_none()
        && crate::option_row::button(ui, "Add Link Constraint")
            .on_hover_text("Make a Ball constraint to link the copies with; change its type and settings on its own tab")
            .clicked()
}

fn body_change(old: &PhysicsBody, new: &PhysicsBody) -> Option<BodyEdit> {
    let edits = [
        (old.role != new.role).then_some(BodyEdit::Role(new.role)),
        (old.shape != new.shape).then_some(BodyEdit::Shape(new.shape)),
        (old.mass_mode != new.mass_mode).then_some(BodyEdit::MassMode(new.mass_mode)),
        (old.density != new.density).then_some(BodyEdit::Density(new.density)),
        (old.mass != new.mass).then_some(BodyEdit::Mass(new.mass)),
        (old.friction != new.friction).then_some(BodyEdit::Friction(new.friction)),
        (old.restitution != new.restitution).then_some(BodyEdit::Restitution(new.restitution)),
        (old.margin != new.margin).then_some(BodyEdit::Margin(new.margin)),
        (old.velocity != new.velocity).then_some(BodyEdit::Velocity(new.velocity)),
        (old.spin != new.spin).then_some(BodyEdit::Spin(new.spin)),
        (old.may_sleep != new.may_sleep).then_some(BodyEdit::MaySleep(new.may_sleep)),
        (old.start_asleep != new.start_asleep).then_some(BodyEdit::StartAsleep(new.start_asleep)),
        (old.reshape != new.reshape).then_some(BodyEdit::Reshape(new.reshape)),
        (old.linear_damping != new.linear_damping)
            .then_some(BodyEdit::LinearDamping(new.linear_damping)),
        (old.angular_damping != new.angular_damping)
            .then_some(BodyEdit::AngularDamping(new.angular_damping)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(BodyEdit::GravityScale(new.gravity_scale)),
        (old.size != new.size).then_some(BodyEdit::Size(new.size)),
        (old.solver != new.solver).then_some(BodyEdit::Solver(new.solver)),
        (old.goal != new.goal).then_some(BodyEdit::Goal(new.goal)),
        (old.goal_stiffness != new.goal_stiffness)
            .then_some(BodyEdit::GoalStiffness(new.goal_stiffness)),
        (old.goal_damping != new.goal_damping).then_some(BodyEdit::GoalDamping(new.goal_damping)),
        (old.goal_turn != new.goal_turn).then_some(BodyEdit::GoalTurn(new.goal_turn)),
        (old.link != new.link).then_some(BodyEdit::Link(new.link)),
        (old.link_closed != new.link_closed).then_some(BodyEdit::LinkClosed(new.link_closed)),
        (old.temperature != new.temperature).then_some(BodyEdit::Temperature(new.temperature)),
    ];
    edits.into_iter().flatten().next()
}

fn solver_change(old: &DynamicsSolver, new: &DynamicsSolver) -> Option<SolverEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(SolverEdit::Enabled(new.enabled)),
        (old.start != new.start).then_some(SolverEdit::Start(new.start)),
        (old.end != new.end).then_some(SolverEdit::End(new.end)),
        (old.substeps != new.substeps).then_some(SolverEdit::Substeps(new.substeps)),
        (old.iterations != new.iterations).then_some(SolverEdit::Iterations(new.iterations)),
        (old.gravity != new.gravity).then_some(SolverEdit::Gravity(new.gravity)),
        (old.seed != new.seed).then_some(SolverEdit::Seed(new.seed)),
        (old.checkpoint_interval != new.checkpoint_interval)
            .then_some(SolverEdit::CheckpointInterval(new.checkpoint_interval)),
        (old.method != new.method).then_some(SolverEdit::Method(new.method)),
        (old.compute != new.compute).then_some(SolverEdit::Compute(new.compute)),
        (old.time_scale != new.time_scale).then_some(SolverEdit::TimeScale(new.time_scale)),
    ];
    edits.into_iter().flatten().next()
}
