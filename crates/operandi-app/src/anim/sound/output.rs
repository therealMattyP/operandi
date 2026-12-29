//! The machine's sound output, opened on a thread of its own when there is
//! something to hear and closed again after a while without. Opening can
//! take a moment (a sleeping headset), and the window never waits for it.
//!
//! Without an output, or when it goes away, everything else works and the
//! status line says so once (TA-61).
use super::mixer::Mixer;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[path = "output_cpal.rs"]
mod device;

#[cfg(target_os = "linux")]
#[path = "output_alsa.rs"]
mod device;

/// Other systems have no sound output yet.
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod device {
    pub(super) struct Stream;
    pub(super) fn open(_: super::SharedMixer, _: super::Lost) -> Result<Stream, String> {
        Err("this system isn't supported".into())
    }
}

/// How long the output stays open with nothing to hear.
const IDLE: Duration = Duration::from_secs(30);
/// An output that went away sooner than this after opening isn't opened
/// again until the next sound, so a broken one can't go round for ever.
const STEADY: Duration = Duration::from_secs(1);

pub(super) type SharedMixer = Arc<Mutex<Mixer>>;
/// Called by a device whose output is gone, with the reason.
pub(super) type Lost = Box<dyn Fn(String) + Send>;

enum Ask {
    Open,
    Lost(String),
}

/// The output as the timeline sees it.
#[derive(Default)]
pub(crate) struct Speaker {
    mixer: SharedMixer,
    /// The thread, once something was to be heard.
    asks: Option<Sender<Ask>>,
    /// Why there is no sound, until the status line has said it.
    trouble: Arc<Mutex<Option<String>>>,
}

pub(super) fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Speaker {
    pub(crate) fn mixer(&self) -> MutexGuard<'_, Mixer> {
        lock(&self.mixer)
    }

    /// Makes sure the output is open or opening. Tests have none: they
    /// fill from the mixer themselves.
    pub(crate) fn open(&mut self) {
        if cfg!(test) {
            return;
        }
        let asks = self.asks.get_or_insert_with(|| {
            let (send, receive) = channel();
            let (mixer, trouble) = (self.mixer.clone(), self.trouble.clone());
            let lost = send.clone();
            let thread = std::thread::Builder::new().name("timeline sound".into());
            let started = thread.spawn(move || run(&receive, &lost, &mixer, &trouble));
            if let Err(e) = started {
                *lock(&self.trouble) = Some(e.to_string());
            }
            send
        });
        let _ = asks.send(Ask::Open);
    }

    /// Why nothing can be heard, the first time it is asked for.
    pub(crate) fn take_trouble(&self) -> Option<String> {
        lock(&self.trouble).take()
    }
}

/// The output's thread: owns the open device. `lost` is its own sender, so
/// the thread lives as long as the app.
fn run(
    asks: &Receiver<Ask>,
    lost: &Sender<Ask>,
    mixer: &SharedMixer,
    trouble: &Mutex<Option<String>>,
) {
    let mut open: Option<(device::Stream, Instant)> = None;
    let mut told = false;
    loop {
        let why = match asks.recv_timeout(IDLE) {
            Ok(Ask::Open) if open.is_some() => continue,
            Ok(Ask::Open) => None,
            Ok(Ask::Lost(why)) => {
                let Some((stream, since)) = open.take() else {
                    continue;
                };
                drop(stream);
                lock(mixer).cut();
                (since.elapsed() < STEADY).then_some(why)
            }
            Err(RecvTimeoutError::Timeout) => {
                if open.is_some() && lock(mixer).idle(IDLE, Instant::now()) {
                    open = None;
                    lock(mixer).cut();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Headphones pulled out: go on with what is there now.
        let opened = match why {
            Some(why) => Err(why),
            None => {
                let lost = lost.clone();
                let tell = move |why| {
                    let _ = lost.send(Ask::Lost(why));
                };
                device::open(mixer.clone(), Box::new(tell))
            }
        };
        match opened {
            Ok(stream) => {
                open = Some((stream, Instant::now()));
                told = false;
            }
            Err(why) if !told => {
                *lock(trouble) = Some(why);
                told = true;
            }
            Err(_) => {}
        }
    }
}
