//! A single live Cycles viewport. The raster view stays in charge of input
//! and depth. One live Cycles session per view keeps rendering, as in
//! Blender's viewport: a camera, size, setting or scene change restarts its
//! sampling (`live_worker.rs`). Cycles starts each restart at its own
//! coarse resolution and refines it, denoising from the Denoise Start
//! Sample on, until the picture converges.
use super::cycles_view_settings::{self, Navigation, Quality, UNAVAILABLE};
use super::preview::{self, Effect, Lut, Request};
use super::preview_ui::SETTLE;
use crate::commands::command_handlers::{Commands, on_word, on_words};
use crate::graphics::reuse_light::{self, LivePixels, PictureCamera};
use crate::graphics::storm_gpu::{LiveLight, ViewportPicture};
use crate::{Camera, Operandi, camera::View};
use eframe::egui::{self, FontId, Pos2, Rect, Ui, Vec2, pos2};
use live_worker::{Job, LiveWorker};
use operandi_core::Scene;
use operandi_core::command_runtime::CommandState;
use operandi_core::evaluate::Purpose;
use operandi_cycles::live::LivePicture;
use std::borrow::Cow;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "cycles"))]
mod benchmark;
mod live_worker;
mod plain;
#[cfg(test)]
mod selection_fill_tests;

pub(crate) const COMMAND: &str = "operandi.view.cycles";
/// The key's command: off, full, plain materials, off (SC-AUDIT-4).
pub(crate) const STEP_ACTION: &str = "Ray-Traced View";
const PERSPECTIVE_ONLY: &str = "Cycles viewport preview needs a Perspective view";
const PREPARING: &str = "Cycles is preparing the viewport preview…";
const FIRST_START: &str =
    "The first start on a Mac, or the first after an update, can take a few minutes.";
// A usual first picture arrives sooner than this, even in a heavy scene.
const LONG_WAIT: Duration = Duration::from_secs(5);
/// Status text in a Cycles, Storm or other live view.
const STATUS_INSET: f32 = 10.;
pub(crate) const STATUS_FONT_SIZE: f32 = 12.;
// Match the largest viewport texture the graphics path allocates.
const MAX_RENDER_SIZE: u32 = 8192;
// Only restart for a scene edit while dragging when the last mesh export
// (on the worker) fits this; slower scenes wait until the edit settles.
const LIVE_EXPORT_BUDGET: Duration = Duration::from_millis(50);
// During an edit the last picture stays up until the next one arrives. One
// this far behind the edit makes way for the regular shading, which always
// shows the mesh as it is.
const EDIT_LAG: Duration = Duration::from_millis(300);
// Pictures come back once Cycles makes one this fast. A drag shows a
// picture up to two of these behind.
const LIVE_EDIT_PICTURE: Duration = Duration::from_millis(150);
// The worker takes the newest request once it has handed over the last.
const WORKER_POLL: Duration = Duration::from_millis(4);
// Pictures of these many recent restarts can still arrive.
const KEPT_JOBS: usize = 8;
// While the camera moves, the next pose waits for a picture of the last
// one: a restart cancels the sample in flight, so restarting on every
// frame would show no picture until the camera stops. Past this wait the
// view moves on anyway (a picture lost to an error).
const PICTURE_WAIT: Duration = Duration::from_secs(1);
// Auto on a graphics card: our own navigation sizes (faster there than
// Cycles' start resolution, which waits for its finer passes between
// poses). Start an orbit coarse enough to deliver its first pose quickly.
const INITIAL_DIVIDER: u32 = 32;
const FINEST_DIVIDER: u32 = 2;
const COARSEST_DIVIDER: u32 = 64;
// Auto favors a readable image over reaching its frame-time target. Match
// Blender's 128-rendered-pixel goal on the long axis of the viewport.
const MIN_AUTO_LONG_AXIS: u32 = 128;
// Target 35–60 Hz: never slower than the old viewport's ~35 pictures per
// second, with room above a 16.7 ms refresh to add detail on fast cards.
const TARGET_FRAME: Duration = Duration::from_millis(22);
const SLOW_FRAME: Duration = Duration::from_millis(28);
const FAST_FRAME: Duration = Duration::from_millis(17);

fn navigation_divider(divider: u32, elapsed: Duration) -> u32 {
    if (FAST_FRAME..=SLOW_FRAME).contains(&elapsed) {
        return divider;
    }
    // Cost scales with the number of traced pixels. Both axes change, so
    // use the square root and an integer block size to avoid oscillating
    // between two power-of-two sizes on either side of the budget.
    let ratio = (elapsed.as_secs_f64() / TARGET_FRAME.as_secs_f64()).sqrt();
    let next = f64::from(divider) * ratio;
    let next = if elapsed > SLOW_FRAME {
        next.ceil()
    } else {
        next.floor()
    };
    (next as u32).clamp(FINEST_DIVIDER, COARSEST_DIVIDER)
}

fn auto_divider_limit(request: &Request) -> u32 {
    (request.width.max(request.height) / MIN_AUTO_LONG_AXIS).clamp(1, COARSEST_DIVIDER)
}

// Render complete square blocks. Extend the frustum to the right and bottom
// so cropping the partial edge blocks leaves the visible camera rays in place.
fn block_request(mut request: Request, divider: u32) -> Request {
    let [width, height] = [request.width, request.height];
    request.width = width.div_ceil(divider);
    request.height = height.div_ceil(divider);
    let padded_width = f64::from(request.width * divider);
    let padded_height = f64::from(request.height * divider);
    let x = f64::from(width) / padded_width;
    let y = f64::from(height) / padded_height;
    request.view.half_height_tan /= y;
    request.view.shift = [
        request.view.shift[0] * x + (1. - x),
        request.view.shift[1] * y - (1. - y),
    ];
    request
}

#[derive(Clone, Debug, PartialEq)]
struct ViewRequest {
    preview: Request,
    quality: Quality,
    /// Plain materials and hard shadows (`plain.rs`).
    plain: bool,
}

impl ViewRequest {
    /// A picture of this request can stay up until one of `next` arrives,
    /// if the scene is the same or changed only a moment ago.
    fn picture_fits(&self, next: &Self) -> bool {
        self.plain == next.plain
            && self.preview.width == next.preview.width
            && self.preview.height == next.preview.height
    }

    /// The two differ in nothing but the camera's place and angle.
    fn shares_light_with(&self, next: &Self) -> bool {
        let mut moved = self.clone();
        moved.preview.view = next.preview.view;
        // How coarse the moving pictures are changes no light.
        moved.quality.navigation = next.quality.navigation;
        moved == *next
    }

    #[cfg(test)]
    fn settings(&self, scene: &Scene) -> operandi_cycles::Settings {
        self.settings_lit(scene, &operandi_cycles::SceneLighting::of(scene))
    }

    /// Cycles settings, with `scene`'s lighting worked out earlier.
    fn settings_lit(
        &self,
        scene: &Scene,
        lighting: &operandi_cycles::SceneLighting,
    ) -> operandi_cycles::Settings {
        let mut settings = self.preview.settings_lit(scene, lighting);
        self.quality.apply(&mut settings);
        if self.plain {
            plain::plain_light(&mut settings);
        }
        settings
    }

    /// The request as the live session gets it on this device. On the
    /// processor Cycles' live denoise runs after every update from the
    /// start sample on (each a whole-view denoise), which finished ~1 s
    /// later than the old viewport: there it denoises once, at the end.
    fn for_device(&self, on_gpu: bool) -> Self {
        let mut request = self.clone();
        if !on_gpu {
            request.quality.denoise_start_sample = request
                .quality
                .denoise_start_sample
                .max(request.preview.samples);
        }
        request
    }

    /// What the live session renders for this request now: the request
    /// itself, or while navigating with a fixed Navigation Resolution (or
    /// Auto on a graphics card, `gpu_divider`), its blocks at that size
    /// (UIC-170). Also the block size and whether Cycles must keep the
    /// size (no start resolution of its own). Whether it keeps sizes never
    /// changes while the setting and device stay: changing it starts a
    /// new Cycles session.
    fn live(&self, moving: bool, editing: bool, gpu_divider: Option<u32>) -> (Self, u32, bool) {
        let auto = self.quality.navigation == Navigation::Auto;
        let fixed = !auto || gpu_divider.is_some();
        let divider = gpu_divider
            .unwrap_or(1)
            .min(auto_divider_limit(&self.preview));
        let block = if moving && !editing {
            self.quality.navigation.divider(divider)
        } else {
            1
        };
        let mut live = self.clone();
        if block > 1 {
            live.preview = block_request(live.preview, block);
            // One undenoised sample per pose: Cycles then stops, so the
            // next pose restarts at once instead of waiting for further
            // samples of a pose already left behind.
            live.preview.samples = 1;
            live.preview.denoise = false;
        } else if editing {
            // See `CyclesView::editing`. One sample is enough to denoise,
            // and Cycles then stops for the next change.
            live.quality.denoise_start_sample = 1;
            if moving {
                live.preview.samples = 1;
            }
        }
        (live, block, fixed)
    }
}

/// Whether `new` moves or reshapes a mesh of `old`, rather than changing how
/// it looks or is lit.
fn shape_changed(old: &Scene, new: &Scene) -> bool {
    let same_shape = |a: &operandi_core::Mesh, b: &operandi_core::Mesh| {
        // A material can sit on the polygons, so they may differ.
        a.vertices == b.vertices && a.faces.len() == b.faces.len() && a.attributes == b.attributes
    };
    old.time != new.time
        || old.items.len() != new.items.len()
        || old.items.iter().zip(new.items.iter()).any(|(a, b)| {
            let lights = b.light.is_some() || b.environment.is_some();
            a.id != b.id
                || (a.transform != b.transform && !lights && b.texture.is_none())
                || (a.mesh != b.mesh && !same_shape(&a.mesh, &b.mesh))
        })
}

fn capped_scene(scene: &Scene, cap: u8) -> Cow<'_, Scene> {
    use operandi_core::subdivision::{MAX_LEVEL, has_smooth};
    if cap == MAX_LEVEL {
        return Cow::Borrowed(scene);
    }
    // Export the simplified mesh and mesh light prototypes from a temporary
    // copy. Raster overlays, editing, Preview and final renders keep their levels.
    let mut scene = scene.clone();
    for item in scene
        .items
        .iter_mut()
        .filter(|item| item.is_mesh() && has_smooth(&item.mesh))
    {
        let s = item.subdivision.get_or_insert_with(Default::default);
        s.subdivision_level = s.subdivision_level.min(cap);
        s.catmull_clark_level = s.catmull_clark_level.min(cap);
        s.subdivision_render_level = s.subdivision_render_level.min(cap);
        s.catmull_clark_render_level = s.catmull_clark_render_level.min(cap);
    }
    Cow::Owned(scene)
}

#[derive(PartialEq)]
struct MeshKey {
    scene_serial: u64,
    render_subdivision: bool,
    subdivision_cap: u8,
    /// Set only when the meshes depend on it: curves so many pixels thick.
    picture: Option<operandi_cycles::Picture>,
}

pub(crate) fn register(registry: &mut Commands) {
    cycles_view_settings::register(registry);
    on_words(registry, &[COMMAND], |app, call| match on_word(call.rest) {
        Ok(on) => app.set_cycles_view(on.unwrap_or(!app.cycles_on(app.active_view))),
        Err(error) => app.status = error,
    });
    on_words(registry, &[STEP_ACTION], |app, _| app.step_cycles_view());
    for command in [COMMAND, STEP_ACTION] {
        registry
            .answer(command, |app, _| {
                if operandi_cycles::available() {
                    CommandState::lit(app.cycles_on(app.active_view))
                } else {
                    CommandState::unless(Some(UNAVAILABLE))
                }
            })
            .expect("Cycles viewport command is registered");
    }
}

/// A request handed to the live session: what it rendered, at what block
/// size, and (once the session took it) its generation.
#[derive(Clone, Debug)]
struct SentJob {
    id: u64,
    generation: Option<u64>,
    request: ViewRequest,
    /// What the view asked for when this was sent (the full-size request).
    wanted: ViewRequest,
    block: u32,
    sent_at: Instant,
    /// Pictures of jobs with the same one differ only in the camera, so
    /// they can share light (reuse_light.rs).
    light_epoch: u64,
}

pub(crate) struct CyclesView {
    pub(crate) view: u32,
    /// The view shows plain materials (`plain.rs`).
    plain: bool,
    worker: Option<LiveWorker>,
    evaluated: Option<(u64, Arc<Scene>)>,
    last_scene: Option<Scene>,
    scene_serial: u64,
    // The latest request and when it last changed.
    wanted: Option<(ViewRequest, Instant)>,
    // The camera or an edit is moving: within SETTLE of the last change.
    motion: bool,
    // The last change was to a shape, not to the camera, a material or a
    // light. Pictures of it are at full size and denoised only, with the
    // wire and selection drawn over them: in coarse blocks or raw grain
    // nobody can see what they are editing (Jason, 2026-12-31).
    editing: bool,
    // The last new scene (`scene_serial`) changed a shape.
    shape_changed: bool,
    // The oldest scene change the shown picture may lack.
    unshown_edit: Option<Instant>,
    // Cycles fell behind an edit: the regular shading shows edits until a
    // picture comes quickly again (the first after a start can be slow).
    edits_lag: bool,
    sent: Vec<SentJob>,
    next_job: u64,
    light_epoch: u64,
    // Pictures of jobs before this one are dropped (scene or size changed).
    first_job: u64,
    // The newest job a picture was shown from.
    pictured_job: u64,
    // A picture whose restart the worker hasn't reported yet.
    held: Option<LivePicture>,
    picture: Option<ViewportPicture>,
    // The restart the shown picture came from.
    picture_generation: Option<u64>,
    picture_current: bool,
    // The current picture converged (Cycles stopped adding samples).
    finished: bool,
    next_key: u64,
    error: Option<String>,
    export_time: Duration,
    // The live session renders on a graphics card (its last report).
    gpu: bool,
    // Benchmark only: our own Auto block sizes on the processor too.
    #[cfg(test)]
    blocks_on_cpu: bool,
    // Benchmark only: off shows every picture as it came.
    #[cfg(test)]
    reuses_light: bool,
    // Auto navigation's block size on a graphics card.
    divider: u32,
    note: Option<&'static str>,
    // What the view's progress line says.
    progress: super::live_progress::Progress,
}

impl CyclesView {
    fn new(view: u32) -> Self {
        Self {
            view,
            plain: false,
            worker: None,
            evaluated: None,
            last_scene: None,
            scene_serial: 0,
            wanted: None,
            motion: false,
            editing: false,
            shape_changed: false,
            unshown_edit: None,
            edits_lag: false,
            sent: Vec::new(),
            next_job: 1,
            light_epoch: 0,
            first_job: 1,
            pictured_job: 0,
            held: None,
            picture: None,
            picture_generation: None,
            picture_current: false,
            finished: false,
            next_key: 0,
            error: None,
            export_time: Duration::ZERO,
            gpu: false,
            #[cfg(test)]
            blocks_on_cpu: false,
            #[cfg(test)]
            reuses_light: true,
            divider: INITIAL_DIVIDER,
            note: None,
            progress: Default::default(),
        }
    }

    /// The view's progress line, once there is a picture.
    pub(super) fn progress_line(&self) -> Option<String> {
        self.picture.as_ref()?;
        self.progress.line("Cycles", Instant::now())
    }

    /// Stops the live render (perspective lost, a final render running...).
    fn suspend(&mut self, note: &'static str) {
        self.worker = None;
        self.sent.clear();
        self.held = None;
        self.first_job = self.next_job;
        self.picture = None;
        self.picture_generation = None;
        self.picture_current = false;
        self.finished = false;
        self.unshown_edit = None;
        self.motion = false;
        self.wanted = None;
        self.error = None;
        self.note = Some(note);
        self.progress = Default::default();
    }

    /// The number of the scene's current look: a new one after each change
    /// the picture shows. While a brush stroke goes on (`painting`) it
    /// stays, and the stroke counts once it ends.
    fn scene_serial(&mut self, scene: &Scene, painting: bool) -> u64 {
        if painting && self.last_scene.is_some() {
            return self.scene_serial;
        }
        let same_stamp = self
            .last_scene
            .as_ref()
            .is_some_and(|old| old.items.stamp() == scene.items.stamp());
        // A new stamp only says the items may have changed: the idle packer
        // takes one when it keeps a mesh open. Equal items restart nothing.
        let changed = self.last_scene.as_ref().is_none_or(|old| {
            old.items != scene.items
                || old.time != scene.time
                || old.animation != scene.animation
                || preview::render_settings_differ(old, scene)
        });
        if changed {
            self.shape_changed = self
                .last_scene
                .as_ref()
                .is_some_and(|old| shape_changed(old, scene));
            self.scene_serial += 1;
        }
        if changed || !same_stamp {
            self.last_scene = Some(scene.clone());
        }
        self.scene_serial
    }

    /// How long the view has waited for its first picture ever; `None` once
    /// it has shown one.
    fn first_wait(&self, now: Instant) -> Option<Duration> {
        let sent = self.sent.first().filter(|_| self.pictured_job == 0)?;
        Some(now.saturating_duration_since(sent.sent_at))
    }

    /// Render kernels loaded, of how many, while Cycles waits for them.
    fn kernels(&self) -> Option<(u32, u32)> {
        self.worker.as_ref()?.feed().progress().kernels
    }

    /// Shows plain or full materials. The pictures of the other kind go,
    /// as after a scene edit.
    fn set_plain(&mut self, plain: bool) {
        if self.plain != plain {
            self.plain = plain;
            self.last_scene = None;
        }
    }

    /// Notes the view's request for this frame. A size change or an edit
    /// too slow to follow drops the pictures of earlier requests, even
    /// ones on their way. A quick edit keeps them: dropping them left an
    /// empty view for as long as a drag kept changing the scene.
    fn update_request(&mut self, request: ViewRequest, now: Instant) {
        self.note = None;
        if let Some((old, _)) = &self.wanted {
            if *old == request {
                return;
            }
            let edited = old.preview.scene_serial != request.preview.scene_serial;
            let fits = old.picture_fits(&request);
            if !old.shares_light_with(&request) {
                self.light_epoch += 1;
            }
            let camera_changed = old.preview.view != request.preview.view;
            if edited || camera_changed {
                self.editing = edited && self.shape_changed;
            }
            let live_edit = self.export_time <= LIVE_EXPORT_BUDGET
                && (!self.editing || request.quality.denoise);
            let moving = if edited {
                live_edit
            } else {
                fits && camera_changed
            };
            if edited {
                self.unshown_edit.get_or_insert(now);
                let coarse = self.picture.as_ref().is_some_and(|p| p.pixel_size != 1);
                if self.edits_lag || (self.editing && coarse) {
                    self.picture = None;
                }
            }
            if !fits || (edited && !live_edit) {
                self.picture = None;
                self.held = None;
                self.first_job = self.next_job;
            }
            if moving && !self.motion {
                self.divider = INITIAL_DIVIDER;
            }
            self.motion = moving;
        }
        self.picture_current = false;
        self.finished = false;
        self.progress.changed(now);
        self.wanted = Some((request, now));
    }

    /// Hands an edit Cycles can't keep up with to the regular shading, so
    /// the mesh never looks frozen. Cycles goes on with the edit unseen, so
    /// it can take over again (`shows_edit`).
    fn drop_lagging_picture(&mut self, now: Instant, ctx: &egui::Context) {
        let Some(since) = self.unshown_edit.filter(|_| self.picture.is_some()) else {
            return;
        };
        let left = EDIT_LAG.saturating_sub(now.saturating_duration_since(since));
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        self.picture = None;
        self.edits_lag = true;
    }

    /// Whether `job`'s picture may show. Once Cycles fell behind an edit,
    /// only a picture that came quickly does, or one of the settled scene.
    fn shows_edit(&mut self, job: &SentJob, now: Instant) -> bool {
        if self.edits_lag && now.saturating_duration_since(job.sent_at) <= LIVE_EDIT_PICTURE {
            self.edits_lag = false;
        }
        !self.edits_lag || (!self.motion && self.is_of_this_scene(job))
    }

    fn is_of_this_scene(&self, job: &SentJob) -> bool {
        self.wanted.as_ref().is_some_and(|(wanted, _)| {
            wanted.preview.scene_serial == job.wanted.preview.scene_serial
        })
    }

    /// `job`'s picture is up: notes since when it lacks an edit.
    fn note_edit_shown(&mut self, job: &SentJob) {
        let current = self.is_of_this_scene(job);
        // Later edits came after the job was sent. A picture from before
        // the edit says nothing new.
        self.unshown_edit = self
            .unshown_edit
            .filter(|_| !current)
            .map(|since| since.max(job.sent_at));
    }

    /// The job to hand the live session now, if any: the newest request
    /// once the worker took the last one. Scene edits too slow to export
    /// while dragging wait until the edit settles.
    fn ready(&mut self, now: Instant, ctx: &egui::Context) -> Option<(ViewRequest, u32, bool)> {
        let (wanted, since) = self.wanted.clone()?;
        let remaining = SETTLE.saturating_sub(now.duration_since(since));
        if remaining.is_zero() {
            self.motion = false;
        } else {
            ctx.request_repaint_after(remaining);
        }
        let last = self.sent.last();
        let edited =
            last.is_none_or(|j| j.wanted.preview.scene_serial != wanted.preview.scene_serial);
        if edited && last.is_some() && !self.motion && !remaining.is_zero() {
            return None;
        }
        let (live, block, fixed) = wanted.live(
            self.motion,
            self.editing,
            self.own_blocks().then_some(self.divider),
        );
        if last.is_some_and(|j| j.request == live) {
            return None;
        }
        if self.motion && self.awaits_picture(now) {
            ctx.request_repaint_after(WORKER_POLL);
            return None;
        }
        if self.worker.as_ref().is_some_and(|worker| !worker.idle()) {
            ctx.request_repaint_after(WORKER_POLL);
            return None;
        }
        Some((live, block, fixed))
    }

    fn start(
        &mut self,
        editor: &operandi_core::Editor,
        files: &mut crate::painted_files::PaintedFiles,
        (request, block, fixed): (ViewRequest, u32, bool),
        ctx: &egui::Context,
    ) {
        let serial = request.preview.scene_serial;
        if self.evaluated.as_ref().is_none_or(|(s, _)| *s != serial) {
            let mut scene = editor.evaluated(Purpose::Final).into_owned();
            if request.plain {
                scene = plain::plain_scene(&scene);
            } else if let Err(e) = files.name_in(editor, &mut scene) {
                crate::log_ring::log_line!("Cycles view: {e}");
            }
            self.evaluated = Some((serial, Arc::new(scene)));
        }
        let scene = Arc::clone(&self.evaluated.as_ref().expect("evaluated above").1);
        let wanted = self.wanted.as_ref().expect("a request").0.clone();
        // Of the whole view: the blocks of a coarse moving picture are no
        // pixels of it.
        let picture = wanted.preview.picture().matters_to(&scene);
        let id = self.next_job;
        self.next_job += 1;
        let worker = self.worker.get_or_insert_with(|| {
            let ctx = ctx.clone();
            LiveWorker::new(move || ctx.request_repaint())
        });
        worker.send(Job {
            id,
            request: request.for_device(self.gpu),
            scene,
            picture,
            fixed_resolution: fixed,
        });
        self.sent.push(SentJob {
            id,
            generation: None,
            request,
            wanted,
            block,
            sent_at: Instant::now(),
            light_epoch: self.light_epoch,
        });
        let extra = self.sent.len().saturating_sub(KEPT_JOBS);
        self.sent.drain(..extra);
    }

    /// The last job sent has shown no picture yet (within PICTURE_WAIT).
    fn awaits_picture(&self, now: Instant) -> bool {
        self.sent.last().is_some_and(|job| {
            job.id > self.pictured_job
                && job.id >= self.first_job
                && now.saturating_duration_since(job.sent_at) < PICTURE_WAIT
        })
    }

    /// Auto navigation uses our own block sizes (a graphics card).
    fn own_blocks(&self) -> bool {
        #[cfg(test)]
        if self.blocks_on_cpu {
            return true;
        }
        self.gpu
    }

    fn take_picture(&mut self, ctx: &egui::Context, now: Instant) -> Option<ViewportPicture> {
        let Some(worker) = &self.worker else {
            return self.picture.clone();
        };
        let applied = worker.take_applied();
        for (id, generation) in applied.jobs {
            if let Some(job) = self.sent.iter_mut().find(|job| job.id == id) {
                job.generation = Some(generation);
            }
        }
        self.export_time = applied.export_time;
        if let Some(report) = &applied.report {
            self.gpu = report.used_gpu;
        }
        let progress = worker.feed().progress();
        self.error = applied.error.or(progress.error.clone());
        if let Some(picture) = worker.feed().take_picture() {
            self.held = Some(picture);
        }
        if let Some(picture) = self.held.take() {
            self.show(picture, ctx, now);
        }
        let current = self
            .picture_job()
            .is_some_and(|job| job.generation == Some(progress.generation) && self.is_wanted(job));
        self.finished = current && progress.done;
        if self.finished {
            self.drop_old_light();
        }
        let told = (self.sent.iter())
            .find(|job| job.generation == Some(progress.generation))
            .is_some_and(|job| self.is_wanted(job));
        if told && progress.samples_total > 0 {
            self.progress.heard(format!(
                "{} of {} samples",
                progress.samples_done, progress.samples_total
            ));
        }
        self.progress.finished(now, self.finished);
        self.picture.clone()
    }

    /// The job the shown picture belongs to.
    fn picture_job(&self) -> Option<&SentJob> {
        let generation = self.picture_generation?;
        self.sent
            .iter()
            .find(|job| job.generation == Some(generation))
    }

    fn is_wanted(&self, job: &SentJob) -> bool {
        self.wanted.as_ref().is_some_and(|(w, _)| *w == job.wanted) && job.block == 1
    }

    /// Shows `picture` if it belongs to a request the view still wants;
    /// holds it while the worker hasn't said which request it is.
    fn show(&mut self, picture: LivePicture, ctx: &egui::Context, now: Instant) {
        let Some(job) = self
            .sent
            .iter()
            .find(|job| job.generation == Some(picture.generation))
            .cloned()
        else {
            if self.sent.iter().any(|job| job.generation.is_none()) {
                self.held = Some(picture);
                ctx.request_repaint_after(WORKER_POLL);
            }
            return;
        };
        if job.id < self.first_job || picture.width == 0 || picture.height == 0 {
            return;
        }
        let view_width = job.wanted.preview.width;
        let first_of_job = self.picture_generation != Some(picture.generation);
        if self.own_blocks()
            && job.block > 1
            && first_of_job
            && job.wanted.quality.navigation == Navigation::Auto
        {
            // Adapt from the block size actually used, including the cap.
            self.divider = navigation_divider(job.block, now.duration_since(job.sent_at))
                .min(auto_divider_limit(&job.wanted.preview));
        }
        // Cycles' start resolution shrinks the whole frame; stretch it back.
        let stretch = (job.request.preview.width as f32 / picture.width as f32).round() as u32;
        self.next_key += 1;
        let coarse = picture.width != view_width;
        if self.editing && coarse && job.block == 1 {
            return; // Cycles' own start resolution: full size comes next.
        }
        self.pictured_job = self.pictured_job.max(job.id);
        if (self.editing && coarse) || !self.shows_edit(&job, now) {
            return;
        }
        self.note_edit_shown(&job);
        self.picture_generation = Some(picture.generation);
        self.picture_current = self.is_wanted(&job) && picture.width == view_width;
        let light = live_light(&job, &picture, self.gpu);
        #[cfg(test)]
        let light = light.filter(|_| self.reuses_light);
        // The graphics card turns reused light into display colours.
        let rgba = if light.is_some() {
            Vec::new()
        } else {
            preview::display_pixels(&picture.rgba, Effect::Shading, Lut::Srgb)
        };
        self.picture = Some(ViewportPicture {
            pixel_size: (job.block * stretch.max(1)).max(1),
            hide_overlays: false,
            key: self.next_key,
            width: picture.width,
            height: picture.height,
            rgba: Arc::new(rgba),
            light,
            depth: None,
            perspective: true,
            near_or_range: 0.,
            own_sky: true,
        });
    }

    /// The picture is finished: shows it as Cycles made it, with no light
    /// left from earlier ones.
    fn drop_old_light(&mut self) {
        if let Some(picture) = &mut self.picture
            && let Some(light) = &mut picture.light
            && !light.pixels.stands_alone()
        {
            light.pixels.worth = reuse_light::worth(0, false, true);
            self.next_key += 1;
            picture.key = self.next_key;
        }
    }

    fn hide_overlays(&self) -> bool {
        // Raster depth is at the current pose and full resolution. The
        // enlarged colour blocks can still cross its silhouette after settle.
        self.picture.as_ref().is_some_and(|frame| {
            let behind = !self.editing && (self.motion || !self.picture_current);
            behind || frame.pixel_size != 1
        })
    }

    fn displayed_picture(&self) -> Option<ViewportPicture> {
        let mut frame = self.picture.clone()?;
        frame.hide_overlays = self.hide_overlays();
        if let (Some(light), Some((wanted, _))) = (&mut frame.light, &self.wanted) {
            light.camera = picture_camera(&wanted.preview.view);
        }
        Some(frame)
    }
}

fn picture_camera(view: &operandi_cycles::View) -> PictureCamera {
    PictureCamera {
        eye: view.position,
        right: view.right,
        up: view.up,
        forward: view.forward,
        half_height_tan: view.half_height_tan,
    }
}

/// `picture` as one that shares light with the ones before it; `None`
/// when Cycles didn't say how far away its pixels are.
fn live_light(job: &SentJob, picture: &LivePicture, on_gpu: bool) -> Option<LiveLight> {
    use half::slice::HalfFloatSliceExt;
    let size = [picture.width, picture.height];
    if picture.distance.len() != size[0] as usize * size[1] as usize {
        return None;
    }
    let wanted = &job.wanted.preview;
    let view = [wanted.width, wanted.height];
    let texel = if job.block > 1 {
        // Our own blocks: whole ones, past the view's edge if need be.
        [job.block as f32; 2]
    } else {
        // Cycles' start resolution shrinks the whole frame.
        std::array::from_fn(|i| view[i] as f32 / size[i] as f32)
    };
    let mut light = vec![half::f16::ZERO; picture.rgba.len()];
    light.convert_from_f32_slice(&picture.rgba);
    let camera = picture_camera(&wanted.view);
    let quality = job.request.for_device(on_gpu).quality;
    let denoised = quality.denoise && picture.samples >= quality.denoise_start_sample;
    Some(LiveLight {
        pixels: LivePixels {
            epoch: job.light_epoch,
            pose: job.id,
            camera,
            view,
            size,
            texel,
            light: Arc::new(light),
            distance: Arc::clone(&picture.distance),
            worth: reuse_light::worth(picture.samples, denoised, false),
        },
        camera,
    })
}

fn perspective(camera: &Camera) -> Option<operandi_cycles::View> {
    if camera.view != View::Perspective || camera.looks_through() {
        return None;
    }
    let (eye, right, up, forward) = camera.basis();
    // Same vertical projection as Camera::project and Storm's live view.
    let mut view =
        operandi_cycles::View::perspective(eye, right, up, forward, 1. / (2. * camera.lens));
    view.clip.0 = camera.near();
    Some(view)
}

/// A look under Storm's picture: no fill of Operandi's own (Storm draws
/// the surfaces), the view's wire kept (#1122), and selected polygons
/// tinted over the picture (#1229, gpu/storm_marks.rs).
fn storm_raster_look(look: &mut crate::gpu::Look) {
    look.style = crate::view_display::Style::Wireframe;
    look.marks_only = true;
}

fn cycles_raster_look(look: &mut crate::gpu::Look) {
    // Cycles adds a surface even in a wire-only view. Shaded looks already
    // describe the normal occluders, including displacement and transparency.
    // #2105: the Cycles colour replaces the raster fill, so draw marks over it.
    look.marks_only = true;
    use crate::view_display::Style;
    if look.style == Style::Wireframe {
        look.fade_small_wire = false;
        look.style = Style::Solid;
    }
}

/// The regular shading while Cycles has no picture to show: Cycles gives
/// every group a surface, so a Wireframe group keeps one here. Without it
/// those meshes left the view during an edit.
fn cycles_stand_in_look(look: &mut crate::gpu::Look) {
    use crate::view_display::Style;
    if look.style == Style::Wireframe {
        look.fade_small_wire = false;
        look.style = Style::Default;
    }
}

impl Operandi {
    /// The view being drawn waits for a Cycles picture (an edit too slow to
    /// follow, or the first one). A suspended view doesn't: it keeps its own look.
    fn cycles_awaits_picture(&self) -> bool {
        self.storm_views.cycles.as_ref().is_some_and(|cycles| {
            cycles.view == self.drawing_view && cycles.wanted.is_some() && cycles.picture.is_none()
        })
    }

    pub(crate) fn cycles_hides_overlays(&self) -> bool {
        self.storm_views
            .cycles
            .as_ref()
            .is_some_and(|cycles| cycles.view == self.drawing_view && cycles.hide_overlays())
    }

    pub(crate) fn cycles_on(&self, view: u32) -> bool {
        self.storm_views
            .cycles
            .as_ref()
            .is_some_and(|cycles| cycles.view == view)
    }

    pub(crate) fn stop_cycles_view(&mut self, view: u32) {
        if self.cycles_on(view) {
            self.storm_views.cycles = None;
            if let Some(gpu) = &mut self.viewport_gpu {
                gpu.forget_storm(view);
            }
        }
    }

    pub(crate) fn set_cycles_view(&mut self, on: bool) {
        let view = self.active_view;
        if !on {
            if self.cycles_on(view) {
                self.stop_cycles_view(view);
                self.status = format!(
                    "Shading style: {}",
                    self.display.settings.active.style.label()
                );
            }
        } else if !operandi_cycles::available() {
            self.status = UNAVAILABLE.into();
        } else if self.cycles_on(view) {
            // Choosing Cycles by name means the full picture.
            if let Some(cycles) = &mut self.storm_views.cycles {
                cycles.set_plain(false);
            }
            self.status = "Shading style: Cycles".into();
        } else {
            if let Some(old) = &self.storm_views.cycles {
                self.stop_cycles_view(old.view);
            }
            self.set_storm(false);
            self.storm_views.cycles = Some(CyclesView::new(view));
            self.status = "Shading style: Cycles".into();
        }
    }

    /// The Ray-Traced View key: off, full, plain materials, off.
    fn step_cycles_view(&mut self) {
        if !self.cycles_on(self.active_view) {
            self.set_cycles_view(true);
        } else if self.cycles_plain(self.active_view) {
            self.set_cycles_view(false);
        } else if let Some(cycles) = &mut self.storm_views.cycles {
            cycles.set_plain(true);
            self.status = "Shading style: Cycles, plain materials".into();
        }
    }

    /// `view` shows plain materials in its live Cycles picture.
    fn cycles_plain(&self, view: u32) -> bool {
        self.storm_views
            .cycles
            .as_ref()
            .is_some_and(|cycles| cycles.view == view && cycles.plain)
    }

    /// The Display button's name for `view`'s live Cycles picture.
    pub(crate) fn cycles_label(&self, view: u32) -> &'static str {
        if self.cycles_plain(view) {
            "Cycles (Plain)"
        } else {
            "Cycles"
        }
    }

    pub(crate) fn cycles_frame(
        &mut self,
        ctx: &egui::Context,
        view: u32,
        pixels: [u32; 2],
    ) -> Option<ViewportPicture> {
        let primitive_preview = self.primitive_live_item(&self.editor.scene).is_some();
        let painting = self.paint_stroke_running();
        let cycles = self
            .storm_views
            .cycles
            .as_mut()
            .filter(|c| c.view == view)?;
        let Some(camera_view) = perspective(&self.camera) else {
            cycles.suspend(PERSPECTIVE_ONLY);
            return None;
        };
        if primitive_preview {
            cycles.suspend("Cycles viewport preview waits for the primitive tool");
            return None;
        }
        if self.render.busy() {
            cycles.suspend("Cycles viewport preview waits for the final render");
            ctx.request_repaint_after(SETTLE);
            return None;
        }
        let now = Instant::now();
        let scene = &self.editor.scene;
        let [width, height] = pixels.map(|size| size.clamp(1, MAX_RENDER_SIZE));
        let quality = self.render_preferences.cycles_viewport.quality;
        let request = ViewRequest {
            quality,
            plain: cycles.plain,
            preview: Request {
                width,
                height,
                view: camera_view,
                samples: scene.render.preview_samples(quality.samples),
                threshold: quality.threshold,
                denoise: quality.denoise,
                time_limit: scene.render.preview_seconds() as f32,
                light_paths: quality.light_paths(),
                threads: preview::Threads::Multiple
                    .count(std::thread::available_parallelism().map_or(1, |count| count.get())),
                transparent: false,
                render_subdivision: false,
                only_selected: false,
                only_visible: true,
                scene_serial: cycles.scene_serial(scene, painting),
            },
        };
        cycles.update_request(request, now);
        cycles.take_picture(ctx, now);
        cycles.drop_lagging_picture(now, ctx);
        if let Some(job) = cycles.ready(now, ctx) {
            cycles.start(&self.editor, &mut self.painting.files, job, ctx);
        }
        if let Some(left) = cycles
            .first_wait(now)
            .and_then(|waited| LONG_WAIT.checked_sub(waited))
        {
            // Nothing else redraws the view when the longer note is due.
            ctx.request_repaint_after(left);
        }
        cycles.displayed_picture()
    }

    pub(crate) fn live_view_picture(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
    ) -> Option<ViewportPicture> {
        let view = self.drawing_view;
        let pixels = crate::storm_view::live_view_pixels(ctx, rect);
        if self.cycles_on(view) {
            self.cycles_frame(ctx, view, pixels)
        } else {
            self.storm_frame(ctx, view, rect, pixels)
        }
    }

    /// Storm and Cycles draw the surfaces of a group in the Wireframe
    /// style too, so its wire is an overlay on them like any other group's:
    /// it follows Wireframe Opacity, Wireframe Overlay and Show Wireframe in
    /// Item Mode instead of drawing full strength. New views start with
    /// their inactive meshes in Wireframe.
    fn wire_group_over_picture(&self, looks: &mut [crate::gpu::Look; 2]) {
        use crate::view_display::{Group, Overlay, Style};
        let mode = self.editor.scene.selection.mode;
        for (look, active) in looks.iter_mut().zip([true, false]) {
            let own = self.display.group(active);
            if let Some(group) = own.filter(|g| g.style == Style::Wireframe)
                && look.style == Style::Wireframe
            {
                let style = Style::Solid;
                let over = self.display.effective(Group { style, ..group }, mode);
                // A playblast leaves the wire over surfaces out (TL-71).
                look.overlay = if self.anim_ui.playblasting() {
                    Overlay::None
                } else {
                    over.overlay
                };
                look.opacity = f32::from(over.opacity) / 100.;
            }
        }
    }

    pub(crate) fn prepare_live_view_layers(
        &self,
        world: Option<&mut crate::gpu::WorldDraw>,
        picture: Option<ViewportPicture>,
        mut triangles: Vec<crate::gpu::Vertex>,
    ) -> (Option<ViewportPicture>, Vec<crate::gpu::Vertex>) {
        // A picture without distances needs Operandi's surfaces for its depth.
        let raster_depth = picture.as_ref().is_some_and(|frame| frame.depth.is_none());
        let storm = self.storm_on(self.drawing_view) && !raster_depth;
        if storm {
            triangles.clear();
        }
        if let Some(world) = world {
            let stand_in = picture.is_none() && self.cycles_awaits_picture();
            if storm || raster_depth || stand_in {
                self.wire_group_over_picture(&mut world.looks);
            }
            if storm {
                // Storm draws the surfaces; Operandi adds no fill of its
                // own, only the wire the view's Wireframe Overlay asks for
                // (#1122, Jason 2026-12-12: the toggle works in Storm too),
                // depth-tested against Storm's picture.
                for look in &mut world.looks {
                    storm_raster_look(look);
                }
                world.shadows = false;
            } else if raster_depth {
                for look in &mut world.looks {
                    // Raster surfaces supply depth under the Cycles colour and mesh wire.
                    cycles_raster_look(look);
                }
                world.shadows = false;
            } else if stand_in {
                for look in &mut world.looks {
                    cycles_stand_in_look(look);
                }
            }
        }
        (picture, triangles)
    }

    pub(crate) fn draw_cycles_view_status(&self, ui: &Ui, view: u32, rect: Rect) {
        let Some(cycles) = self.storm_views.cycles.as_ref().filter(|c| c.view == view) else {
            return;
        };
        let known = cycles.note.or(cycles.error.as_deref()).map(str::to_owned);
        let text = known.or_else(|| {
            cycles
                .picture
                .is_none()
                .then(|| preparing_text(cycles.first_wait(Instant::now()), cycles.kernels()))
        });
        if let Some(text) = text {
            let painter = ui.painter_at(rect);
            let galley = painter.layout(
                text,
                FontId::proportional(STATUS_FONT_SIZE),
                ui.visuals().text_color(),
                status_wrap_width(rect),
            );
            painter.galley(
                status_origin(rect, galley.size()),
                galley,
                ui.visuals().text_color(),
            );
        }
    }
}

/// The note while there is no picture, `waited` into the first one. Before
/// an app's first Cycles picture macOS prepares Cycles' graphics card code
/// (minutes, once per app, Cycles or macOS version); the other systems' code
/// ships ready-made. `kernels` counts that code as it gets ready.
fn preparing_text(waited: Option<Duration>, kernels: Option<(u32, u32)>) -> String {
    let mut text = PREPARING.to_owned();
    if let Some(kernels) = kernels {
        text += &format!(" {}.", preview::kernels_text(kernels));
    }
    if cfg!(target_os = "macos") && waited.is_some_and(|waited| waited >= LONG_WAIT) {
        text += " ";
        text += FIRST_START;
    }
    text
}

/// The view's status text sits at the bottom centre, clear of the
/// lower-left overlays it used to cover (maintainer's request,
/// 2026-12-22), wrapped to the view so small and split views can read it.
pub(crate) fn status_wrap_width(rect: Rect) -> f32 {
    (rect.width() - 2.0 * STATUS_INSET).max(1.0)
}

/// Top-left corner of a status text block of `size`, centred above the
/// bottom edge of `rect`.
pub(crate) fn status_origin(rect: Rect, size: Vec2) -> Pos2 {
    pos2(
        rect.center().x - size.x / 2.0,
        rect.bottom() - STATUS_INSET - size.y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, draw};
    use crate::workbench_tests::text_rect;
    use eframe::egui::vec2;
    use operandi_cycles::live::{DONE, PICTURE};

    const PIXELS: [u32; 2] = [400, 240];

    #[test]
    fn status_text_sits_at_the_bottom_centre() {
        let rect = Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 240.0));
        let size = vec2(120.0, 14.0);
        let at = status_origin(rect, size);
        assert_eq!(at.x + size.x / 2.0, rect.center().x);
        assert_eq!(at.y + size.y, rect.bottom() - STATUS_INSET);
        // A small split view wraps the text to its own width.
        let small = Rect::from_min_size(pos2(0.0, 0.0), vec2(150.0, 100.0));
        assert_eq!(status_wrap_width(small), 150.0 - 2.0 * STATUS_INSET);
    }

    pub(super) fn app() -> Operandi {
        let mut app = box_app();
        app.camera.view = View::Perspective;
        app
    }

    /// A Cycles view whose worker never runs Cycles: tests hand it
    /// pictures (`deliver`).
    pub(super) fn enable_test_view(app: &mut Operandi) {
        let mut cycles = CyclesView::new(app.active_view);
        cycles.worker = Some(LiveWorker::held());
        app.storm_views.cycles = Some(cycles);
    }

    fn requested(app: &Operandi) -> ViewRequest {
        app.storm_views
            .cycles
            .as_ref()
            .unwrap()
            .wanted
            .as_ref()
            .unwrap()
            .0
            .clone()
    }

    /// As if the live session took `job` (from `ready`): its generation.
    pub(super) fn took(
        cycles: &mut CyclesView,
        (request, block, _): (ViewRequest, u32, bool),
    ) -> u64 {
        let id = cycles.next_job;
        cycles.next_job += 1;
        let generation = id + 100;
        cycles.sent.push(SentJob {
            id,
            generation: Some(generation),
            request,
            wanted: cycles.wanted.as_ref().unwrap().0.clone(),
            block,
            sent_at: Instant::now(),
            light_epoch: cycles.light_epoch,
        });
        generation
    }

    /// A green picture of `generation`, `width` x `height`, from Cycles.
    fn send(cycles: &CyclesView, generation: u64, width: u32, height: u32) {
        let rgba = [0., 1., 0., 1.].repeat((width * height) as usize);
        let feed = cycles.worker.as_ref().unwrap().feed();
        feed.receive_picture(generation, &rgba, width, height);
    }

    /// The live session took the view's current request and sent a
    /// full-size green picture of it.
    pub(super) fn deliver(app: &mut Operandi) {
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let wanted = cycles.wanted.as_ref().unwrap().0.clone();
        let (w, h) = (wanted.preview.width, wanted.preview.height);
        let generation = took(cycles, (wanted, 1, false));
        send(cycles, generation, w, h);
    }

    /// Waits out the settle time after the last change.
    fn settled(cycles: &CyclesView) -> Instant {
        cycles.wanted.as_ref().unwrap().1 + SETTLE
    }

    /// SC-AUDIT-4: full, plain materials, off; the third press ends it.
    #[test]
    fn the_key_steps_full_plain_off() {
        let mut app = app();
        let scene = app.editor.scene.clone();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        let view = app.active_view;
        app.cycles_frame(&ctx, view, PIXELS);
        deliver(&mut app);
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_some());
        assert!(app.cycles_on(view) && !app.cycles_plain(view));

        app.step_cycles_view();
        assert_eq!(app.cycles_label(view), "Cycles (Plain)");
        // The full picture goes: plain materials need a new one.
        app.cycles_frame(&ctx, view, PIXELS);
        assert!(app.storm_views.cycles.as_ref().unwrap().picture.is_none());
        let request = requested(&app);
        assert!(request.plain);
        assert_eq!(request.settings(&app.editor.scene).rays.max_bounces, 0);

        app.step_cycles_view();
        assert!(!app.cycles_on(view) && !app.cycles_plain(view));
        assert!(app.editor.scene == scene);
    }

    /// Jason's report: while orbiting, only the raster grid moved and the
    /// Cycles picture caught up after the stop. Each frame's camera pose
    /// restarted the session before the last pose drew a picture.
    #[test]
    fn a_moving_camera_waits_for_a_picture_of_the_last_pose() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let mut request = requested(&app);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        // The first frame's job showed its picture.
        cycles.pictured_job = cycles.next_job - 1;
        let now = Instant::now();
        cycles.update_request(request.clone(), now);
        request.preview.view.position.x += 1.;
        cycles.update_request(request.clone(), now);
        let job = cycles.ready(now, &ctx).unwrap();
        let (w, h) = (job.0.preview.width, job.0.preview.height);
        let generation = took(cycles, job);
        // The next frame's pose waits: the last one has no picture yet.
        request.preview.view.position.x += 1.;
        cycles.update_request(request.clone(), now);
        assert!(cycles.motion);
        assert_eq!(cycles.ready(now, &ctx), None);
        // Its picture arrives and is shown; the newest pose goes next.
        send(cycles, generation, w, h);
        assert!(cycles.take_picture(&ctx, now).is_some());
        assert_eq!(cycles.ready(now, &ctx).map(|j| j.0), Some(request.clone()));
        // A lost picture holds the camera back at most PICTURE_WAIT.
        let job = cycles.ready(now, &ctx).unwrap();
        took(cycles, job);
        request.preview.view.position.x += 1.;
        let late = Instant::now() + PICTURE_WAIT;
        cycles.update_request(request.clone(), late - SETTLE / 2);
        assert!(cycles.ready(late, &ctx).is_some());
    }

    #[test]
    fn cycles_view_auto_navigation_leaves_the_resolution_to_cycles() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let mut request = requested(&app);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        // The first frame's job showed its picture.
        cycles.pictured_job = cycles.next_job - 1;
        let now = Instant::now();
        cycles.update_request(request.clone(), now);
        request.preview.view.position.x += 1.;
        cycles.update_request(request.clone(), now);
        assert!(cycles.motion);
        // Auto: the whole view, Cycles picks its start resolution.
        assert_eq!(cycles.ready(now, &ctx), Some((request.clone(), 1, false)));

        // A fixed size renders blocks while moving, then the whole view.
        request.quality.navigation = Navigation::Sixteenth;
        request.preview.view.position.x += 1.;
        cycles.update_request(request.clone(), now);
        let (moving, block, fixed) = cycles.ready(now, &ctx).unwrap();
        assert_eq!((block, fixed), (16, true));
        assert_eq!(
            [moving.preview.width, moving.preview.height],
            PIXELS.map(|n| n.div_ceil(16))
        );
        assert_eq!(moving.preview.samples, 1);
        took(cycles, (moving, block, fixed));
        let later = settled(cycles);
        assert_eq!(cycles.ready(later, &ctx), Some((request, 1, true)));
        assert!(!cycles.motion);
    }

    #[test]
    fn cycles_view_restarts_the_session_for_each_pose_and_keeps_the_last_picture() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        deliver(&mut app);
        let shown = app.cycles_frame(&ctx, view, PIXELS).unwrap();
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        assert!(cycles.picture_current && !shown.hide_overlays);

        let mut request = requested(&app);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let mut now = Instant::now();
        let mut shown_key = shown.key;
        for _ in 0..5 {
            now += Duration::from_millis(16);
            request.preview.view.position.x += 1.;
            cycles.update_request(request.clone(), now);
            // The last picture stays up, without overlays, until the new
            // pose's arrives; the new pose goes straight to the session.
            let held = cycles.displayed_picture().unwrap();
            assert_eq!(held.key, shown_key);
            assert!(held.hide_overlays);
            let job = cycles.ready(now, &ctx).unwrap();
            assert_eq!(job.0, request);
            let generation = took(cycles, job);
            // Cycles' start resolution: a quarter of the view, stretched.
            send(cycles, generation, 100, 60);
            let picture = cycles.take_picture(&ctx, now).unwrap();
            assert!(picture.key > shown_key);
            assert_eq!(picture.pixel_size, 4);
            assert!(cycles.displayed_picture().unwrap().hide_overlays);
            shown_key = picture.key;
        }
        // Refined to full size, still: overlays come back; converged.
        let generation = cycles.sent.last().unwrap().generation.unwrap();
        send(cycles, generation, PIXELS[0], PIXELS[1]);
        let feed = cycles.worker.as_ref().unwrap().feed();
        feed.receive_progress(generation, 3, 8, PICTURE, None);
        let later = settled(cycles);
        cycles.take_picture(&ctx, later);
        assert!(!cycles.progress.is_finished());
        let line = (cycles.progress)
            .line("Cycles", later + Duration::from_secs(1))
            .unwrap();
        assert!(line.starts_with("Cycles: 3 of 8 samples · "), "{line}");
        let feed = cycles.worker.as_ref().unwrap().feed();
        feed.receive_progress(generation, 8, 8, DONE, None);
        assert!(cycles.ready(later, &ctx).is_none(), "nothing new to render");
        cycles.take_picture(&ctx, later);
        assert!(!cycles.displayed_picture().unwrap().hide_overlays);
        assert!(cycles.finished);
        assert!(cycles.progress.is_finished());
    }

    /// Old light is only right for the same scene and settings.
    #[test]
    fn cycles_view_reuses_light_across_camera_moves_only() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let mut request = requested(&app);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let now = Instant::now();
        let mut epoch_after = |change: fn(&mut ViewRequest)| {
            let before = cycles.light_epoch;
            change(&mut request);
            cycles.update_request(request.clone(), now);
            cycles.light_epoch - before
        };
        assert_eq!(epoch_after(|r| r.preview.view.position.x += 1.), 0);
        assert_eq!(epoch_after(|r| r.quality.navigation = Navigation::Half), 0);
        assert_eq!(epoch_after(|r| r.preview.scene_serial += 1), 1);
        assert_eq!(epoch_after(|r| r.quality.denoise ^= true), 1);
        assert_eq!(epoch_after(|r| r.plain ^= true), 1);
        assert_eq!(epoch_after(|r| r.preview.width += 1), 1);
    }

    /// The picture goes to the graphics card with its distances, and is
    /// shown from the newest camera; the finished one is Cycles' own.
    #[test]
    fn cycles_view_hands_over_light_with_its_distances() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let mut request = requested(&app);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let now = Instant::now();
        let generation = took(cycles, (request.clone(), 1, false));
        let count = (PIXELS[0] * PIXELS[1]) as usize;
        let (rgba, distance) = ([0., 1., 0., 1.].repeat(count), vec![3.; count]);
        let feed = cycles.worker.as_ref().unwrap().feed();
        feed.receive_picture_with(generation, &rgba, Some(&distance), PIXELS, 2);
        let shown = cycles.take_picture(&ctx, now).unwrap();
        assert!(shown.rgba.is_empty());
        let light = shown.light.unwrap();
        assert!(!light.pixels.stands_alone());
        assert_eq!(light.pixels.distance[0], 3.);

        let first = request.clone();
        request.preview.view.position.x += 1.;
        cycles.update_request(request.clone(), now);
        let light = cycles.displayed_picture().unwrap().light.unwrap();
        assert_eq!(light.camera.eye, request.preview.view.position);
        assert_ne!(light.pixels.camera, light.camera);

        cycles.update_request(first, now);
        let feed = cycles.worker.as_ref().unwrap().feed();
        feed.receive_progress(generation, 8, 8, DONE, None);
        let finished = cycles.take_picture(&ctx, now).unwrap();
        assert!(finished.key > shown.key);
        assert!(finished.light.unwrap().pixels.stands_alone());
    }

    #[test]
    fn cycles_view_size_and_material_kind_changes_discard_pictures_on_their_way() {
        let mut app = app();
        let ctx = egui::Context::default();
        enable_test_view(&mut app);
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let request = requested(&app);
        let changes: [fn(&mut ViewRequest); 2] = [
            |request| request.plain ^= true,
            |request| request.preview.width += 1,
        ];
        for change in changes {
            let mut cycles = CyclesView::new(app.active_view);
            cycles.worker = Some(LiveWorker::held());
            let now = Instant::now();
            cycles.update_request(request.clone(), now);
            let job = cycles.ready(now, &ctx).unwrap();
            let first = took(&mut cycles, job);
            send(&cycles, first, 40, 24);
            assert!(cycles.take_picture(&ctx, now).is_some());
            send(&cycles, first, 80, 48); // Still on its way.
            let mut changed = request.clone();
            change(&mut changed);
            cycles.update_request(changed, now);
            assert!(cycles.take_picture(&ctx, now).is_none());
            assert!(cycles.picture.is_none());
            assert!(cycles.displayed_picture().is_none());
        }
    }

    /// A Cycles view that shows a picture of the returned request.
    fn pictured_view(ctx: &egui::Context) -> (CyclesView, ViewRequest, Instant) {
        let mut app = app();
        enable_test_view(&mut app);
        app.cycles_frame(ctx, app.active_view, PIXELS);
        let request = requested(&app);
        let mut cycles = CyclesView::new(app.active_view);
        cycles.worker = Some(LiveWorker::held());
        let now = Instant::now();
        cycles.update_request(request.clone(), now);
        let job = cycles.ready(now, ctx).unwrap();
        let generation = took(&mut cycles, job);
        send(&cycles, generation, PIXELS[0], PIXELS[1]);
        assert!(cycles.take_picture(ctx, now).is_some());
        (cycles, request, now)
    }

    /// Reported 2026-12-31: the meshes left the view while a drag edited
    /// them, as every change threw away the picture and any on its way.
    #[test]
    fn cycles_view_always_shows_a_picture_during_a_live_edit() {
        const FRAME: Duration = Duration::from_millis(8);
        // Cycles needs a few of the drag's frames for each picture.
        const FRAMES_PER_PICTURE: usize = 5;
        let ctx = egui::Context::default();
        let (mut cycles, mut request, start) = pictured_view(&ctx);
        let mut keys = vec![cycles.picture.as_ref().unwrap().key];
        let mut rendering = None;
        for frame in 1..=60 {
            let now = start + FRAME * frame;
            request.preview.scene_serial += 1;
            cycles.update_request(request.clone(), now);
            if let Some((generation, size, sent)) = rendering
                && frame as usize >= sent + FRAMES_PER_PICTURE
            {
                let [w, h]: [u32; 2] = size;
                send(&cycles, generation, w, h);
                rendering = None;
            }
            cycles.take_picture(&ctx, now);
            cycles.drop_lagging_picture(now, &ctx);
            if let Some(job) = cycles.ready(now, &ctx) {
                assert!(rendering.is_none(), "no restart before the picture");
                let size = [job.0.preview.width, job.0.preview.height];
                let generation = took(&mut cycles, job);
                cycles.sent.last_mut().unwrap().sent_at = now;
                rendering = Some((generation, size, frame as usize));
            }
            let shown = cycles.displayed_picture().expect("never an empty view");
            keys.push(shown.key);
        }
        keys.dedup();
        assert!(keys.len() > 10, "the drag shows as it goes: {keys:?}");
    }

    /// Reported 2026-12-31: in a coarse picture nobody can tell which
    /// polygons a drag moves.
    #[test]
    fn cycles_view_shows_a_reshaped_mesh_sharp_with_its_selection() {
        let ctx = egui::Context::default();
        let (mut cycles, mut request, now) = pictured_view(&ctx);
        cycles.gpu = true;
        cycles.shape_changed = true;
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), now);
        assert!(!cycles.displayed_picture().unwrap().hide_overlays);
        let job = cycles.ready(now, &ctx).unwrap();
        let sent = &job.0;
        assert_eq!([sent.preview.width, sent.preview.height], PIXELS);
        assert_eq!((sent.preview.samples, job.1), (1, 1));
        assert!(sent.preview.denoise && sent.for_device(true).quality.denoise_start_sample == 1);
        // Cycles' own coarse start stays hidden; the full picture shows.
        let before = cycles.next_key;
        let generation = took(&mut cycles, job);
        send(&cycles, generation, 100, 60);
        assert_eq!(cycles.take_picture(&ctx, now).unwrap().key, before);
        send(&cycles, generation, PIXELS[0], PIXELS[1]);
        assert!(cycles.take_picture(&ctx, now).unwrap().key > before);
        assert!(!cycles.displayed_picture().unwrap().hide_overlays);

        // A material or light change may show coarse pictures, as orbiting.
        cycles.shape_changed = false;
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), now);
        assert!(cycles.displayed_picture().unwrap().hide_overlays);
        assert!(cycles.ready(now, &ctx).unwrap().1 > 1);

        // Raw grain is no better: without Denoise, the regular shading.
        cycles.shape_changed = true;
        request.quality.denoise = false;
        request.preview.scene_serial += 1;
        cycles.update_request(request, now);
        assert!(cycles.displayed_picture().is_none());
    }

    #[test]
    fn cycles_view_tells_a_reshaped_mesh_from_a_new_look() {
        let mut app = app();
        app.editor.scene.add_environment().unwrap();
        let old = app.editor.scene.clone();
        let changed = |change: fn(&mut Scene)| {
            let mut scene = old.clone();
            change(&mut scene);
            assert!(old.items != scene.items || old.time != scene.time);
            shape_changed(&old, &scene)
        };
        assert!(changed(|s| s.items[0].mesh.vertices[0].x += 1.));
        assert!(changed(|s| s.items[0].transform.translation.x += 1.));
        assert!(!changed(|s| {
            let mut items = s.items.iter_mut();
            let sky = items.find_map(|item| item.environment.as_mut());
            sky.unwrap().intensity = 0.5;
        }));
        assert!(!changed(|s| {
            s.items[0].mesh.faces[0].material = "Paint".into();
        }));
    }

    /// A scene Cycles can't redraw in time: the regular shading, which
    /// follows the drag, takes over instead of a frozen picture.
    #[test]
    fn cycles_view_hands_a_lagging_edit_to_the_regular_shading() {
        let ctx = egui::Context::default();
        let (mut cycles, mut request, start) = pictured_view(&ctx);
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), start);
        let job = cycles.ready(start, &ctx).unwrap();
        took(&mut cycles, job);
        cycles.drop_lagging_picture(start + EDIT_LAG / 2, &ctx);
        assert!(cycles.displayed_picture().is_some());
        let late = start + EDIT_LAG;
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), late);
        cycles.drop_lagging_picture(late, &ctx);
        assert!(cycles.displayed_picture().is_none());

        // Cycles goes on unseen: a slow picture of the drag stays hidden...
        let generation = cycles.sent.last().unwrap().generation.unwrap();
        cycles.sent.last_mut().unwrap().sent_at = start;
        send(&cycles, generation, PIXELS[0], PIXELS[1]);
        assert!(cycles.take_picture(&ctx, late).is_none());
        // ...and a quick one brings Cycles back during the drag.
        let mut drag_picture_after = |cycles: &mut CyclesView, sent: Instant, wait: Duration| {
            let job = cycles.ready(sent, &ctx).expect("the last one arrived");
            let size = [job.0.preview.width, job.0.preview.height];
            let generation = took(cycles, job);
            cycles.sent.last_mut().unwrap().sent_at = sent;
            request.preview.scene_serial += 1;
            cycles.update_request(request.clone(), sent + wait);
            send(cycles, generation, size[0], size[1]);
            cycles.take_picture(&ctx, sent + wait).is_some()
        };
        assert!(!drag_picture_after(&mut cycles, late, EDIT_LAG));
        let sent = late + EDIT_LAG;
        assert!(drag_picture_after(&mut cycles, sent, LIVE_EDIT_PICTURE));
        assert!(!cycles.edits_lag);
    }

    /// The settled scene gets its picture however long that takes, and the
    /// next edit goes straight to the regular shading.
    #[test]
    fn cycles_view_shows_a_slow_picture_of_the_settled_scene() {
        let ctx = egui::Context::default();
        let (mut cycles, mut request, start) = pictured_view(&ctx);
        cycles.edits_lag = true;
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), start);
        assert!(cycles.displayed_picture().is_none());
        let settled = settled(&cycles);
        let job = cycles.ready(settled, &ctx).unwrap();
        let generation = took(&mut cycles, job);
        cycles.sent.last_mut().unwrap().sent_at = settled;
        send(&cycles, generation, PIXELS[0], PIXELS[1]);
        assert!(cycles.take_picture(&ctx, settled + EDIT_LAG).is_some());
        request.preview.scene_serial += 1;
        cycles.update_request(request, settled + EDIT_LAG);
        assert!(cycles.displayed_picture().is_none());
    }

    /// Orbiting before there is a picture keeps the meshes in view too.
    #[test]
    fn cycles_view_without_a_picture_leaves_the_regular_shading() {
        let ctx = egui::Context::default();
        let (mut cycles, mut request, now) = pictured_view(&ctx);
        cycles.export_time = LIVE_EXPORT_BUDGET * 2;
        request.preview.scene_serial += 1;
        cycles.update_request(request.clone(), now);
        request.preview.view.position.x += 1.;
        cycles.update_request(request, now);
        assert!(cycles.motion);
        assert!(cycles.displayed_picture().is_none());

        // New views draw their inactive meshes in Wireframe: they keep a
        // surface as well, with the wire over it.
        use crate::view_display::Style;
        let mut app = app();
        app.display = app.new_view_display();
        cycles.view = app.active_view;
        app.drawing_view = app.active_view;
        app.storm_views.cycles = Some(cycles);
        assert!(app.cycles_awaits_picture());
        let mode = app.editor.scene.selection.mode;
        let mut looks = crate::gpu::Look::pair(&app.display, mode);
        assert_eq!(looks[1].style, Style::Wireframe);
        app.wire_group_over_picture(&mut looks);
        looks.iter_mut().for_each(cycles_stand_in_look);
        assert!(looks.iter().all(|look| look.style != Style::Wireframe));
        // Without a request (an orthographic view) the view's own look stays.
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        cycles.suspend(PERSPECTIVE_ONLY);
        assert!(!app.cycles_awaits_picture());
    }

    /// A picture can arrive before the worker says which restart it is:
    /// it waits for that instead of being lost (the converged one may be
    /// the last picture of its restart).
    #[test]
    fn cycles_view_holds_a_picture_until_its_restart_is_known() {
        let mut app = app();
        let ctx = egui::Context::default();
        enable_test_view(&mut app);
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let now = Instant::now();
        // cycles_frame handed the request over; the worker hasn't answered.
        assert_eq!(cycles.sent.last().unwrap().generation, None);
        let generation = 7;
        send(cycles, generation, PIXELS[0], PIXELS[1]);
        assert!(cycles.take_picture(&ctx, now).is_none());
        cycles.sent.last_mut().unwrap().generation = Some(generation);
        assert!(cycles.take_picture(&ctx, now).is_some());
    }

    #[test]
    fn cycles_view_fast_edits_render_live_and_slow_edits_wait() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, view, PIXELS);
        let first = requested(&app);
        app.editor.scene.selection.item = None;
        app.cycles_frame(&ctx, view, PIXELS);
        assert_eq!(requested(&app), first);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let now = Instant::now();

        // A slow export: the edit waits until it settles.
        cycles.export_time = LIVE_EXPORT_BUDGET * 2;
        let mut edit = first.clone();
        edit.preview.scene_serial += 1;
        cycles.update_request(edit.clone(), now);
        assert!(cycles.ready(now, &ctx).is_none());
        let later = settled(cycles);
        assert_eq!(cycles.ready(later, &ctx), Some((edit.clone(), 1, false)));

        // A fast one restarts the session at once.
        cycles.export_time = Duration::ZERO;
        edit.preview.scene_serial += 1;
        cycles.update_request(edit.clone(), later);
        assert!(cycles.motion);
        assert_eq!(cycles.ready(later, &ctx), Some((edit, 1, false)));
    }

    #[test]
    fn cycles_view_restarts_for_changed_items_only() {
        let mut app = app();
        let mut cycles = CyclesView::new(1);
        let scene = &mut app.editor.scene;
        let first = cycles.scene_serial(scene, false);
        let stamp = scene.items.stamp();
        scene.items[0].mesh.keep_open();
        assert_ne!(scene.items.stamp(), stamp, "a new stamp, the same items");
        assert_eq!(cycles.scene_serial(scene, false), first);
        scene.items[0].visible = !scene.items[0].visible;
        assert_eq!(cycles.scene_serial(scene, false), first + 1);
        assert_eq!(cycles.scene_serial(scene, false), first + 1);
    }

    #[test]
    fn cycles_view_restarts_once_a_brush_stroke_ends() {
        let mut app = app();
        app.execute("operandi.paint.addTexture kind:color resolution:64 color:0,0,1");
        let mut cycles = CyclesView::new(1);
        let scene = &mut app.editor.scene;
        let first = cycles.scene_serial(scene, false);
        // A stroke leaves new pixels under the same image.
        let pixels = scene.paint.buffers.values_mut().next().unwrap();
        *pixels = Arc::new(operandi_core::paint::pixels::PaintImage::clone(pixels));
        assert_eq!(cycles.scene_serial(scene, true), first);
        assert_eq!(cycles.scene_serial(scene, false), first + 1);
    }

    #[test]
    fn cycles_view_explains_a_long_first_start() {
        let short = Some(LONG_WAIT - Duration::from_millis(1));
        assert_eq!(preparing_text(None, None), PREPARING);
        assert_eq!(preparing_text(short, None), PREPARING);
        let long = |start: &str| {
            if cfg!(target_os = "macos") {
                format!("{start} {FIRST_START}")
            } else {
                start.to_owned()
            }
        };
        assert_eq!(preparing_text(Some(LONG_WAIT), None), long(PREPARING));
        let counted = format!("{PREPARING} 12 of 80 render kernels loaded.");
        assert_eq!(preparing_text(short, Some((12, 80))), counted);
        assert_eq!(
            preparing_text(Some(LONG_WAIT), Some((12, 80))),
            long(&counted)
        );
    }

    /// The count Cycles reports reaches the view's note, and goes once
    /// there is a picture.
    #[test]
    fn cycles_view_counts_kernels_while_it_waits() {
        const RENDERING: u32 = 1;
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        let view = app.active_view;
        app.cycles_frame(&ctx, view, PIXELS);
        let counted = preparing_text(None, Some((12, 80)));
        let shown = |app: &mut Operandi| {
            let out = draw(app, &ctx, vec2(800., 600.), vec![]);
            text_rect(&out, &counted).is_some()
        };
        assert!(!shown(&mut app));
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        cycles.worker.as_ref().unwrap().feed().receive_progress(
            1,
            0,
            8,
            RENDERING,
            Some("12 / 80 render kernels loaded (may take a few minutes the first time)".into()),
        );
        assert!(shown(&mut app));
        deliver(&mut app);
        assert!(!shown(&mut app));
    }

    #[test]
    fn cycles_view_settings_reach_the_live_session() {
        let mut app = app();
        enable_test_view(&mut app);
        app.preview.saved.samples = 19;
        app.preview.saved.denoise = false;
        app.editor.scene.render.diffuse_depth = 5;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let scene = &app.editor.scene;
        let before = requested(&app).settings(scene);
        assert_eq!(before.samples, preview::DEFAULT_SAMPLES);
        assert_eq!(before.adaptive_threshold, preview::DEFAULT_THRESHOLD);
        assert!(before.denoise && before.light_paths.shadows);
        assert_eq!(before.rays.depths[0], 5);
        assert!(before.light_paths.bounce_limits(before.rays.depths)[1] > 0);
        assert_eq!(before.rays.caustics, [false; 2]);
        // The live view's quicker denoising, from the first sample (CP-46).
        let live_denoise = operandi_cycles::DenoiseOptions {
            quality: 2,   // Balanced
            passes: 1,    // Albedo
            prefilter: 2, // Fast
            start_sample: 2,
        };
        assert_eq!(before.denoise_options, live_denoise);

        app.execute("operandi.view.cyclesSettings samples:37 noiseThreshold:0.2 denoise:false denoiseStartSample:4 shadows:false reflections:false refraction:false totalBounces:6 diffuseBounces:2 glossyBounces:3 transmissionBounces:4 caustics:true navigationResolution:1/16 textureCap:512");
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let request = requested(&app);
        let scene = &app.editor.scene;
        let settings = request.settings(scene);
        assert_eq!(settings.samples, 37);
        assert_eq!(settings.adaptive_threshold, 0.2);
        assert!(!settings.denoise);
        assert_eq!(settings.denoise_options.start_sample, 4);
        assert!(!settings.light_paths.shadows);
        assert_eq!(settings.rays.max_bounces, 6);
        assert_eq!(settings.rays.depths, [2, 3, 4]);
        assert_eq!(
            settings.light_paths.bounce_limits(settings.rays.depths),
            [2, 0, 0]
        );
        assert_eq!(settings.rays.caustics, [true; 2]);
        assert_eq!(settings.texture_size_limit, 512);
        // Fixed navigation blocks keep every setting but the size, and take
        // one undenoised sample per pose.
        let (blocks, block, _) = request.live(true, false, None);
        assert_eq!(block, 16);
        let nav = blocks.settings(scene);
        assert_eq!(nav.samples, 1);
        assert!(!nav.denoise);
        assert_eq!(nav.rays.max_bounces, 6);
        assert_eq!([nav.width, nav.height], PIXELS.map(|n| n / 16));
    }

    /// Auto on a graphics card: our own block sizes while moving, the
    /// whole view once settled, and always a fixed size (one session).
    #[test]
    fn gpu_auto_navigation_uses_block_sizes() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let request = requested(&app);
        assert_eq!(request.quality.navigation, Navigation::Auto);
        // The block never gets so coarse the long side drops under 128.
        let limit = auto_divider_limit(&request.preview);
        assert!(limit >= 2);
        let (moving, block, fixed) = request.live(true, false, Some(limit));
        assert_eq!((block, fixed), (limit, true));
        assert_eq!(moving.preview.samples, 1);
        assert!(!moving.preview.denoise);
        assert_eq!(moving.preview.width, PIXELS[0].div_ceil(limit));
        assert_eq!(request.live(true, false, Some(64)).1, limit);
        let (settled, block, fixed) = request.live(false, false, Some(limit));
        assert_eq!((block, fixed), (1, true));
        assert_eq!(settled.preview.width, PIXELS[0]);
        // On the processor Cycles keeps choosing (not a fixed size).
        let (_, block, fixed) = request.live(true, false, None);
        assert_eq!((block, fixed), (1, false));
    }

    /// On the processor the live view denoises once, when the picture is
    /// done; on a graphics card from the Denoise Start Sample on.
    #[test]
    fn cpu_live_view_denoises_at_the_end() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let request = requested(&app);
        let scene = &app.editor.scene;
        let samples = request.preview.samples;
        assert!(samples > 2);
        let start = |on_gpu| {
            let live = request.for_device(on_gpu);
            live.settings(scene).denoise_options.start_sample
        };
        assert_eq!(start(true), 2);
        assert_eq!(start(false), samples);
    }

    #[test]
    fn gpu_auto_divider_follows_frame_time() {
        let at = |ms| navigation_divider(8, Duration::from_millis(ms));
        assert_eq!(at(25), 8);
        assert!(at(100) > 8);
        assert!(at(5) < 8);
        assert_eq!(
            navigation_divider(64, Duration::from_secs(9)),
            COARSEST_DIVIDER
        );
        assert_eq!(navigation_divider(2, Duration::ZERO), FINEST_DIVIDER);
    }

    /// One live session per view: camera moves and the Denoise switch go
    /// to the running session, which renders and converges.
    #[cfg(feature = "cycles")]
    #[test]
    fn cycles_view_renders_with_one_live_session() {
        let mut app = app();
        app.editor.scene.add_environment().unwrap();
        app.render_preferences.cycles_viewport.quality.samples = 2;
        app.execute("operandi.view.cycles on:true");
        let view = app.active_view;
        let ctx = egui::Context::default();
        let size = [96, 64];
        let converge = |app: &mut Operandi| {
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                let frame = app.cycles_frame(&ctx, view, size);
                let cycles = app.storm_views.cycles.as_ref().unwrap();
                assert_eq!(cycles.error, None);
                if let Some(frame) = frame
                    && cycles.finished
                {
                    assert_eq!([frame.width, frame.height], size);
                    // Cycles knows its pixels' distances; the finished
                    // picture is its own.
                    let light = &frame.light.unwrap().pixels;
                    assert!(light.stands_alone());
                    let pixels = light.light.as_chunks::<4>().0;
                    assert!(
                        pixels
                            .iter()
                            .any(|p| p[..3].iter().any(|c| c.to_f32() > 0.))
                    );
                    return;
                }
                assert!(Instant::now() < deadline, "Cycles viewport timed out");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let report = |app: &Operandi| {
            let cycles = app.storm_views.cycles.as_ref().unwrap();
            let worker = cycles.worker.as_ref().unwrap();
            (worker.sessions(), worker.take_applied().report.unwrap())
        };
        converge(&mut app);
        let (sessions, first) = report(&app);
        assert_eq!(sessions, 1);
        assert!(first.denoised);
        let exports = |app: &Operandi| {
            let cycles = app.storm_views.cycles.as_ref().unwrap();
            cycles.worker.as_ref().unwrap().exports()
        };
        assert_eq!(exports(&app), 1);

        app.camera.yaw += 0.3;
        converge(&mut app);
        // Neither a camera move nor a new stamp on the same items (the idle
        // packer keeping a mesh open) exports the scene again.
        app.editor.scene.items[0].mesh.keep_open();
        converge(&mut app);
        assert_eq!(exports(&app), 1);
        app.execute("operandi.view.cyclesSettings denoise:false");
        converge(&mut app);
        let (sessions, last) = report(&app);
        assert_eq!(sessions, 1, "updates restart the running session");
        assert!(
            !last.denoised,
            "the Denoise switch reaches the live session"
        );
        assert!(last.generation >= first.generation + 2);
    }

    #[test]
    fn cycles_view_keeps_shaded_depth_and_mesh_wire_settings() {
        use crate::view_display::{Overlay, Style, TransparencyMode};
        let mut app = app();
        app.display.settings.active.overlay = Overlay::None;
        app.display.settings.inactive.style = Style::Advanced;
        app.display.settings.inactive.overlay = Overlay::Colored;
        app.display.settings.inactive.opacity = 40;
        app.display.settings.inactive.wire_color = Some([15, 80, 180]);
        app.display.settings.inactive.transparency.mode = TransparencyMode::Ghost;
        for mode in [operandi_core::Mode::Polygon, operandi_core::Mode::Item] {
            let looks = crate::gpu::Look::pair(&app.display, mode).map(|mut look| {
                look.fade_small_wire = true;
                look
            });
            for normal in looks {
                let mut cycles = normal;
                cycles_raster_look(&mut cycles);
                assert_eq!(cycles.overlay, normal.overlay);
                assert_eq!(cycles.opacity, normal.opacity);
                assert_eq!(cycles.plain_wire, normal.plain_wire);
                assert_eq!(cycles.colored, normal.colored);
                assert_eq!(cycles.fades_small_wire(), normal.fades_small_wire());
                assert_eq!(cycles.style, normal.style);
                assert_eq!(cycles.transparency, normal.transparency);
            }
        }
    }

    #[test]
    fn cycles_view_tints_selected_polygons() {
        use crate::view_display::Style;
        let mut app = app();
        for style in [Style::Wireframe, Style::Solid, Style::Advanced] {
            app.display.settings.active.style = style;
            let [mut active, _] =
                crate::gpu::Look::pair(&app.display, operandi_core::Mode::Polygon);
            assert!(!active.marks_only);
            cycles_raster_look(&mut active);
            assert!(active.marks_only, "selected faces tint the Cycles picture");
            assert_ne!(active.style, Style::Wireframe, "raster supplies depth");
        }
    }

    #[test]
    fn cycles_view_tints_selected_polygons_over_picture() {
        selected_polygons_over_picture(false);
    }

    #[test]
    fn cycles_view_tints_selected_polygons_on_subdivision() {
        selected_polygons_over_picture(true);
    }

    fn selected_polygons_over_picture(smooth: bool) {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            return;
        };
        let mut app = app();
        let ctx = egui::Context::default();
        let size = vec2(800., 600.);
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.yaw += 0.5;
        app.camera.pitch -= 0.35;
        app.camera.distance = 6.;
        app.run(operandi_core::Command::Mode(operandi_core::Mode::Polygon));
        let id = app.editor.scene.items[0].id;
        app.editor.scene.select_item(Some(id));
        if smooth {
            crate::subd_gpu::set_min_pieces(0);
            app.run(operandi_core::Command::ToggleSubdivision(
                operandi_core::subdivision::Toggle::Subdivision,
            ));
        }
        app.frame(false);
        app.display.settings.drawing.grid = false;
        enable_test_view(&mut app);
        let picture = |app: &mut Operandi| {
            draw(app, &ctx, size, vec![]);
            app.viewport_gpu.as_ref().unwrap().read_views().remove(0).2
        };
        draw(&mut app, &ctx, size, vec![]);
        deliver(&mut app);
        let plain = picture(&mut app);
        assert!(plain.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));

        // Five of the six faces, so visible faces are selected without using
        // the whole-item selection path.
        app.editor.scene.selection.faces = vec![0u32, 1, 2, 3, 4].into();
        let selected = picture(&mut app);
        let fill = crate::theme::viewport::selection_fill().to_array();
        let distance = |pixel: &[u8; 4]| {
            (0..3)
                .map(|c| i32::from(pixel[c].abs_diff(fill[c])))
                .sum::<i32>()
        };
        let tinted = plain
            .as_chunks::<4>()
            .0
            .iter()
            .zip(selected.as_chunks::<4>().0)
            .filter(|(before, after)| distance(after) + 20 < distance(before))
            .count();
        assert!(
            tinted > 15_000,
            "selected faces cover an area ({tinted} pixels)"
        );

        app.editor.scene.selection.faces.clear();
        assert_eq!(picture(&mut app), plain, "deselection removes the fill");
        crate::subd_gpu::set_min_pieces(operandi_core::subdivision::PATCH_MIN_PIECES);
    }

    /// New views start with their inactive meshes in Wireframe; over a
    /// Cycles or Storm picture that wire is as faint as the active meshes'.
    #[test]
    fn a_wireframe_group_draws_its_wire_as_an_overlay_over_the_picture() {
        use crate::view_display::{Overlay, Style, WIRE_OPACITY};
        let mut app = app();
        app.display = app.new_view_display();
        let mode = app.editor.scene.selection.mode;
        let looks = |app: &Operandi| {
            let mut looks = crate::gpu::Look::pair(&app.display, mode);
            app.wire_group_over_picture(&mut looks);
            looks
        };
        let [active, inactive] = looks(&app);
        assert_eq!(inactive.style, Style::Wireframe);
        assert_eq!(inactive.opacity, f32::from(WIRE_OPACITY) / 100.);
        assert_eq!(inactive.opacity, active.opacity);
        app.display.settings.inactive.overlay = Overlay::None;
        app.display.settings.drawing.item_mode_wireframe = false;
        assert_eq!(looks(&app)[1].overlay, Overlay::None);
    }

    #[test]
    fn storm_view_keeps_the_wireframe_overlay() {
        // #1122: the Wireframe toggle works over Storm's picture.
        use crate::view_display::{Overlay, Style};
        let mut app = app();
        for overlay in [Overlay::Uniform, Overlay::Colored, Overlay::None] {
            app.display.settings.active.overlay = overlay;
            for normal in crate::gpu::Look::pair(&app.display, operandi_core::Mode::Polygon) {
                let mut storm = normal;
                storm_raster_look(&mut storm);
                assert_eq!(storm.style, Style::Wireframe, "Storm draws the fill");
                // #1229: but the selected polygons still tint its picture.
                assert!(storm.marks_only && !normal.marks_only);
                assert_eq!(storm.overlay, normal.overlay);
                assert_eq!(storm.opacity, normal.opacity);
            }
        }
    }

    #[test]
    fn cycles_view_command_toggles_or_reports_unavailable() {
        let mut app = app();
        let view = app.active_view;
        let style = app.display.settings.active.style;
        app.execute("operandi.view.cycles");
        let state = app.commands.state(&app, COMMAND).unwrap();
        if operandi_cycles::available() {
            assert!(state.on && app.cycles_on(view));
            app.execute("operandi.view.cycles");
            assert!(!app.cycles_on(view));
            assert_eq!(app.display.settings.active.style, style);
            app.execute("operandi.view.cycles on:true");
            app.split_view();
            let second_view = app.active_view;
            assert_ne!(second_view, view);
            app.execute("operandi.view.cycles on:true");
            assert!(app.cycles_on(second_view));
            assert!(!app.cycles_on(view));
            app.close_view(second_view);
            assert!(!app.cycles_on(second_view));
        } else {
            assert_eq!(state.unavailable.as_deref(), Some(UNAVAILABLE));
            assert_eq!(app.status, UNAVAILABLE);
            assert!(!app.cycles_on(view));
        }
    }

    #[test]
    fn cycles_view_split_pane_starts_on_a_physical_pixel() {
        let mut app = app();
        app.split_view();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("simulation-scale"), 2_f32));
        draw(&mut app, &ctx, vec2(981.375, 705.75), vec![]);
        let rect = app.view_rects[&app.active_view];
        assert!(rect.is_positive());
        for point in [rect.left(), rect.top(), rect.right(), rect.bottom()] {
            let physical = point * ctx.pixels_per_point();
            assert_eq!(physical, physical.round());
        }
    }

    #[test]
    fn cycles_view_partial_blocks_preserve_the_camera_ray_at_every_pixel() {
        let mut app = app();
        enable_test_view(&mut app);
        let [w, h] = [13_u32, 9_u32];
        app.cycles_frame(&egui::Context::default(), app.active_view, [w, h]);
        let original = requested(&app).preview;
        let d = 4;
        let low = block_request(original.clone(), d);
        let aspect = f64::from(low.width) / f64::from(low.height);
        let tan = original.view.half_height_tan;
        for y in 0..h {
            for x in 0..w {
                // Follow the ray through this display pixel's centre onto
                // the actual (padded and shifted) low-resolution camera film.
                let ray_x = (2. * (f64::from(x) + 0.5) - f64::from(w)) * tan / f64::from(h);
                let ray_y = (f64::from(h) - 2. * (f64::from(y) + 0.5)) * tan / f64::from(h);
                let u = (1. + ray_x / (low.view.half_height_tan * aspect) - low.view.shift[0]) / 2.;
                let v = (1. - ray_y / low.view.half_height_tan + low.view.shift[1]) / 2.;
                assert_eq!((u * f64::from(low.width)) as u32, x / d);
                assert_eq!((v * f64::from(low.height)) as u32, y / d);
            }
        }
    }

    #[test]
    fn cycles_view_subdivision_cap_reduces_export_without_editing_the_scene() {
        use operandi_core::subdivision::{Toggle, toggle};
        let mut app = app();
        let item = &mut app.editor.scene.items[0];
        let all: Vec<u32> = (0..item.mesh.faces.len() as u32).collect();
        item.mesh = toggle(&item.mesh, &all, Toggle::CatmullClark)
            .unwrap()
            .into();
        let scene = &app.editor.scene;
        let triangles = |scene: &Scene| {
            operandi_cycles::scene_meshes_at(scene, false).unwrap()[0]
                .triangles
                .len()
        };
        assert_eq!(triangles(scene), 6 * 32);
        assert_eq!(triangles(&capped_scene(scene, 1)), 6 * 8);
        assert_eq!(triangles(scene), 6 * 32);
    }

    #[test]
    fn cycles_view_orthographic_and_camera_fallbacks_discard_the_request() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, view, PIXELS);
        app.camera.view = View::Top;
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        assert!(cycles.wanted.is_none());
        assert_eq!(cycles.note, Some(PERSPECTIVE_ONLY));

        app.camera.view = View::Perspective;
        app.camera.through = true;
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        assert!(app.storm_views.cycles.as_ref().unwrap().wanted.is_none());
    }

    #[test]
    fn cycles_view_gpu_upscales_blocks_and_keeps_the_grid_during_orbit() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            eprintln!("Skipped block readback: no graphics adapter");
            return;
        };
        let mut app = app();
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.pitch = 0.6;
        app.camera.distance = 6.;
        app.display.settings.drawing.grid = false;
        app.display.settings.drawing.grid_axes = false;
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        let window = vec2(813., 609.);
        draw(&mut app, &ctx, window, vec![]);
        let view = app.active_view;
        let req = requested(&app).preview;
        let size = [req.width, req.height];
        let d = 32;
        assert!(size.iter().any(|n| n % d != 0));
        let [w, h] = size.map(|n| n.div_ceil(d));
        let colour = |x: u32, y: u32| [x as u8, y as u8, 200, 255];
        let rgba = (0..h)
            .flat_map(|y| (0..w).flat_map(move |x| colour(x, y)))
            .collect();
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        cycles.picture = Some(ViewportPicture {
            pixel_size: d,
            width: w,
            height: h,
            key: 1,
            rgba: Arc::new(rgba),
            hide_overlays: true,
            depth: None,
            perspective: true,
            near_or_range: 0.,
            own_sky: true,
            light: None,
        });
        app.camera.yaw += 0.1;
        draw(&mut app, &ctx, window, vec![]);
        assert!(app.cycles_hides_overlays());
        let (drawn, bytes) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
        assert_eq!(drawn, size);
        for (pixel, value) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let x = pixel as u32 % size[0];
            let y = pixel as u32 / size[0];
            assert_eq!(*value, colour(x / d, y / d), "viewport pixel ({x}, {y})");
        }
        app.display.settings.drawing.grid = true;
        draw(&mut app, &ctx, window, vec![]);
        assert!(app.cycles_hides_overlays(), "the picture is still coarse");
        let (drawn, with_grid) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
        assert_eq!(drawn, size);
        assert!(
            with_grid
                .as_chunks::<4>()
                .0
                .iter()
                .zip(bytes.as_chunks::<4>().0)
                .any(|(grid, background)| grid != background),
            "the enabled grid must be drawn over the coarse orbit picture"
        );
    }

    #[test]
    fn cycles_view_grid_matches_shaded_occlusion() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            eprintln!("Skipped grid readback: no graphics adapter");
            return;
        };
        let mut app = app();
        let ctx = egui::Context::default();
        let size = vec2(800., 600.);
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.yaw = 0.3;
        app.camera.pitch = 0.6;
        app.camera.distance = 6.;
        app.display.settings.active.style = crate::view_display::Style::Solid;
        app.display.settings.inactive.style = crate::view_display::Style::Solid;
        app.display.settings.active.overlay = crate::view_display::Overlay::None;
        app.display.settings.inactive.overlay = crate::view_display::Overlay::None;
        app.display.settings.drawing.grid = false;
        app.display.settings.drawing.faded_grid = false;
        let capture = |app: &mut Operandi| {
            draw(app, &ctx, size, vec![]);
            app.viewport_gpu
                .as_ref()
                .unwrap()
                .read_view(app.active_view)
                .unwrap()
                .1
        };
        let shaded = capture(&mut app);
        app.display.settings.drawing.grid = true;
        let shaded_grid = capture(&mut app);

        enable_test_view(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        deliver(&mut app);
        let cycles_grid = capture(&mut app);
        app.display.settings.drawing.grid = false;
        let cycles = capture(&mut app);
        assert!(cycles.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));

        let mut hidden = 0;
        let mut visible = 0;
        for ((shaded, shaded_grid), (cycles, cycles_grid)) in shaded
            .as_chunks::<4>()
            .0
            .iter()
            .zip(shaded_grid.as_chunks::<4>().0)
            .zip(
                cycles
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(cycles_grid.as_chunks::<4>().0),
            )
        {
            if shaded[3] != 255 {
                continue;
            }
            let changed =
                |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 2);
            if shaded == shaded_grid {
                assert!(!changed(cycles, cycles_grid), "grid behind the box");
                hidden += 1;
            } else if changed(shaded, shaded_grid) && changed(cycles, cycles_grid) {
                visible += 1;
            }
        }
        assert!(hidden > 0 && visible > 0, "grid crosses the box");
    }

    #[test]
    fn cycles_view_composites_colour_under_mesh_wire_and_selection() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            return;
        };
        let mut app = app();
        let ctx = egui::Context::default();
        let size = vec2(800., 600.);
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.yaw += 0.5;
        app.camera.pitch -= 0.35;
        app.run(operandi_core::Command::Mode(operandi_core::Mode::Item));
        let id = app.editor.scene.items[0].id;
        app.editor.scene.select_item(Some(id));
        app.frame(false);
        app.display.settings.active.overlay = crate::view_display::Overlay::None;
        app.display.settings.inactive.overlay = crate::view_display::Overlay::None;
        app.display.settings.drawing.item_mode_wireframe = false;
        app.display.settings.drawing.grid = false;

        enable_test_view(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        deliver(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
        let selection = crate::theme::viewport::selection();
        assert!(
            picture.as_chunks::<4>().0.iter().any(|pixel| {
                pixel[0].abs_diff(selection.r()) < 40
                    && pixel[1].abs_diff(selection.g()) < 40
                    && pixel[2].abs_diff(selection.b()) < 40
                    && pixel[3] == 255
            }),
            "selection draws over Cycles colour"
        );

        app.editor.scene.select_item(None);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
        app.display.settings.drawing.item_mode_wireframe = true;
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, with_wire) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert_ne!(
            picture, with_wire,
            "the Item mode wire setting changes the Cycles overlay"
        );
        app.set_cycles_view(false);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(!picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
    }

    /// Jason 2026-12-20: with a backdrop in the scene, Storm's meshes looked
    /// see-through, because the backdrop drew over Storm's picture with no
    /// depth test. Storm's meshes now cover it; its empty background still
    /// shows it (BD-10).
    #[test]
    fn storm_meshes_cover_backdrops() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            eprintln!("Skipped Storm backdrop readback: no graphics adapter");
            return;
        };
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut app = Operandi::empty();
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        // The live picture is Perspective only: look down at the Top backdrop.
        app.camera.pitch = 1.3;
        app.camera.distance = 6.;
        app.display.settings.drawing.grid = false;
        app.display.settings.drawing.grid_axes = false;
        let dir = std::env::temp_dir().join(format!("operandi-storm-bd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("orange.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([255, 128, 0]))
            .save(&path)
            .unwrap();
        app.backdrop_from_file(&path, operandi_core::backdrop::Projection::Top);
        let backdrops = app.editor.scene.items.iter();
        assert!(
            backdrops.filter(|i| i.backdrop.is_some()).count() == 1,
            "{}",
            app.status
        );
        let size = vec2(800., 600.);
        enable_test_view(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        let view = app.active_view;
        let ([w, h], plain) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
        let centre = |bytes: &[u8]| bytes.as_chunks::<4>().0[((h / 2) * w + w / 2) as usize];
        assert!(
            centre(&plain)[0] > 200,
            "the backdrop is in the middle of the view"
        );
        // Storm's picture, all one thing: a mesh near the camera, or its
        // empty background (no distance).
        const MESH: [u8; 4] = [0, 0, 255, 255];
        const EMPTY: [u8; 4] = [90, 90, 90, 255];
        let mut storm_shows = |colour: [u8; 4], z: f32, key: u64| {
            let pixels = (w * h) as usize;
            let rgba = colour.repeat(pixels);
            let depth = z.to_le_bytes().repeat(pixels);
            let cycles = app.storm_views.cycles.as_mut().unwrap();
            cycles.picture = Some(ViewportPicture {
                key,
                pixel_size: 1,
                hide_overlays: false,
                width: w,
                height: h,
                rgba: Arc::new(rgba),
                depth: Some(Arc::new(depth)),
                perspective: false,
                near_or_range: 100.,
                own_sky: true,
                light: None,
            });
            // At this pose and full size: Operandi's overlays draw with it
            // (otherwise the view shows only the picture).
            cycles.picture_current = true;
            draw(&mut app, &ctx, size, vec![]);
            let (_, bytes) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
            centre(&bytes)
        };
        assert_eq!(
            storm_shows(MESH, 1., 1),
            MESH,
            "Storm's mesh covers the backdrop"
        );
        assert_ne!(
            storm_shows(EMPTY, f32::INFINITY, 2),
            EMPTY,
            "the backdrop shows over the background"
        );
    }

    /// Jason 2026-12-21: with no environment in the scene, Storm's empty
    /// background no longer paints a sky of its own over the view: the
    /// view's own background shows there. With an environment, Storm's sky
    /// stays.
    #[test]
    fn storm_without_an_environment_shows_the_view_background() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            eprintln!("Skipped Storm background readback: no graphics adapter");
            return;
        };
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut app = Operandi::empty();
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.pitch = 1.3;
        app.camera.distance = 6.;
        app.display.settings.drawing.grid = false;
        app.display.settings.drawing.grid_axes = false;
        let size = vec2(800., 600.);
        enable_test_view(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        let view = app.active_view;
        let ([w, h], plain) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
        let centre = |bytes: &[u8]| bytes.as_chunks::<4>().0[((h / 2) * w + w / 2) as usize];
        const SKY: [u8; 4] = [200, 210, 220, 255];
        let mut storm_shows = |own_sky: bool, key: u64| {
            let pixels = (w * h) as usize;
            let cycles = app.storm_views.cycles.as_mut().unwrap();
            cycles.picture = Some(ViewportPicture {
                key,
                pixel_size: 1,
                hide_overlays: false,
                width: w,
                height: h,
                rgba: Arc::new(SKY.repeat(pixels)),
                depth: Some(Arc::new(f32::INFINITY.to_le_bytes().repeat(pixels))),
                perspective: false,
                near_or_range: 100.,
                own_sky,
                light: None,
            });
            cycles.picture_current = true;
            draw(&mut app, &ctx, size, vec![]);
            let (_, bytes) = app.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
            centre(&bytes)
        };
        assert_eq!(
            storm_shows(true, 1),
            SKY,
            "with an environment, Storm's sky"
        );
        assert_eq!(
            storm_shows(false, 2),
            centre(&plain),
            "without one, the view's own background"
        );
    }
}
