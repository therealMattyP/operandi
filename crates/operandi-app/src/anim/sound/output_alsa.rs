//! The default sound output on Linux, through the system's ALSA library
//! (PipeWire and PulseAudio stand behind its "default" output on a desktop).
//!
//! The library is loaded when the first sound plays, so building Operandi
//! needs no sound package and it starts on a computer without one. The few
//! declarations below are written from ALSA's public documentation.
use super::{Lost, SharedMixer, lock};
use libloading::{Library, Symbol};
use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

const LIBRARY: &str = "libasound.so.2";
const OUTPUT: &CStr = c"default";
const CHANNELS: usize = 2;
const RATE: u32 = 48_000;
/// How far ahead the output is filled, and how much at a time.
const LATENCY_MICROSECONDS: c_uint = 50_000;
const BLOCK: usize = 480;
/// Silence played first, a little more than the output holds: a sleeping
/// output takes that much at once and then nothing until it is awake. The
/// sound itself starts after that, in step.
const WAKING_BLOCKS: usize = 8;

// Values of ALSA's enums (pcm.h).
const STREAM_PLAYBACK: c_int = 0;
#[cfg(target_endian = "little")]
const FORMAT_FLOAT: c_int = 14;
#[cfg(target_endian = "big")]
const FORMAT_FLOAT: c_int = 15;
const ACCESS_INTERLEAVED: c_int = 3;

type Open = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type SetParams =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long;
type Recover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type OnHandle = unsafe extern "C" fn(*mut c_void) -> c_int;
type ErrorText = unsafe extern "C" fn(c_int) -> *const c_char;

/// An open output, closed when dropped.
struct Pcm {
    handle: *mut c_void,
    write: Write,
    recover: Recover,
    drop_queued: OnHandle,
    close: OnHandle,
    error_text: ErrorText,
    /// Keeps the functions above loaded.
    _library: Library,
}

// SAFETY: a pcm handle may be used from any one thread at a time; `Pcm`
// is moved to the thread that fills it and never shared.
unsafe impl Send for Pcm {}

impl Pcm {
    fn open() -> Result<Pcm, String> {
        let missing = |e: libloading::Error| format!("ALSA isn't installed ({e})");
        // SAFETY: loading the system's own sound library, whose
        // initialisers have no requirements.
        let library = unsafe { Library::new(LIBRARY) }.map_err(missing)?;
        // SAFETY: each type is that function's documented C signature. The
        // plain function pointers stay valid because `library` is kept
        // beside them in `Pcm`.
        let (open, set_params, write, recover, drop_queued, close, error_text) = unsafe {
            let open: Symbol<Open> = library.get(b"snd_pcm_open\0").map_err(missing)?;
            let set: Symbol<SetParams> = library.get(b"snd_pcm_set_params\0").map_err(missing)?;
            let write: Symbol<Write> = library.get(b"snd_pcm_writei\0").map_err(missing)?;
            let recover: Symbol<Recover> = library.get(b"snd_pcm_recover\0").map_err(missing)?;
            let drop: Symbol<OnHandle> = library.get(b"snd_pcm_drop\0").map_err(missing)?;
            let close: Symbol<OnHandle> = library.get(b"snd_pcm_close\0").map_err(missing)?;
            let text: Symbol<ErrorText> = library.get(b"snd_strerror\0").map_err(missing)?;
            (*open, *set, *write, *recover, *drop, *close, *text)
        };
        let mut handle = null_mut();
        // SAFETY: `handle` is a valid place for the new handle and the
        // name is a C string; mode 0 is the usual blocking output.
        let opened = unsafe { open(&mut handle, OUTPUT.as_ptr(), STREAM_PLAYBACK, 0) };
        if opened < 0 {
            let why = text(error_text, opened);
            return Err(format!("no sound output could be opened ({why})"));
        }
        let pcm = Pcm {
            handle,
            write,
            recover,
            drop_queued,
            close,
            error_text,
            _library: library,
        };
        const RESAMPLE: c_int = 1;
        // SAFETY: the handle was just opened.
        let set = unsafe {
            set_params(
                pcm.handle,
                FORMAT_FLOAT,
                ACCESS_INTERLEAVED,
                CHANNELS as c_uint,
                RATE,
                RESAMPLE,
                LATENCY_MICROSECONDS,
            )
        };
        if set < 0 {
            return Err(text(error_text, set));
        }
        Ok(pcm)
    }

    /// Queues `samples`, waiting for room.
    fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        const QUIETLY: c_int = 1;
        let mut left = samples;
        while !left.is_empty() {
            let frames = (left.len() / CHANNELS) as c_ulong;
            // SAFETY: `left` holds `frames` frames of CHANNELS floats, as
            // set in `open`; ALSA reads no more than that.
            let written = unsafe { (self.write)(self.handle, left.as_ptr().cast(), frames) };
            if let Ok(written) = usize::try_from(written) {
                left = &left[(written * CHANNELS).min(left.len())..];
                continue;
            }
            // SAFETY: the handle is open; this restarts it after a gap or
            // the computer's sleep.
            let again = unsafe { (self.recover)(self.handle, written as c_int, QUIETLY) };
            if again < 0 {
                return Err(text(self.error_text, again));
            }
        }
        Ok(())
    }
}

impl Drop for Pcm {
    fn drop(&mut self) {
        // SAFETY: the handle is open and not used after this. What is
        // still queued is dropped, not played out.
        unsafe {
            (self.drop_queued)(self.handle);
            (self.close)(self.handle);
        }
    }
}

fn text(error_text: ErrorText, code: c_int) -> String {
    // SAFETY: ALSA returns a C string that is never freed, or null.
    unsafe {
        let text = error_text(code);
        if text.is_null() {
            return format!("ALSA error {code}");
        }
        CStr::from_ptr(text).to_string_lossy().into_owned()
    }
}

/// Plays until dropped.
pub(super) struct Stream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub(super) fn open(mixer: SharedMixer, lost: Lost) -> Result<Stream, String> {
    let mut pcm = Pcm::open()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let fill = move || {
        let mut block = [0f32; BLOCK * CHANNELS];
        let mut waking = WAKING_BLOCKS;
        while !stopped.load(Ordering::Relaxed) {
            if waking > 0 {
                waking -= 1;
            } else {
                lock(&mixer).fill(&mut block, CHANNELS, RATE, Instant::now());
            }
            if let Err(why) = pcm.write(&block) {
                lost(why);
                return;
            }
        }
    };
    let thread = std::thread::Builder::new().name("timeline sound output".into());
    let thread = thread.spawn(fill).map_err(|e| e.to_string())?;
    Ok(Stream {
        stop,
        thread: Some(thread),
    })
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
