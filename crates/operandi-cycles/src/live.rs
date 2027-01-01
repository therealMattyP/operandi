//! The live Cycles viewport: one interactive Cycles session that keeps
//! running, the way Blender's viewport works. Each [`LiveSession::update`]
//! hands Cycles the scene, settings, camera and size and restarts sampling
//! in the running session (no new thread, device or kernels; unchanged
//! meshes, images and lights stay loaded). Cycles picks a coarse start
//! resolution after each update, refines it, denoises from the denoise
//! start sample on and stops once the picture converges, then waits for
//! the next update. Pictures and progress arrive on Cycles' threads in a
//! [`LiveFeed`], tagged with the update ("generation") they belong to.
use crate::{PreparedMeshes, Settings};
use operandi_core::Result;
use std::ffi::{c_char, c_void};
use std::sync::{Arc, Mutex, OnceLock};

/// `OcControl.on_live` (operandi_cycles.h): user, generation, rgba,
/// distance, width, height, samples done, samples total, state, message.
#[cfg_attr(not(feature = "cycles"), allow(dead_code))]
pub(crate) type OnLive = unsafe extern "C" fn(
    *mut c_void,
    u64,
    *const f32,
    *const f32,
    u32,
    u32,
    u32,
    u32,
    u32,
    *const c_char,
);

/// `OC_LIVE_*` states.
pub const PICTURE: u32 = 0;
pub const DONE: u32 = 2;
pub const FAILED: u32 = 3;

/// A picture from the live session: linear RGBA floats, top row first.
/// While the camera moves it can be smaller than the view (Cycles' start
/// resolution), to be stretched over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LivePicture {
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<f32>,
    /// Each pixel's distance along the view axis, top row first
    /// ([`NOTHING_HIT`] or more for the background); empty when unknown.
    pub distance: Arc<Vec<f32>>,
    /// The samples this picture holds (0: not told).
    pub samples: u32,
}

/// [`LivePicture::distance`] where a ray hit nothing.
pub const NOTHING_HIT: f32 = 1e9;

/// How far the live render of one generation is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveProgress {
    pub generation: u64,
    pub samples_done: u32,
    pub samples_total: u32,
    /// No more work until the next update (the picture converged).
    pub done: bool,
    pub error: Option<String>,
    /// Render kernels (Cycles' graphics card programs) loaded so far, of how
    /// many. Only while Cycles waits for them, which only a Mac does.
    pub kernels: Option<(u32, u32)>,
}

/// The counts in Cycles' "12 / 80 render kernels loaded (...)" status
/// (`MetalDevice::is_ready`); `None` for any other status.
pub(crate) fn kernels_loaded(status: &str) -> Option<(u32, u32)> {
    let (counts, _) = status.split_once(" render kernels loaded")?;
    let (loaded, total) = counts.split_once(" / ")?;
    Some((loaded.parse().ok()?, total.parse().ok()?))
}

/// What the live session sends back, shared with Cycles' threads.
#[derive(Default)]
pub struct LiveFeed {
    state: Mutex<FeedState>,
    wake: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

#[derive(Default)]
struct FeedState {
    picture: Option<LivePicture>,
    /// A picture arrived that nobody has taken yet.
    fresh: bool,
    progress: LiveProgress,
}

impl LiveFeed {
    /// Called (on Cycles' threads) whenever a picture or progress arrives,
    /// e.g. to repaint the view. Set once.
    pub fn set_wake(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake.set(Box::new(wake));
    }

    /// The newest picture, if one arrived since the last call.
    pub fn take_picture(&self) -> Option<LivePicture> {
        let mut state = self.lock();
        if !state.fresh {
            return None;
        }
        state.fresh = false;
        state.picture.clone()
    }

    /// The newest generation's progress.
    pub fn progress(&self) -> LiveProgress {
        self.lock().progress.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FeedState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wake(&self) {
        if let Some(wake) = self.wake.get() {
            wake();
        }
    }

    /// Keeps `rgba` (width * height * 4 floats) as the newest picture.
    /// The session calls it; a caller's tests may too.
    pub fn receive_picture(&self, generation: u64, rgba: &[f32], width: u32, height: u32) {
        self.receive_picture_with(generation, rgba, None, [width, height], 0);
    }

    /// [`Self::receive_picture`] with its samples and distances. Without
    /// distances the last ones stay while the pose and size do: Cycles
    /// sends them once.
    pub fn receive_picture_with(
        &self,
        generation: u64,
        rgba: &[f32],
        distance: Option<&[f32]>,
        [width, height]: [u32; 2],
        samples: u32,
    ) {
        {
            let mut state = self.lock();
            if generation < state.progress.generation {
                return;
            }
            let picture = state.picture.get_or_insert_with(LivePicture::default);
            let same_pose =
                (picture.generation, picture.width, picture.height) == (generation, width, height);
            match distance {
                Some(distance) => picture.distance = Arc::new(distance.to_vec()),
                None if !same_pose => picture.distance = Arc::default(),
                None => {}
            }
            picture.samples = samples;
            picture.generation = generation;
            picture.width = width;
            picture.height = height;
            picture.rgba.clear();
            picture.rgba.extend_from_slice(rgba);
            state.fresh = true;
            if generation > state.progress.generation {
                state.progress = LiveProgress {
                    generation,
                    ..LiveProgress::default()
                };
            }
        }
        self.wake();
    }

    /// Records how far `generation` is (`live_state`: `OC_LIVE_*`).
    /// `message` is the error of a failed render, else Cycles' status text.
    /// The session calls it; a caller's tests may too.
    pub fn receive_progress(
        &self,
        generation: u64,
        samples_done: u32,
        samples_total: u32,
        live_state: u32,
        message: Option<String>,
    ) {
        let failed = live_state == FAILED;
        {
            let mut state = self.lock();
            if generation < state.progress.generation {
                return;
            }
            state.progress = LiveProgress {
                generation,
                samples_done,
                samples_total,
                done: live_state == DONE,
                kernels: message
                    .as_deref()
                    .filter(|_| !failed)
                    .and_then(kernels_loaded),
                error: failed.then(|| message.unwrap_or_default()),
            };
        }
        self.wake();
    }

    /// Forgets pictures and progress (a fresh session starts at 0).
    #[cfg_attr(not(feature = "cycles"), allow(dead_code))]
    fn clear(&self) {
        *self.lock() = FeedState::default();
    }
}

/// The device the live session renders on, after an update.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveReport {
    pub generation: u64,
    pub device: String,
    pub used_gpu: bool,
    pub denoised: bool,
}

/// One running Cycles session for one viewport. Dropping it cancels the
/// render and waits for Cycles' thread to stop.
pub struct LiveSession {
    // Declared first: dropped (and stopped) before the feed it writes to.
    #[cfg(feature = "cycles")]
    raw: Option<crate::ffi::live::RawLive>,
    feed: Arc<LiveFeed>,
    generation: u64,
    /// The image files the running session read (`image_files`).
    images: Vec<(String, Option<(u64, std::time::SystemTime)>)>,
}

impl Default for LiveSession {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveSession {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "cycles")]
            raw: None,
            feed: Arc::default(),
            generation: 0,
            images: Vec::new(),
        }
    }

    /// Where pictures and progress arrive.
    pub fn feed(&self) -> Arc<LiveFeed> {
        self.feed.clone()
    }

    /// The generation of the last update (0 before the first).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Which native session runs (tests check updates keep it).
    #[cfg(all(test, feature = "cycles"))]
    pub(crate) fn native_id(&self) -> usize {
        self.raw.as_ref().map_or(0, |r| r.id())
    }

    /// The next update's session reads `command` (a test's `TEST_THROW_*`).
    #[cfg(all(test, feature = "cycles"))]
    pub(crate) fn start_with_test_command(
        &mut self,
        command: &'static std::sync::atomic::AtomicU32,
    ) {
        let mut raw = crate::ffi::live::RawLive::new(&self.feed).unwrap();
        raw.set_test_command(command);
        self.raw = Some(raw);
    }

    /// True while a Cycles session runs.
    pub fn is_running(&self) -> bool {
        #[cfg(feature = "cycles")]
        {
            self.raw.is_some()
        }
        #[cfg(not(feature = "cycles"))]
        {
            false
        }
    }

    /// Restarts the live render with this scene and these settings (size,
    /// camera, quality) under a new generation. `fixed_resolution`: the
    /// caller sized the picture itself (a fixed navigation size), so Cycles
    /// starts at full size instead of its own coarse start resolution.
    /// Extra outputs (passes, light groups, material values) aren't
    /// rendered: the view shows the combined picture only.
    pub fn update(
        &mut self,
        prepared: &PreparedMeshes,
        settings: &Settings,
        fixed_resolution: bool,
    ) -> Result<LiveReport> {
        let mut s = settings.clone();
        s.passes.clear();
        s.values.clear();
        s.light_groups.clear();
        s.world_lightgroup = None;
        s.region = None;
        crate::checked_picture(&s, None, &crate::RenderControl::default())?;
        let images = crate::image_files(&prepared.meshes, &s);
        // Cycles keeps each image it read: start afresh when one changed
        // on disk (a new image is simply read).
        let changed = self
            .images
            .iter()
            .any(|(path, stamp)| images.iter().any(|(p, st)| p == path && st != stamp));
        self.images = images;
        if changed {
            self.release();
        }
        self.generation += 1;
        self.update_native(prepared, &s, fixed_resolution)
    }

    #[cfg(feature = "cycles")]
    fn update_native(
        &mut self,
        prepared: &PreparedMeshes,
        s: &Settings,
        fixed_resolution: bool,
    ) -> Result<LiveReport> {
        use crate::ffi::live as live_ffi;
        if self.raw.is_none() {
            self.feed.clear();
            self.raw = Some(live_ffi::RawLive::new(&self.feed)?);
        }
        let raw = self.raw.as_mut().expect("made above");
        let update = live_ffi::LiveUpdate {
            generation: self.generation,
            fixed_resolution,
        };
        let result = live_ffi::update(raw, update, prepared, s);
        if result.is_err() {
            // The bridge drops its session after an error; so do we.
            self.raw = None;
        }
        result
    }

    #[cfg(not(feature = "cycles"))]
    fn update_native(&mut self, _: &PreparedMeshes, _: &Settings, _: bool) -> Result<LiveReport> {
        Err("This build of Operandi doesn't include the Cycles renderer".into())
    }

    /// Stops the live render and lets go of everything it holds; the next
    /// update starts a fresh session.
    pub fn release(&mut self) {
        #[cfg(feature = "cycles")]
        {
            self.raw = None;
        }
        self.images.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RENDERING: u32 = 1;

    #[test]
    fn the_feed_counts_loaded_kernels_until_cycles_moves_on() {
        let feed = LiveFeed::default();
        let status = |text: &str| {
            feed.receive_progress(1, 0, 8, RENDERING, Some(text.into()));
            let progress = feed.progress();
            assert_eq!(progress.error, None);
            progress.kernels
        };
        assert_eq!(
            status("79 / 80 render kernels loaded (may take a few minutes the first time)"),
            Some((79, 80))
        );
        // Cycles' other status texts carry no count.
        assert_eq!(
            status("Loading render kernels (may take a few minutes the first time)"),
            None
        );
        assert_eq!(status("Updating Meshes"), None);
        assert_eq!(status("Sample 0/8 (3 kernels to optimize)"), None);
        assert_eq!(status(""), None);
        // An error is an error, whatever it says.
        let text = "1 / 80 render kernels loaded";
        feed.receive_progress(1, 0, 8, FAILED, Some(text.into()));
        assert_eq!(feed.progress().error.as_deref(), Some(text));
        assert_eq!(feed.progress().kernels, None);
    }
}
