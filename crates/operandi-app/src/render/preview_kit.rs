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
//! A renderer whose kit draws live with a command (`live_command`) works
//! the same way through its kit's Python. With `snapshot = "none"` it reads
//! the scene itself, so no snapshot is built.
//!
//! Cycles-only Options (light paths, threads) and Preview Settings
//! (samples, noise threshold, denoise) grey out with "Used by Cycles": the
//! renderer's own settings (Render item > Renderer Settings) apply instead.
use crate::render::preview::{Request, Status};
use operandi_core::kit_live::{LiveSession, LiveState, LiveView};
use operandi_core::kit_render::{self, KitRenderer};
use std::path::Path;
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
        shift: [0., 0.],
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

/// What a picture showed: the camera and scene it was drawn from, and
/// whether the renderer said nothing more will come for them.
struct Shown {
    view_seq: u64,
    scene_seq: u64,
    last: bool,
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
    /// What the last picture showed.
    shown: Option<Shown>,
    stopped: Option<String>,
    /// The scene serial and filters last sent, so only a scene change
    /// builds a new snapshot.
    sent_scene: Option<(u64, bool, bool)>,
    /// The picture that scene was made for, while it depends on one (curves
    /// so many pixels thick): another view then sends it again.
    sent_picture: Option<operandi_cycles::Picture>,
}

impl KitPreview {
    /// Start `renderer`'s live session and its snapshot builder. `run` asks
    /// for the kit's command, for a renderer that has one.
    pub(crate) fn start(renderer: KitRenderer, run: &dyn Fn(&Path)) -> Result<Self, String> {
        let session = Arc::new(Mutex::new(LiveSession::open(&renderer, run)?));
        let (jobs, rx) = mpsc::channel::<SceneJob>();
        let built = Arc::new(Mutex::new(Built::default()));
        let (worker_session, worker_built) = (Arc::clone(&session), Arc::clone(&built));
        let baking = Arc::new(AtomicBool::new(false));
        let worker_baking = Arc::clone(&baking);
        let worker_renderer = renderer.clone();
        std::thread::Builder::new()
            .name("preview-snapshots".into())
            .spawn(move || {
                if worker_renderer.reads_snapshot {
                    build_snapshots(
                        rx,
                        &worker_renderer,
                        worker_session,
                        worker_built,
                        worker_baking,
                    );
                } else {
                    send_documents(rx, &worker_renderer, &worker_session, &worker_built);
                }
            })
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
            shown: None,
            stopped: None,
            sent_scene: None,
            sent_picture: None,
        })
    }

    /// The renderer's id (a change of renderer starts another session).
    pub(crate) fn renderer_id(&self) -> &str {
        &self.renderer.id
    }

    /// Its scenes are the document as it is, not evaluated: the kit reads
    /// them with `scene_snapshot`, which evaluates.
    pub(crate) fn takes_documents(&self) -> bool {
        !self.renderer.reads_snapshot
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
        let moved = self.sent_picture.is_some_and(|p| p != request.picture());
        if self.sent_scene != Some(key) || moved {
            let scene = scene();
            let picture = request.picture().matters_to(&scene);
            let job = SceneJob {
                renderer_displacement: self.renderer.renderer_displacement,
                scene,
                view: request.view,
                size: [request.width, request.height],
            };
            lock(&self.built).queued += 1;
            if self.jobs.send(job).is_ok() {
                self.sent_scene = Some(key);
                self.sent_picture = picture;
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
            self.shown = Some(Shown {
                view_seq: frame.view_seq,
                scene_seq: frame.scene_seq,
                last: frame.converged,
            });
            polled.picture = Some(KitPicture {
                width: frame.width,
                height: frame.height,
                rgba: linear_rgba(&frame.rgba),
            });
        }
        // Finished only when the picture shows the newest camera and scene
        // and the renderer says nothing more will come. Looked at on every
        // poll, not just when a picture comes: the last picture can be here
        // before the builder has counted its scene as sent, and an edit the
        // renderer doesn't see sends nothing, so no other picture comes.
        self.converged = done
            && self.send_view.is_none()
            && self.shown.as_ref().is_some_and(|s| {
                s.last && s.view_seq >= session.view_seq() && s.scene_seq >= session.scene_seq()
            });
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
    renderer: &KitRenderer,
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
    operandi_cycles::live_snapshots::run(jobs, &baking, build, |job, taken, snapshot| {
        let result = snapshot.and_then(|s| {
            let mut session = lock(&session);
            session.set_settings(renderer, &job.scene.render);
            session.send_scene(s).map(|_| ())
        });
        let mut b = lock(&built);
        b.done += taken;
        if let Err(e) = result {
            b.error = Some(e);
        }
    });
}

/// Sends the newest job's scene to a kit that reads it itself.
fn send_documents(
    jobs: mpsc::Receiver<SceneJob>,
    renderer: &KitRenderer,
    session: &Mutex<LiveSession>,
    built: &Mutex<Built>,
) {
    while let Ok(mut job) = jobs.recv() {
        let mut taken = 1;
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
            taken += 1;
        }
        let mut session = lock(session);
        session.set_settings(renderer, &job.scene.render);
        session.send_document(job.scene);
        drop(session);
        lock(built).done += taken;
    }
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

    /// A request for scene number `scene_serial`.
    #[cfg(unix)]
    fn request(scene_serial: u64) -> Request {
        let view =
            operandi_cycles::View::perspective(DVec3::Z * 5., DVec3::X, DVec3::Y, -DVec3::Z, 0.5);
        Request {
            width: 32,
            height: 32,
            view,
            samples: 1,
            threshold: 0.05,
            denoise: false,
            time_limit: 0.0,
            light_paths: Default::default(),
            threads: 1,
            transparent: false,
            render_subdivision: false,
            only_selected: false,
            only_visible: true,
            scene_serial,
        }
    }

    /// Polls until `done` says so.
    #[cfg(unix)]
    fn poll_until(kit: &mut KitPreview, what: &str, done: impl Fn(&KitPreview, &Polled) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let polled = kit.poll();
            if done(kit, &polled) {
                return;
            }
            assert!(
                std::time::Instant::now() < end,
                "timed out waiting for {what}: {:?}, {:?}",
                kit.status(),
                kit.stopped()
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// The stand-in helper's Preview of a box and a hidden box, finished.
    #[cfg(unix)]
    fn finished_preview(dir: &Path) -> (KitPreview, operandi_core::Scene) {
        let mut scene = operandi_core::Scene::default();
        for _ in 0..2 {
            scene.new_mesh().unwrap();
            scene.active_mut().unwrap().mesh =
                operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
                    .unwrap()
                    .into();
        }
        scene.active_mut().unwrap().visible = false;
        let renderer = crate::render::preview_kit_tests::live_renderer(dir, true);
        let mut kit = KitPreview::start(renderer, &|_| ()).unwrap();
        kit.push(&request(0), || scene.clone());
        poll_until(&mut kit, "the first picture", |k, _| {
            k.status() == Status::Finished
        });
        (kit, scene)
    }

    /// Moving a hidden mesh changes the scene but nothing the renderer gets,
    /// so no other picture comes: the one there is is still the last.
    #[cfg(unix)]
    #[test]
    fn an_edit_the_renderer_doesnt_see_finishes_again() {
        use crate::render::preview_kit_tests::{folder, has_python};
        if !has_python() {
            return;
        }
        let dir = folder("unseen-edit");
        let (mut kit, mut scene) = finished_preview(&dir);
        scene.active_mut().unwrap().transform.translation.x += 1.0;
        kit.push(&request(1), || scene.clone());
        assert_eq!(kit.status(), Status::Rendering);
        poll_until(&mut kit, "the unseen edit", |k, _| {
            k.status() == Status::Finished
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The builder sends a scene, then counts it. A renderer that is quicker
    /// than that has its last picture taken in before the count is right.
    #[cfg(unix)]
    #[test]
    fn a_picture_that_beats_the_builders_count_still_finishes() {
        use crate::render::preview_kit_tests::{folder, has_python};
        if !has_python() {
            return;
        }
        let dir = folder("quick-picture");
        let (mut kit, mut scene) = finished_preview(&dir);
        scene.items[0].transform.translation.x += 1.0;
        // One more than the builder will count: as if it hadn't got to it.
        lock(&kit.built).queued += 1;
        kit.push(&request(1), || scene.clone());
        poll_until(&mut kit, "the moved box", |_, p| p.picture.is_some());
        assert_eq!(kit.status(), Status::Rendering, "not counted yet");
        lock(&kit.built).done += 1;
        poll_until(&mut kit, "the end", |k, _| k.status() == Status::Finished);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
