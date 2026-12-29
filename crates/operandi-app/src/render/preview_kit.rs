//! The Preview window drawing with a kit's renderer (RP-Q13): when the
//! Render item's renderer comes from a kit whose helper runs live sessions
//! (`live = true` in its kit.toml: Storm and every other Hydra renderer),
//! the Preview draws with it instead of Cycles, the same renderer F9 uses.
//!
//! The Preview keeps one live helper session (`operandi_core::kit_live`)
//! while it's open, as the Storm shading mode does for a 3D view. A change
//! doesn't start a new helper: the Preview's camera and size go as a
//! `view`, and the scene, built off the UI thread from the same evaluated
//! data as a final render (`operandi_cycles::snapshot::live`, KIT-2), goes
//! as only what changed. Pause holds the helper (`pause`; a path tracer
//! that can pause keeps its samples) and Resume carries on. The picture is
//! finished when the renderer says it has converged on the newest camera
//! and scene.
//!
//! Cycles-only Options (light paths, threads) and Preview Settings
//! (samples, noise threshold, denoise) grey out with "Used by Cycles": the
//! renderer's own settings (Render item > Renderer Settings) apply instead.
use crate::render::preview::{Request, Status};
use operandi_core::kit_live::{LiveSession, LiveState, LiveView};
use operandi_core::kit_render::{self, KitRenderer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// The hover text on Preview controls a kit renderer doesn't read (the
/// Render item's wording for the same rows).
pub(crate) const CYCLES_ONLY: &str = "Used by Cycles";

/// The kit renderer the Preview draws `scene` with: the Render item's
/// renderer when it's a kit's, runs on this computer and runs live
/// sessions. `None` keeps Cycles.
pub(crate) fn live_renderer(scene: &operandi_core::Scene) -> Option<KitRenderer> {
    let id = &scene.render.renderer;
    if kit_render::is_built_in(id) {
        return None;
    }
    kit_render::renderer(id).filter(|r| r.runnable() && r.live)
}

/// The helper's camera for a Preview `view` of `width` × `height` pixels.
/// Film offset, panoramic cameras and depth of field aren't sent yet (the
/// snapshot carries them for F9); a camera without Clipping lets the helper
/// fit the far clip to the scene.
pub(crate) fn live_view(view: &operandi_cycles::View, width: u32, height: u32) -> LiveView {
    let aspect = f64::from(width) / f64::from(height.max(1));
    let (orthographic, half_height) = match view.orthographic {
        Some(half) => (true, half),
        None => (false, view.half_height_tan),
    };
    let v = |d: glam::DVec3| [d.x, d.y, d.z];
    LiveView {
        width,
        height,
        eye: v(view.position),
        right: v(view.right),
        up: v(view.up),
        forward: v(view.forward),
        orthographic,
        half: [half_height * aspect, half_height],
        near: view.clip.0,
        far: if view.clip == operandi_cycles::DEFAULT_CLIP {
            0.0
        } else {
            view.clip.1
        },
    }
}

/// A live frame's 8-bit sRGB pixels as the linear RGBA the Preview keeps
/// (its Effect and LUT popups and Save Image work from linear values).
pub(crate) fn linear_rgba(srgb: &[u8]) -> Vec<f32> {
    let table: [f32; 256] = std::array::from_fn(|i| {
        let c = i as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    srgb.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            [
                table[usize::from(p[0])],
                table[usize::from(p[1])],
                table[usize::from(p[2])],
                f32::from(p[3]) / 255.0,
            ]
        })
        .collect()
}

/// A picture that came in: its size and linear RGBA.
pub(crate) struct KitPicture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<f32>,
}

/// What a poll found.
#[derive(Default)]
pub(crate) struct Polled {
    pub(crate) picture: Option<KitPicture>,
    /// The helper stopped, or a scene couldn't be built or sent: why.
    pub(crate) stopped: Option<String>,
}

/// A scene to build a snapshot of and send.
struct SceneJob {
    pub(super) renderer_displacement: bool,
    scene: operandi_core::Scene,
    view: operandi_cycles::View,
    size: [u32; 2],
}

/// What the snapshot builder reports back.
#[derive(Default)]
struct Built {
    /// Jobs queued and jobs finished: equal when the helper has the newest
    /// scene Operandi sent.
    queued: u64,
    done: u64,
    error: Option<String>,
}

/// The Preview's live session with a kit renderer.
pub(crate) struct KitPreview {
    renderer: KitRenderer,
    session: Arc<Mutex<LiveSession>>,
    jobs: mpsc::Sender<SceneJob>,
    built: Arc<Mutex<Built>>,
    /// Pictures of the materials are being baked: the scene goes out again.
    baking: Arc<AtomicBool>,
    paused: bool,
    /// The pause state and camera still to send: the builder may hold the
    /// session while it writes a snapshot, and the UI never waits for it.
    send_paused: Option<bool>,
    send_view: Option<LiveView>,
    /// The renderer finished the newest camera and scene.
    converged: bool,
    stopped: Option<String>,
    /// The scene serial and filters last sent, so only a scene change
    /// builds a new snapshot.
    sent_scene: Option<(u64, bool, bool)>,
}

impl KitPreview {
    /// Start `renderer`'s live helper and its snapshot builder.
    pub(crate) fn start(renderer: KitRenderer) -> Result<Self, String> {
        let session = Arc::new(Mutex::new(LiveSession::start(&renderer)?));
        let (jobs, rx) = mpsc::channel::<SceneJob>();
        let built = Arc::new(Mutex::new(Built::default()));
        let (worker_session, worker_built) = (Arc::clone(&session), Arc::clone(&built));
        let baking = Arc::new(AtomicBool::new(false));
        let worker_baking = Arc::clone(&baking);
        std::thread::Builder::new()
            .name("preview-snapshots".into())
            .spawn(move || build_snapshots(rx, worker_session, worker_built, worker_baking))
            .map_err(|e| format!("{}: {e}", renderer.label))?;
        Ok(Self {
            renderer,
            session,
            jobs,
            built,
            baking,
            paused: false,
            send_paused: None,
            send_view: None,
            converged: false,
            stopped: None,
            sent_scene: None,
        })
    }

    /// The renderer's id (a change of renderer starts another session).
    pub(crate) fn renderer_id(&self) -> &str {
        &self.renderer.id
    }

    /// The renderer's name for the status bar.
    pub(crate) fn label(&self) -> &str {
        &self.renderer.label
    }

    /// Bring the helper to `request`: its camera and size always (they go
    /// only when changed), and `scene` when the scene or the filters
    /// changed since the last one sent. Resumes a paused helper.
    pub(crate) fn push(&mut self, request: &Request, scene: impl FnOnce() -> operandi_core::Scene) {
        let key = (
            request.scene_serial,
            request.only_selected,
            request.only_visible,
        );
        if self.paused {
            self.paused = false;
            self.send_paused = Some(false);
        }
        self.send_view = Some(live_view(&request.view, request.width, request.height));
        if self.sent_scene != Some(key) {
            let job = SceneJob {
                renderer_displacement: self.renderer.renderer_displacement,
                scene: scene(),
                view: request.view,
                size: [request.width, request.height],
            };
            lock(&self.built).queued += 1;
            if self.jobs.send(job).is_ok() {
                self.sent_scene = Some(key);
                self.converged = false;
            } else {
                self.stopped = Some(format!("{}: the snapshot builder stopped", self.label()));
            }
        }
        self.flush();
    }

    /// Send the pause state and camera waiting, when the session is free.
    fn flush(&mut self) {
        if self.send_paused.is_none() && self.send_view.is_none() {
            return;
        }
        let Ok(mut session) = self.session.try_lock() else {
            return;
        };
        if let Some(paused) = self.send_paused.take() {
            session.set_paused(paused);
        }
        if let Some(view) = self.send_view.take()
            && session.send_view(&view)
        {
            self.converged = false;
        }
    }

    /// Pause holds the helper; Resume (`push`) carries on.
    pub(crate) fn pause(&mut self) {
        if !self.paused {
            self.paused = true;
            self.send_paused = Some(true);
            self.flush();
        }
    }

    /// Paused, Rendering, or Finished (converged).
    pub(crate) fn status(&self) -> Status {
        if self.paused || self.stopped.is_some() {
            Status::Paused
        } else if self.converged && !self.baking.load(Ordering::Relaxed) {
            Status::Finished
        } else {
            Status::Rendering
        }
    }

    /// The session's folder (tests read the stand-in helper's log there).
    #[cfg(all(test, unix))]
    pub(crate) fn folder(&self) -> std::path::PathBuf {
        lock(&self.session).folder().to_path_buf()
    }

    /// The snapshot builder has sent every scene queued and let go of the
    /// session, so the next pause or camera goes out at once (tests).
    #[cfg(all(test, unix))]
    pub(crate) fn scene_sent(&self) -> bool {
        let b = lock(&self.built);
        b.done == b.queued
    }

    /// Why the helper isn't running, if it stopped.
    pub(crate) fn stopped(&self) -> Option<&str> {
        self.stopped.as_deref()
    }

    /// Take in the newest picture and notice a helper that stopped.
    pub(crate) fn poll(&mut self) -> Polled {
        let mut polled = Polled::default();
        if self.stopped.is_some() {
            return polled;
        }
        let (done, error) = {
            let mut b = lock(&self.built);
            (b.done == b.queued, b.error.take())
        };
        if let Some(e) = error {
            self.stopped = Some(e.clone());
            polled.stopped = Some(e);
            return polled;
        }
        self.flush();
        let Ok(mut session) = self.session.try_lock() else {
            return polled;
        };
        if let LiveState::Exited(why) = session.state() {
            self.stopped = Some(why.clone());
            polled.stopped = Some(why);
            return polled;
        }
        if let Some(frame) = session.take_frame() {
            // Finished only when the picture shows the newest camera and
            // scene and the renderer says nothing more will come.
            self.converged = frame.converged
                && done
                && frame.view_seq >= session.view_seq()
                && frame.scene_seq >= session.scene_seq();
            polled.picture = Some(KitPicture {
                width: frame.width,
                height: frame.height,
                rgba: linear_rgba(&frame.rgba),
            });
        }
        polled
    }
}

impl Drop for KitPreview {
    fn drop(&mut self) {
        // Ending a helper waits a moment for it to leave: off the UI
        // thread. The builder ends when its queue goes.
        let session = Arc::clone(&self.session);
        let _ = std::thread::Builder::new()
            .name("preview-kit-stop".into())
            .spawn(move || drop(session));
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Builds each job's snapshot and sends what changed to the helper; jobs
/// that queued up meanwhile are skipped for the newest.
fn build_snapshots(
    jobs: mpsc::Receiver<SceneJob>,
    session: Arc<Mutex<LiveSession>>,
    built: Arc<Mutex<Built>>,
    baking: Arc<AtomicBool>,
) {
    let build = |job: &SceneJob| {
        operandi_cycles::snapshot::live_for_renderer(
            &job.scene,
            job.view,
            job.size[0],
            job.size[1],
            job.renderer_displacement,
        )
    };
    operandi_cycles::live_snapshots::run(jobs, &baking, build, |_, taken, snapshot| {
        let result = snapshot.and_then(|s| lock(&session).send_scene(s).map(|_| ()));
        let mut b = lock(&built);
        b.done += taken;
        if let Err(e) = result {
            b.error = Some(e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn the_preview_camera_becomes_the_helpers_view() {
        let mut view = operandi_cycles::View::perspective(
            DVec3::new(0., 1., 5.),
            DVec3::X,
            DVec3::Y,
            -DVec3::Z,
            0.5,
        );
        let v = live_view(&view, 200, 100);
        assert_eq!((v.width, v.height), (200, 100));
        assert_eq!(v.eye, [0., 1., 5.]);
        assert_eq!(v.forward, [0., 0., -1.]);
        assert!(!v.orthographic);
        assert_eq!(v.half, [1.0, 0.5]);
        assert_eq!(v.far, 0.0, "no Clipping: the helper fits the far clip");
        view.orthographic = Some(2.0);
        view.clip = (0.5, 40.0);
        let o = live_view(&view, 100, 100);
        assert!(o.orthographic);
        assert_eq!(o.half, [2.0, 2.0]);
        assert_eq!((o.near, o.far), (0.5, 40.0));
    }

    #[test]
    fn live_pixels_become_linear() {
        let px = linear_rgba(&[0, 255, 188, 128]);
        assert_eq!(px[0], 0.0);
        assert_eq!(px[1], 1.0);
        assert!(
            (px[2] - 0.5).abs() < 0.01,
            "sRGB 188 is about half: {}",
            px[2]
        );
        assert!((px[3] - 128.0 / 255.0).abs() < 1e-6, "alpha stays linear");
    }

    #[test]
    fn only_live_kit_renderers_take_over_the_preview() {
        let mut scene = operandi_core::Scene::default();
        assert!(live_renderer(&scene).is_none(), "Cycles is built in");
        scene.render.renderer = "nokit.nothing".into();
        assert!(live_renderer(&scene).is_none(), "missing kit: Cycles");
    }
}
