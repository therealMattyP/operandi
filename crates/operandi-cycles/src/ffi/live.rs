//! The C side of the live viewport (`oc_live_*`, ABI 43); see `live.rs`.
use super::{OcControl, OcMesh, OcReport, OcSettings, check_abi, with_c_scene};
use crate::live::{LiveFeed, LiveReport, PICTURE};
use crate::{PreparedMeshes, Settings};
use operandi_core::Result;
use std::ffi::{CStr, c_char, c_void};
use std::sync::Arc;

/// The C side's live session; only ever behind a pointer.
#[repr(C)]
pub struct OcLive {
    _opaque: [u8; 0],
}

/// An `OcLive` owned by Rust, with the control block its callbacks read
/// and the feed they write to. Dropping it stops Cycles' thread first.
pub struct RawLive {
    raw: *mut OcLive,
    control: Box<OcControl>,
    /// Kept only so the feed `control.user` points at outlives the session.
    _feed: Arc<LiveFeed>,
}

// SAFETY: the C live session has no thread affinity (Cycles runs its own
// threads and locks its scene); Rust updates it through `&mut` only. The
// control block is only read, and the feed is Sync.
unsafe impl Send for RawLive {}

impl RawLive {
    pub fn new(feed: &Arc<LiveFeed>) -> Result<Self> {
        check_abi()?;
        // SAFETY: takes nothing; returns a new live session or NULL.
        let raw = unsafe { oc_live_new() };
        if raw.is_null() {
            return Err("Cycles could not make a live renderer".into());
        }
        let control = Box::new(OcControl {
            command: std::ptr::null(),
            user: Arc::as_ptr(feed) as *mut c_void,
            on_progress: None,
            on_preview: None,
            on_tile: None,
            on_device: None,
            on_live: Some(on_live),
            on_status: None,
        });
        Ok(Self {
            raw,
            control,
            _feed: feed.clone(),
        })
    }
}

impl RawLive {
    /// The C session's address, to tell sessions apart.
    #[cfg(test)]
    pub fn id(&self) -> usize {
        self.raw as usize
    }

    /// Makes Cycles read `command` (a test's `TEST_THROW_*`).
    #[cfg(test)]
    pub fn set_test_command(&mut self, command: &'static std::sync::atomic::AtomicU32) {
        self.control.command = command.as_ptr();
    }
}

impl Drop for RawLive {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from oc_live_new and is freed only here;
        // it cancels the render and joins Cycles' thread, so no callback
        // reads `control` or `feed` (dropped after this) afterwards.
        unsafe { oc_live_free(self.raw) }
    }
}

/// One update's own arguments.
pub struct LiveUpdate {
    pub generation: u64,
    pub fixed_resolution: bool,
}

/// `oc_live_update` with `prepared` and `s` (already stripped of extra
/// outputs by `LiveSession::update`).
pub fn update(
    live: &mut RawLive,
    update: LiveUpdate,
    prepared: &PreparedMeshes,
    s: &Settings,
) -> Result<LiveReport> {
    let mut outputs = super::Outputs::default();
    let keys = Some(prepared.geometry_keys.as_slice());
    let (status, report, error) =
        with_c_scene(&prepared.meshes, keys, s, &mut outputs, |raw, settings| {
            settings.denoising.live_fixed_resolution = update.fixed_resolution as u32;
            call_update(live, update.generation, raw, settings)
        })?;
    if status != 0 {
        // SAFETY: the C side always NUL-terminates `error`.
        let message = unsafe { CStr::from_ptr(error.as_ptr()) };
        return Err(message.to_string_lossy().into_owned());
    }
    // SAFETY: `report.device` starts zeroed and the C side writes a
    // NUL-terminated string into it with snprintf.
    let device = unsafe { CStr::from_ptr(report.device.as_ptr()) }.to_string_lossy();
    Ok(LiveReport {
        generation: update.generation,
        device: crate::render_device::device_label(
            &device,
            report.used_gpu != 0,
            s.gpu,
            crate::render_device::device_choice(),
        ),
        used_gpu: report.used_gpu != 0,
        denoised: report.denoised != 0,
    })
}

fn call_update(
    live: &mut RawLive,
    generation: u64,
    meshes: &[OcMesh],
    settings: &OcSettings,
) -> (i32, OcReport, [c_char; 512]) {
    let mut report = OcReport {
        device: [0; 128],
        used_gpu: 0,
        denoised: 0,
        samples: 0,
    };
    let mut error = [0 as c_char; 512];
    // SAFETY: `meshes` and `settings` (and all they point at) live through
    // the call and the C side copies what it keeps. `live.control` is
    // boxed and lives until oc_live_free, as the header asks. The live
    // pointer is valid and used through `&mut` only.
    let status = unsafe {
        oc_live_update(
            live.raw,
            generation,
            meshes.as_ptr(),
            meshes.len() as u32,
            settings,
            &mut *live.control,
            &mut report,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    (status, report, error)
}

/// `OcControl.on_live`: hands a picture or progress to the feed.
#[allow(clippy::too_many_arguments)] // The C callback's signature.
unsafe extern "C" fn on_live(
    user: *mut c_void,
    generation: u64,
    rgba: *const f32,
    distance: *const f32,
    width: u32,
    height: u32,
    samples_done: u32,
    samples_total: u32,
    state: u32,
    message: *const c_char,
) {
    // SAFETY: `user` is the feed `RawLive` keeps alive until oc_live_free
    // returns, and callbacks stop before that.
    let feed = unsafe { &*(user as *const LiveFeed) };
    if state == PICTURE {
        if rgba.is_null() {
            return;
        }
        // SAFETY: the C side passes width*height*4 floats valid for the call.
        let pixels =
            unsafe { std::slice::from_raw_parts(rgba, width as usize * height as usize * 4) };
        // SAFETY: when given, width*height floats valid for the call.
        let distance = (!distance.is_null())
            .then(|| unsafe { std::slice::from_raw_parts(distance, pixels.len() / 4) });
        feed.receive_picture_with(generation, pixels, distance, [width, height], samples_done);
        return;
    }
    // SAFETY: a NUL-terminated message borrowed for the call, or NULL.
    let message = (!message.is_null()).then(|| {
        unsafe { CStr::from_ptr(message) }
            .to_string_lossy()
            .into_owned()
    });
    feed.receive_progress(generation, samples_done, samples_total, state, message);
}

unsafe extern "C" {
    fn oc_live_new() -> *mut OcLive;
    fn oc_live_free(live: *mut OcLive);
    #[allow(clippy::too_many_arguments)] // The C signature.
    fn oc_live_update(
        live: *mut OcLive,
        generation: u64,
        meshes: *const OcMesh,
        mesh_count: u32,
        settings: *const OcSettings,
        control: *mut OcControl,
        report: *mut OcReport,
        error: *mut c_char,
        error_len: usize,
    ) -> i32;
}
