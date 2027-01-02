//! The Cycles view's one worker thread: it owns the view's live Cycles
//! session and hands it the newest request (the latest one wins). The
//! mesh export and the scene's lighting are kept between requests while the
//! scene is unchanged.
use super::{MeshKey, ViewRequest, capped_scene};
use operandi_core::Scene;
use operandi_cycles::live::{LiveFeed, LiveReport, LiveSession};
use operandi_cycles::{PreparedMeshes, SceneLighting};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// One request for the live session.
pub(super) struct Job {
    pub id: u64,
    pub request: ViewRequest,
    pub scene: Arc<Scene>,
    /// What the meshes are made for, when they depend on it.
    pub picture: Option<operandi_cycles::Picture>,
    /// The request is a fixed navigation size: Cycles renders it as asked
    /// instead of starting at its own coarse resolution.
    pub fixed_resolution: bool,
}

/// What the worker tells the view.
#[derive(Clone, Debug, Default)]
pub(super) struct Applied {
    /// The jobs the session took, oldest first, with their generation.
    pub jobs: Vec<(u64, u64)>,
    pub report: Option<LiveReport>,
    pub error: Option<String>,
    /// How long the last mesh export took (or zero without one).
    pub export_time: Duration,
}

#[derive(Default)]
struct Shared {
    job: Option<Job>,
    busy: bool,
    stop: bool,
    applied: Applied,
    /// Native Cycles sessions started (tests check updates reuse one).
    sessions: u64,
    /// Scene exports made (tests check a camera move makes none).
    exports: u64,
}

/// What the live session needs of a scene, kept while its key holds.
struct Exported {
    key: MeshKey,
    meshes: PreparedMeshes,
    lighting: SceneLighting,
}

pub(super) struct LiveWorker {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    feed: Arc<LiveFeed>,
    thread: Option<JoinHandle<()>>,
}

impl LiveWorker {
    /// `wake` runs whenever a picture, progress or a job's result arrives.
    pub fn new(wake: impl Fn() + Send + Sync + Clone + 'static) -> Self {
        let live = LiveSession::new();
        let feed = live.feed();
        feed.set_wake(wake.clone());
        let shared: Arc<(Mutex<Shared>, Condvar)> = Arc::default();
        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("cycles-viewport".into())
            .spawn(move || run(&thread_shared, live, wake))
            .ok();
        if thread.is_none() {
            lock(&shared).applied.error = Some("Couldn't start the Cycles viewport".into());
        }
        Self {
            shared,
            feed,
            thread,
        }
    }

    /// A worker that drops every job: tests feed pictures by hand.
    #[cfg(test)]
    pub fn held() -> Self {
        let shared: Arc<(Mutex<Shared>, Condvar)> = Arc::default();
        Self {
            shared,
            feed: Arc::default(),
            thread: None,
        }
    }

    pub fn feed(&self) -> &LiveFeed {
        &self.feed
    }

    /// No job waiting and none running.
    pub fn idle(&self) -> bool {
        let shared = lock(&self.shared);
        shared.job.is_none() && !shared.busy
    }

    /// Replaces any waiting job with `job`.
    pub fn send(&self, job: Job) {
        if self.thread.is_none() {
            return; // Held (tests), or the thread couldn't start.
        }
        lock(&self.shared).job = Some(job);
        self.shared.1.notify_all();
    }

    /// What happened since the last call (jobs are handed over once).
    pub fn take_applied(&self) -> Applied {
        let mut shared = lock(&self.shared);
        let jobs = std::mem::take(&mut shared.applied.jobs);
        Applied {
            jobs,
            ..shared.applied.clone()
        }
    }

    #[cfg(all(test, feature = "cycles"))]
    pub fn sessions(&self) -> u64 {
        lock(&self.shared).sessions
    }

    #[cfg(all(test, feature = "cycles"))]
    pub fn exports(&self) -> u64 {
        lock(&self.shared).exports
    }
}

impl Drop for LiveWorker {
    fn drop(&mut self) {
        lock(&self.shared).stop = true;
        self.shared.1.notify_all();
        if let Some(thread) = self.thread.take() {
            // Stops the live render: its session drops on the worker.
            let _ = thread.join();
        }
    }
}

fn lock(shared: &(Mutex<Shared>, Condvar)) -> MutexGuard<'_, Shared> {
    shared.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn run(shared: &(Mutex<Shared>, Condvar), mut live: LiveSession, wake: impl Fn()) {
    let mut exported: Option<Exported> = None;
    loop {
        let job = {
            let mut state = lock(shared);
            state.busy = false;
            while state.job.is_none() && !state.stop {
                state = shared.1.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            if state.stop {
                return;
            }
            state.busy = true;
            state.job.take().expect("waited for a job")
        };
        let running = live.is_running();
        let result = update(&mut live, &mut exported, &job);
        {
            let mut state = lock(shared);
            state.sessions += u64::from(!running && live.is_running());
            match result {
                Ok((report, export_time)) => {
                    state.exports += u64::from(!export_time.is_zero());
                    state.applied.jobs.push((job.id, report.generation));
                    state.applied.report = Some(report);
                    state.applied.export_time = export_time;
                    state.applied.error = None;
                }
                Err(error) => state.applied.error = Some(error),
            }
        }
        wake();
    }
}

/// Exports the meshes and lighting when the scene changed, then restarts the live
/// render with the job's settings.
fn update(
    live: &mut LiveSession,
    exported: &mut Option<Exported>,
    job: &Job,
) -> operandi_core::Result<(LiveReport, Duration)> {
    let request = &job.request;
    let key = MeshKey {
        scene_serial: request.preview.scene_serial,
        render_subdivision: request.preview.render_subdivision,
        subdivision_cap: request.quality.subdivision_cap,
        picture: job.picture,
    };
    let mut export_time = Duration::ZERO;
    if exported.as_ref().is_none_or(|old| old.key != key) {
        let start = Instant::now();
        // Release the old export before allocating the new one.
        *exported = None;
        let simplified = capped_scene(&job.scene, key.subdivision_cap);
        let mut meshes = match key.picture {
            Some(picture) => operandi_cycles::scene_meshes_for(
                &simplified,
                key.render_subdivision,
                None,
                picture,
            ),
            None => operandi_cycles::scene_meshes_at(&simplified, key.render_subdivision),
        }?;
        if request.plain {
            super::plain::only_lights_light(&simplified, &mut meshes);
        }
        *exported = Some(Exported {
            key,
            meshes: PreparedMeshes::new(meshes)?,
            lighting: SceneLighting::of(&job.scene),
        });
        export_time = start.elapsed();
    }
    let kept = exported.as_ref().expect("exported above");
    let settings = request.settings_lit(&job.scene, &kept.lighting);
    let report = live.update(&kept.meshes, &settings, job.fixed_resolution)?;
    Ok((report, export_time))
}
