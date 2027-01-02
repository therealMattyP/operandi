//! The Storm shading mode (Hydra step H4): a 3D view drawn by Storm, the
//! Hydra kit's live renderer, with Operandi's grid, selection wire, points
//! and handles on top (docs/guide/src/rendering/hydra.md, "Storm in the
//! viewport").
//!
//! Each view in the mode has its own live helper session
//! (`operandi_core::kit_live`), started the first time the view draws. The
//! view sends its camera whenever it changes (nothing else goes during a
//! tumble) and the scene, as render snapshots, whenever what renders
//! changes: a worker thread builds the snapshot from the same evaluated
//! data a final render reads (`operandi_cycles::snapshot::live`, KIT-2) and
//! the session sends only what changed (`live_delta`). Pictures arrive on
//! the session's own thread; the view shows the newest one each frame.
//! Selection and picking keep using Operandi's own geometry.
//!
//! The mode is offered only where the Hydra kit is on and its Storm
//! renderer can run on this computer (the Mac for now): elsewhere it is
//! left out of the Display menu, as a feature not built for that computer
//! is (UIC-117's exception). Any other kit renderer whose kit declares
//! `live = true` and whose helper runs here draws a view the same way,
//! listed beside Storm (`live_renderers`), and so does one that draws live
//! with its kit's Python (`live_command`). A helper that stops shows its
//! reason in the view with a Restart button; Operandi itself carries on.
use super::storm_pose::{SentView, SentViews};
use crate::camera::View as ViewKind;
use crate::render::cycles_view::{STATUS_FONT_SIZE, status_origin, status_wrap_width};
use crate::storm_gpu::{STRETCHED, ViewportPicture};
use crate::{Camera, Operandi};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Ui, Vec2, pos2, vec2};
use operandi_core::kit_live::{LiveFrame, LiveSession, LiveState, LiveView};
use operandi_core::kit_render::{self, KitRenderer};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The renderer the mode uses unless another is asked for: the Hydra
/// kit's Storm.
pub(crate) const RENDERER: &str = "hydra.storm";

/// How often a view in the mode looks for scene changes.
const SCENE_CHECK: Duration = Duration::from_millis(30);
/// How long a view keeps looking for pictures after it last sent or got
/// something.
const LOOK_FOR: Duration = Duration::from_secs(5);
/// How often after that, while a kit's command hasn't said that its picture
/// is finished: a path tracer may take longer for its next one.
const LOOK_SLOWLY: Duration = Duration::from_millis(250);

/// "Storm stopped" and the Restart button beside it.
const STOPPED_COLOR: Color32 = Color32::from_rgb(230, 120, 100);
const RESTART_SIZE: Vec2 = vec2(64., 20.);
const RESTART_GAP: f32 = 8.;

/// The kit renderer `id` when it can draw a view here: its kit is on, its
/// renderer runs on this computer and draws live (`live = true` or a
/// `live_command`).
pub(crate) fn live_renderer(id: &str) -> Option<KitRenderer> {
    kit_render::renderer(id).filter(draws_views)
}

fn draws_views(r: &KitRenderer) -> bool {
    r.runnable() && r.live
}

/// Every kit renderer that can draw a view here, for the Display menu:
/// Storm first, then the others by name. A kit installed or turned on
/// later shows up the next time the menu opens; Arnold and 3Delight come
/// through the Hydra kit's list only once their own kits are installed
/// (Jason 2026-12-20).
pub(crate) fn live_renderers() -> Vec<KitRenderer> {
    let mut all: Vec<KitRenderer> = kit_render::kit_renderers()
        .into_iter()
        .filter(draws_views)
        .collect();
    all.sort_by_cached_key(|r| (r.id != RENDERER, short_label(r).to_lowercase()));
    all
}

/// The Display menu's entry and the Display button's text for the mode:
/// the renderer's own name (its kit label without " (Hydra)").
pub(crate) fn short_label(renderer: &KitRenderer) -> String {
    renderer
        .label
        .strip_suffix(" (Hydra)")
        .unwrap_or(&renderer.label)
        .to_owned()
}

/// The Restart button's request for `view`, kept in egui's memory until
/// the next frame.
fn restart_id(view: u32) -> egui::Id {
    egui::Id::new(("storm-restart", view))
}

/// What a snapshot is built from: the evaluated scene seen from the view.
/// For a kit that reads the scene itself, the document as it is.
pub(super) struct Job {
    pub(super) renderer_displacement: bool,
    pub(super) scene: operandi_core::Scene,
    pub(super) view: operandi_cycles::View,
    pub(super) size: [u32; 2],
    /// Its number and the scene as the view draws it, for the pose the
    /// picture shows (storm_pose.rs, #1229).
    pub(super) number: u64,
    pub(super) display: Arc<operandi_core::Scene>,
}

impl Job {
    pub(super) fn snapshot(&self) -> operandi_cycles::live_snapshots::Built {
        operandi_cycles::snapshot::live_for_renderer(
            &self.scene,
            self.view,
            self.size[0],
            self.size[1],
            self.renderer_displacement,
        )
    }
}

/// One view in the Storm mode.
pub(crate) struct StormView {
    renderer: KitRenderer,
    /// The view's shading style when Storm was turned on: choosing another
    /// (the pie, `view3d.shadingStyle`, Viewport Properties) leaves Storm.
    style: crate::view_display::Style,
    session: Option<Arc<Mutex<LiveSession>>>,
    /// Why the helper isn't running (it stopped, or couldn't start).
    stopped: Option<String>,
    /// The snapshot builder's queue; it keeps only the newest job.
    jobs: Option<mpsc::Sender<Job>>,
    /// An error the builder met (shown like a stop).
    build_error: Arc<Mutex<Option<String>>>,
    /// Pictures of the last scene's materials are being baked, and it will
    /// be drawn again with them.
    baking: Arc<AtomicBool>,
    /// The scene last sent, to see what changed.
    last_scene: Option<operandi_core::Scene>,
    /// The picture that scene was made for, while it depends on one (curves
    /// so many pixels thick): another view then sends it again.
    last_picture: Option<operandi_cycles::Picture>,
    last_check: Option<Instant>,
    /// The picture shown, and the view and scene it was drawn from.
    picture: Option<ViewportPicture>,
    /// The renderer says that nothing better than `picture` will come.
    finished: bool,
    started: Instant,
    /// When something was last sent or came back: pictures arrive on their
    /// own, so the view keeps looking for a while after (`LOOK_FOR`).
    last_activity: Instant,
    /// The cameras sent, and the one the picture was drawn from.
    sent_views: SentViews,
    /// The scenes the pictures were drawn from (#1229).
    poses: super::storm_pose::Poses,
    /// What the view's progress line says.
    progress: super::live_progress::Progress,
}

impl StormView {
    fn new(renderer: KitRenderer, style: crate::view_display::Style) -> Self {
        Self {
            renderer,
            style,
            session: None,
            stopped: None,
            jobs: None,
            build_error: Default::default(),
            baking: Default::default(),
            last_scene: None,
            last_picture: None,
            last_check: None,
            picture: None,
            finished: false,
            started: Instant::now(),
            last_activity: Instant::now(),
            sent_views: Default::default(),
            poses: Default::default(),
            progress: Default::default(),
        }
    }

    /// Start the helper and the snapshot builder. `run` asks for the kit's
    /// command, for a renderer that has one.
    fn start(&mut self, run: &dyn Fn(&Path)) {
        self.started = Instant::now();
        self.last_scene = None;
        self.picture = None;
        self.finished = false;
        // A new helper numbers its scene edits from the start again.
        self.poses = Default::default();
        self.sent_views = Default::default();
        self.progress = Default::default();
        match LiveSession::open(&self.renderer, run) {
            Ok(s) => {
                let session = Arc::new(Mutex::new(s));
                let (tx, rx) = mpsc::channel::<Job>();
                let worker_session = Arc::clone(&session);
                let errors = Arc::clone(&self.build_error);
                let sent = Arc::clone(&self.poses.sent);
                // Its own: the last builder may still be ending.
                self.baking = Default::default();
                let baking = Arc::clone(&self.baking);
                let renderer = self.renderer.clone();
                let spawned = std::thread::Builder::new()
                    .name("storm-snapshots".into())
                    .spawn(move || {
                        if renderer.reads_snapshot {
                            build_snapshots(rx, &renderer, worker_session, errors, sent, baking);
                        } else {
                            send_documents(rx, &renderer, &worker_session, &sent);
                        }
                    });
                match spawned {
                    Ok(_) => {
                        self.session = Some(session);
                        self.jobs = Some(tx);
                        self.stopped = None;
                    }
                    Err(e) => self.stopped = Some(format!("{}: {e}", self.renderer.label)),
                }
            }
            Err(e) => self.stopped = Some(e),
        }
    }

    /// Show `frame`. Its depth is measured from the camera it was drawn
    /// from, which may not be the last one sent; `now` (the view's own
    /// camera, as `live_view` gives it) stands in for one no longer known.
    fn take_picture(&mut self, frame: LiveFrame, now: (LiveView, bool, f32), own_sky: bool) {
        self.poses.picture_came(frame.scene_seq);
        let (perspective, near_or_range) = self
            .sent_views
            .picture_came(frame.view_seq)
            .map_or((now.1, now.2), |sent| {
                (sent.perspective, sent.near_or_range)
            });
        self.finished = frame.converged;
        self.picture = Some(ViewportPicture {
            key: frame.sequence,
            pixel_size: STRETCHED,
            hide_overlays: false,
            width: frame.width,
            height: frame.height,
            rgba: Arc::new(frame.rgba),
            depth: (!frame.depth.is_empty()).then(|| Arc::new(frame.depth)),
            perspective,
            near_or_range,
            own_sky,
            light: None,
        });
    }

    /// End the session. That waits for the renderer to leave: off the UI
    /// thread.
    fn end_session(&mut self) {
        self.jobs = None;
        if let Some(session) = self.session.take() {
            let _ = std::thread::Builder::new()
                .name("storm-stop".into())
                .spawn(move || drop(session));
        }
    }

    /// Take in a picture that came (see [`Self::take_picture`]) and what the
    /// renderer says. Returns how soon to look again; `watched` while the
    /// progress line is shown.
    fn look_for_picture(
        &mut self,
        now: Instant,
        camera: (LiveView, bool, f32),
        own_sky: bool,
        watched: bool,
    ) -> Option<Duration> {
        let frame = self.session.as_ref().and_then(|session| {
            let session = session.try_lock().ok()?;
            self.progress.heard(session.status());
            session.take_frame()
        });
        if let Some(frame) = frame {
            self.last_activity = now;
            self.take_picture(frame, camera, own_sky);
        }
        if self.baking.load(Ordering::Relaxed) {
            self.last_activity = now;
        }
        self.poses.update();
        let finished = self.finished
            && self.sent_views.caught_up()
            && self.poses.caught_up()
            && !self.baking.load(Ordering::Relaxed);
        self.progress.finished(now, finished);
        self.look_again(now, watched)
    }

    /// How soon to look for a picture again: they come in on their own
    /// while the renderer starts and for a while after each change or
    /// picture (textures loading bring more), then the view rests. A shown
    /// progress line keeps it looking, slowly, until the picture is finished.
    fn look_again(&self, now: Instant, watched: bool) -> Option<Duration> {
        self.session.as_ref()?;
        if self.picture.is_none() || now.duration_since(self.last_activity) < LOOK_FOR {
            return Some(Duration::from_millis(16));
        }
        let own_pictures = self.renderer.live_command.is_some() && !self.finished;
        (own_pictures || watched && !self.progress.is_finished()).then_some(LOOK_SLOWLY)
    }

    /// The session's notes and status for the corner label.
    fn status(&self) -> (String, Vec<String>) {
        let Some(session) = &self.session else {
            return (String::new(), Vec::new());
        };
        match session.try_lock() {
            Ok(s) => (s.status(), s.notes()),
            Err(_) => (String::new(), Vec::new()),
        }
    }
}

impl Drop for StormView {
    fn drop(&mut self) {
        self.end_session();
    }
}

/// Builds each job's snapshot and sends it (only what changed) to the
/// helper; jobs that queued up meanwhile are skipped for the newest, and one
/// whose materials needed pictures baked is sent again with them. Each job
/// sent is recorded in `sent` with its scene edit number, before the
/// session is let go, so no picture of it can be taken unrecorded.
fn build_snapshots(
    jobs: mpsc::Receiver<Job>,
    renderer: &KitRenderer,
    session: Arc<Mutex<LiveSession>>,
    errors: Arc<Mutex<Option<String>>>,
    sent: super::storm_pose::SentList,
    baking: Arc<AtomicBool>,
) {
    operandi_cycles::live_snapshots::run(jobs, &baking, Job::snapshot, |job, _, built| {
        let result = built.and_then(|snapshot| {
            let mut session = session.lock().unwrap_or_else(|e| e.into_inner());
            session.set_settings(renderer, &job.scene.render);
            session.send_scene(snapshot)?;
            let display = Arc::clone(&job.display);
            super::storm_pose::record(&sent, job.number, session.scene_seq(), display);
            Ok(())
        });
        *errors.lock().unwrap_or_else(|e| e.into_inner()) = result.err();
    });
}

/// Sends the newest job's scene to a kit that reads it itself, recorded as
/// `build_snapshots` does.
fn send_documents(
    jobs: mpsc::Receiver<Job>,
    renderer: &KitRenderer,
    session: &Mutex<LiveSession>,
    sent: &super::storm_pose::SentList,
) {
    while let Ok(first) = jobs.recv() {
        let job = jobs.try_iter().last().unwrap_or(first);
        let mut session = session.lock().unwrap_or_else(|e| e.into_inner());
        session.set_settings(renderer, &job.scene.render);
        session.send_document(job.scene);
        super::storm_pose::record(sent, job.number, session.scene_seq(), job.display);
    }
}

/// Live renderer sessions keyed to their 3D views.
#[derive(Default)]
pub(crate) struct LiveViews {
    views: BTreeMap<u32, StormView>,
    pub(crate) cycles: Option<super::cycles_view::CyclesView>,
}

impl LiveViews {
    pub(crate) fn is_on(&self, view: u32) -> bool {
        self.views.contains_key(&view)
    }
    /// The views in the mode (tests and the frame-time probe).
    #[cfg(all(test, unix))]
    pub(crate) fn len(&self) -> usize {
        self.views.len()
    }
    /// `view`'s progress line, once its live renderer (a kit's or Cycles)
    /// draws. Until then its message at the bottom centre says the same.
    pub(crate) fn progress_line(&self, view: u32) -> Option<String> {
        if let Some(cycles) = self.cycles.as_ref().filter(|c| c.view == view) {
            return cycles.progress_line();
        }
        let v = self.views.get(&view)?;
        (v.picture.as_ref()).filter(|_| v.stopped.is_none())?;
        v.progress.line(&short_label(&v.renderer), Instant::now())
    }
    /// Why `view`'s helper isn't running, if it stopped.
    #[cfg(test)]
    pub(crate) fn stopped(&self, view: u32) -> Option<String> {
        self.views.get(&view).and_then(|v| v.stopped.clone())
    }
    /// Whether `view`'s helper is running.
    #[cfg(all(test, unix))]
    pub(crate) fn running(&self, view: u32) -> bool {
        self.views.get(&view).is_some_and(|v| v.session.is_some())
    }
    /// What `view` shows.
    #[cfg(all(test, unix, feature = "python"))]
    pub(crate) fn picture(&self, view: u32) -> Option<&ViewportPicture> {
        self.views.get(&view)?.picture.as_ref()
    }
    /// The picture `view` shows (the frame-time probe).
    #[cfg(test)]
    pub(crate) fn picture_key(&self, view: u32) -> Option<u64> {
        self.views
            .get(&view)
            .and_then(|v| v.picture.as_ref().map(|p| p.key))
    }
}

/// A view's size in the pixels a live renderer draws it at.
pub(crate) fn live_view_pixels(ctx: &egui::Context, r: Rect) -> [u32; 2] {
    let scale = ctx.pixels_per_point();
    [r.width(), r.height()].map(|side| (side * scale).round() as u32)
}

/// The picture a helper draws with `live`.
fn picture_of(live: &LiveView) -> operandi_cycles::Picture {
    let [eye, right, up, forward] =
        [live.eye, live.right, live.up, live.forward].map(glam::DVec3::from);
    let half = live.half[1];
    let mut view = operandi_cycles::View::perspective(eye, right, up, forward, half);
    view.orthographic = live.orthographic.then_some(half);
    operandi_cycles::Picture {
        view,
        width: live.width,
        height: live.height,
    }
}

/// The helper's camera for `camera` seen in a view of `pixels`, and the
/// depth mapping the view's own shader uses (`camera_uniform`).
pub(crate) fn live_view(camera: &Camera, r: Rect, pixels: [u32; 2]) -> (LiveView, bool, f32) {
    let (eye, right, up, forward) = camera.basis();
    let (w, h) = (f64::from(r.width()), f64::from(r.height()));
    let lens = camera.lens;
    let perspective = camera.view == ViewKind::Perspective;
    let v = |d: glam::DVec3| [d.x, d.y, d.z];
    // As in `camera_uniform`: what 2D Pan/Zoom slides the picture by.
    let slid = camera.view_shift();
    let shift = [2. * slid.x * h / w, 2. * slid.y];
    if perspective {
        // camera_uniform: x and y scale by sx = 2 h lens / w and sy = 2 lens
        // at unit depth, so the half tangents are their inverses.
        let near = camera.near();
        let view = LiveView {
            width: pixels[0],
            height: pixels[1],
            eye: v(eye),
            right: v(right),
            up: v(up),
            forward: v(forward),
            orthographic: false,
            half: [w / (2. * h * lens), 1. / (2. * lens)],
            shift,
            near,
            far: 0.,
        };
        (view, true, near as f32)
    } else {
        // Orthographic: depth is (z + offset) / range from the eye, so the
        // helper's eye sits `offset` behind it and its far clip is `range`.
        let (offset, range) = camera.ortho_depth();
        let view = LiveView {
            width: pixels[0],
            height: pixels[1],
            eye: v(eye - forward * offset),
            right: v(right),
            up: v(up),
            forward: v(forward),
            orthographic: true,
            half: [
                camera.distance * w / (2. * h * lens),
                camera.distance / (2. * lens),
            ],
            shift,
            near: range * 1e-6,
            far: range,
        };
        (view, false, range as f32)
    }
}

impl Operandi {
    /// Whether `view` shows a live kit renderer's picture.
    pub(crate) fn storm_on(&self, view: u32) -> bool {
        self.storm_views.is_on(view)
    }

    /// The id of the kit renderer drawing `view`, if one is.
    pub(crate) fn live_renderer_of(&self, view: u32) -> Option<&str> {
        self.storm_views
            .views
            .get(&view)
            .map(|v| v.renderer.id.as_str())
    }

    /// The scene `view` draws its selection wire, points and selected
    /// polygons from while Storm's picture is behind the scene: the
    /// picture's own, so they stay on its surfaces (#1229, provisional).
    pub(crate) fn storm_pose(&self, view: u32) -> Option<operandi_core::Scene> {
        let v = self.storm_views.views.get(&view)?;
        v.picture.as_ref()?;
        v.poses.behind(&self.editor.scene)
    }

    /// The camera Storm's picture in the view being drawn was made with,
    /// while the view's own has moved on: everything drawn over the
    /// picture goes through it, so the wire turns with the model. `None`
    /// once they agree, and when the helper has stopped (its last picture
    /// must not hold the view still).
    pub(crate) fn storm_camera(&self, r: Rect, pixels: [u32; 2]) -> Option<Camera> {
        let v = self.storm_views.views.get(&self.drawing_view)?;
        v.session.as_ref()?;
        v.picture.as_ref()?;
        let (live, ..) = live_view(&self.camera, r, pixels);
        v.sent_views.behind(&live).cloned()
    }

    /// Turn the active view's Storm mode on or off (`operandi.view.hydra`).
    /// Returns false, with the status line saying why, when Storm can't
    /// run here.
    pub(crate) fn set_storm(&mut self, on: bool) -> bool {
        if on {
            self.set_live_renderer(RENDERER)
        } else {
            self.stop_live_renderer();
            true
        }
    }

    /// The active view stops drawing with a kit renderer and goes back to
    /// its shading style.
    pub(crate) fn stop_live_renderer(&mut self) {
        let view = self.active_view;
        if self.storm_views.views.remove(&view).is_some() {
            if let Some(gpu) = &mut self.viewport_gpu {
                gpu.forget_storm(view);
            }
            self.status = format!(
                "Shading style: {}",
                self.display.settings.active.style.label()
            );
        }
    }

    /// Draw the active view live with the kit renderer `id` (the Display
    /// menu and `operandi.view.hydra renderer:`), in place of any other.
    /// Returns false, with the status line saying why, when it can't run
    /// here.
    pub(crate) fn set_live_renderer(&mut self, id: &str) -> bool {
        let view = self.active_view;
        let Some(renderer) = live_renderer(id) else {
            self.status = if id == RENDERER {
                "Storm needs the Hydra kit, on, on a computer it runs on (the Mac for now)".into()
            } else {
                format!(
                    "{} can't draw a view here: it needs its kit on, and live = true with a helper for this computer or a live_command in its kit.toml",
                    kit_render::label_of(id)
                )
            };
            return false;
        };
        self.stop_cycles_view(view);
        if self.live_renderer_of(view).is_some_and(|old| old != id) {
            self.stop_live_renderer();
        }
        let label = short_label(&renderer);
        self.storm_views
            .views
            .entry(view)
            .or_insert_with(|| StormView::new(renderer, self.display.settings.active.style));
        self.status = format!("Shading style: {label}");
        true
    }

    /// Start `view`'s helper again after it stopped.
    pub(crate) fn restart_storm(&mut self, view: u32) {
        if let Some(v) = self.storm_views.views.get_mut(&view) {
            v.end_session();
            v.stopped = None;
            v.start(&self.render.kit_frames.live(&v.renderer));
        }
    }

    /// Storm draws the scene's environment as its sky. It shows only when
    /// the view's Background is Environment (Quality sets it, Performance doesn't);
    /// otherwise the view's own background shows behind Storm's surfaces,
    /// as in every other style (Jason 2026-12-21).
    fn storm_shows_own_sky(&self, view: u32) -> bool {
        let display = if view == self.active_view {
            Some(&self.display)
        } else {
            self.displays.get(&view)
        };
        display.is_some_and(|d| {
            d.settings.drawing.background == crate::view_display::Background::Environment
        })
    }

    /// Once per frame for the view being drawn: send its camera and any
    /// scene change, take in a new picture, and return the one to show.
    /// `r` is the view's rect in points, `pixels` its size in pixels.
    pub(crate) fn storm_frame(
        &mut self,
        ctx: &egui::Context,
        view: u32,
        r: Rect,
        pixels: [u32; 2],
    ) -> Option<ViewportPicture> {
        // Views that closed, or a kit turned off, end their sessions.
        if self.storm_views.views.is_empty() {
            return None;
        }
        // (The layout is lent out while views draw, so the views still
        // open are the ones with a camera: the active view's, and the
        // others' kept in `cameras`.)
        let (active, cameras) = (self.active_view, &self.cameras);
        self.storm_views
            .views
            .retain(|k, _| *k == active || cameras.contains_key(k));
        // A view whose renderer's kit was turned off or removed goes back
        // to its shading style.
        let live = live_renderers();
        let gone: Vec<u32> = self
            .storm_views
            .views
            .iter()
            .filter(|(_, v)| !live.iter().any(|r| r.id == v.renderer.id))
            .map(|(k, _)| *k)
            .collect();
        for k in gone {
            self.storm_views.views.remove(&k);
            if let Some(gpu) = &mut self.viewport_gpu {
                gpu.forget_storm(k);
            }
        }
        let (camera, style) = if view == self.active_view {
            (
                self.camera.clone(),
                Some(self.display.settings.active.style),
            )
        } else {
            (
                self.cameras
                    .get(&view)
                    .cloned()
                    .unwrap_or_else(|| self.camera.clone()),
                self.displays.get(&view).map(|d| d.settings.active.style),
            )
        };
        // Another style was chosen some other way than the Display menu.
        if style.is_some_and(|st| {
            self.storm_views
                .views
                .get(&view)
                .is_some_and(|v| v.style != st)
        }) {
            self.storm_views.views.remove(&view);
            if let Some(gpu) = &mut self.viewport_gpu {
                gpu.forget_storm(view);
            }
            return None;
        }
        let now = Instant::now();
        let check = !self.paint_stroke_running()
            && self
                .storm_views
                .views
                .get(&view)?
                .last_check
                .is_none_or(|t| now.duration_since(t) >= SCENE_CHECK);
        // The evaluated scene, only when it is time to look for changes.
        let scene = check.then(|| {
            self.editor
                .evaluated(operandi_core::evaluate::Purpose::Display {
                    base_edit: self.editor.base_edit,
                })
                .into_owned()
        });
        if ctx.data_mut(|d| d.remove_temp::<bool>(restart_id(view))) == Some(true) {
            self.restart_storm(view);
        }
        let own_sky = self.storm_shows_own_sky(view);
        let v = self.storm_views.views.get_mut(&view)?;
        if v.session.is_none() && v.stopped.is_none() {
            v.start(&self.render.kit_frames.live(&v.renderer));
        }
        if let Some(session) = v.session.clone() {
            if let Ok(mut s) = session.try_lock() {
                if let LiveState::Exited(why) = s.state() {
                    v.stopped = Some(why);
                } else {
                    let (live, perspective, near_or_range) = live_view(&camera, r, pixels);
                    if s.send_view(&live) {
                        v.last_activity = now;
                        v.progress.changed(now);
                        v.sent_views.record(SentView {
                            seq: s.view_seq(),
                            camera: camera.clone(),
                            live,
                            perspective,
                            near_or_range,
                        });
                    }
                }
            }
            if let Some(err) = v
                .build_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                v.stopped = Some(err);
            }
            if v.stopped.is_some() {
                // This frame's hold on it goes first, so it never ends here.
                drop(session);
                v.end_session();
            }
        }
        if let Some(mut scene) = scene {
            // Snapshots read the selected renderer's settings. Select the
            // live kit on this evaluated copy only, before comparing it.
            scene.render.renderer.clone_from(&v.renderer.id);
            v.last_check = Some(now);
            let whole = picture_of(&live_view(&camera, r, pixels).0);
            let picture = whole.matters_to(&scene);
            let changed = picture != v.last_picture
                || (v.last_scene.as_ref())
                    .is_none_or(|old| crate::preview::renders_differently(old, &scene));
            v.poses.moving = changed;
            if changed && let Some(jobs) = &v.jobs {
                // A kit that reads the scene itself gets it evaluated then.
                let drawn = if v.renderer.reads_snapshot {
                    &scene
                } else {
                    &self.editor.scene
                };
                let job = Job {
                    renderer_displacement: v.renderer.renderer_displacement,
                    scene: self.painting.files.view_scene(&self.editor, drawn),
                    view: whole.view,
                    size: pixels,
                    number: v.poses.next_job(),
                    display: Arc::new(self.editor.scene.clone()),
                };
                if jobs.send(job).is_ok() {
                    v.last_activity = now;
                    v.progress.changed(now);
                    v.last_scene = Some(scene);
                    v.last_picture = picture;
                    v.poses.queued += 1;
                }
            }
        }
        let watched = self.defaults_preferences.overlays.live_renderer_progress;
        let live = live_view(&camera, r, pixels);
        if let Some(soon) = v.look_for_picture(now, live, own_sky, watched) {
            ctx.request_repaint_after(soon);
        }
        v.picture.clone()
    }

    /// The view's label: at the bottom centre Storm's status while it
    /// starts, or that it stopped (why on hover) and a Restart button; in
    /// the lower-left corner, beside the plane widget, its name once it
    /// draws (notes on hover).
    pub(crate) fn draw_storm_status(&self, ui: &mut Ui, view: u32, r: Rect) {
        let Some(v) = self.storm_views.views.get(&view) else {
            return;
        };
        let label = short_label(&v.renderer);
        if let Some(why) = v.stopped.clone() {
            let beside = RESTART_GAP + RESTART_SIZE.x;
            let shown = status_message(ui, r, format!("{label} stopped"), STOPPED_COLOR, beside);
            let id = ui.id().with(("storm-stopped", view));
            ui.interact(shown, id, egui::Sense::hover())
                .on_hover_text(why);
            let corner = pos2(
                shown.right() + RESTART_GAP,
                shown.center().y - RESTART_SIZE.y / 2.,
            );
            let button = Rect::from_min_size(corner, RESTART_SIZE);
            if ui
                .put(button, egui::Button::new("Restart").small())
                .on_hover_text(format!("Start {label} again for this view"))
                .clicked()
            {
                // Started on the next frame (`storm_frame`), outside the
                // view's drawing.
                ui.ctx().data_mut(|d| d.insert_temp(restart_id(view), true));
            }
            return;
        }
        let (status, notes) = v.status();
        let shown = if v.picture.is_none() {
            let waited = v.started.elapsed().as_secs();
            let text = if status.is_empty() {
                format!("{label}: drawing the first picture… {waited} s")
            } else {
                format!("{label}: {status}… {waited} s")
            };
            status_message(ui, r, text, crate::theme::text(), 0.)
        } else {
            ui.painter_at(r).text(
                self.renderer_name_origin(r),
                Align2::LEFT_BOTTOM,
                &label,
                FontId::proportional(STATUS_FONT_SIZE),
                crate::theme::text(),
            )
        };
        let tip = if notes.is_empty() {
            format!(
                "Drawn by {}. Selection and handles are Operandi's own.",
                v.renderer.label
            )
        } else {
            format!(
                "Drawn by {}. What it can't draw:\n• {}",
                v.renderer.label,
                notes.join("\n• ")
            )
        };
        let id = ui.id().with(("storm-status", view));
        ui.interact(shown, id, egui::Sense::hover())
            .on_hover_text(tip);
    }
}

/// Draws a message at the bottom centre of view `r`, where a Cycles view's
/// status sits too, with `beside` free to its right for a button that
/// belongs to it. Returns the text's place.
fn status_message(ui: &Ui, r: Rect, text: String, color: Color32, beside: f32) -> Rect {
    let painter = ui.painter_at(r);
    let wrap = (status_wrap_width(r) - beside).max(1.);
    let galley = painter.layout(text, FontId::proportional(STATUS_FONT_SIZE), color, wrap);
    let at = status_origin(r, galley.size() + vec2(beside, 0.));
    let shown = Rect::from_min_size(at, galley.size());
    painter.galley(at, galley, color);
    shown
}
