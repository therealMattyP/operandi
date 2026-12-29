//! The timeline's sound in the app (spec TA-20..61): the clip read into
//! memory, played with the animation and heard while scrubbing. The scene's
//! own part (the link, Start Time, Scrub, Mute) is core's
//! `anim/timeline_audio.rs`.
//!
//! - `follow.rs` decides which place of the clip should sound.
//! - `mixer.rs` turns that into samples, `output*.rs` hands them to the
//!   machine.
//! - `sound_ui.rs` draws the waveform, the settings and the question about
//!   a missing file.

pub(crate) mod follow;
pub(crate) mod mixer;
mod output;
#[cfg(test)]
mod sound_tests;
pub(crate) mod sound_ui;

use follow::{Follower, Moment, Order, PIECE, Reached};
use operandi_core::anim::timeline_audio::AudioClip;
use operandi_core::anim::wav_sound::WavSound;
use operandi_core::time_tick::Tick;
use operandi_core::{DocumentToken, Editor, Scene};
use output::Speaker;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

type Read = Result<WavSound, String>;

/// The scene's clip and how far reading it is.
struct Clip {
    document: DocumentToken,
    link: AudioClip,
    reading: Option<Receiver<Read>>,
    /// `None` while it is read, and when it is missing or damaged.
    sound: Option<Arc<WavSound>>,
}

/// What playback's picture did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Step {
    /// The time isn't where playback left it.
    pub moved: bool,
    /// The step went through the end of the range and round.
    pub repeated: bool,
    /// Whether the step waits for a simulation; `None` without a step.
    pub held: Option<bool>,
}

/// What a playing sound depends on besides the time; a change of any
/// starts it again at its new place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    start: Tick,
    backwards: bool,
    /// Which reading of a clip it is.
    reading: u64,
}

/// The timeline's sound, for the window's open scene.
#[derive(Default)]
pub(crate) struct TimelineSound {
    clip: Option<Clip>,
    /// Counts the clips read, so a new one is noticed.
    readings: u64,
    speaker: Speaker,
    follower: Follower,
    playing: Option<Playing>,
    /// The time playback left on the slider.
    left: Option<Tick>,
    /// Playback waits for a simulation (TA-43).
    waiting: bool,
    /// The sound went round with the range, the picture hasn't yet.
    ahead: bool,
    /// The frame a scrub last reached (TA-52: only a new one sounds).
    scrubbed: Option<i64>,
    pub(crate) ui: sound_ui::SoundUi,
}

impl TimelineSound {
    /// Once a frame: reads the scene's clip when it is a new one. Returns
    /// what went wrong, for the status line.
    pub(crate) fn update(
        &mut self,
        editor: &Editor,
        wake: impl FnOnce() + Send + 'static,
    ) -> Option<String> {
        let link = editor.scene.animation.audio.clip.as_ref();
        let document = editor.identities.document_token();
        let same = match (&self.clip, link) {
            (Some(clip), Some(link)) => clip.link == *link && clip.document == document,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.readings += 1;
            self.clip = link.map(|link| Clip {
                document,
                link: link.clone(),
                // A missing file was told about when the scene opened.
                reading: link.found().map(|path| read(path, wake)),
                sound: None,
            });
        }
        let read = self.finish_reading();
        read.or_else(|| {
            let why = self.speaker.take_trouble()?;
            Some(format!("The timeline's sound can't be heard: {why}"))
        })
    }

    fn finish_reading(&mut self) -> Option<String> {
        let clip = self.clip.as_mut()?;
        let read = match clip.reading.as_ref()?.try_recv() {
            Ok(read) => read,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("The sound file couldn't be read".into()),
        };
        clip.reading = None;
        self.readings += 1;
        match read {
            Ok(sound) => {
                clip.sound = Some(Arc::new(sound));
                None
            }
            Err(why) => Some(why),
        }
    }

    /// The file was loaded again: read it anew, though its path is the same.
    pub(crate) fn forget(&mut self) {
        self.clip = None;
    }

    fn sound(&self) -> Option<&Arc<WavSound>> {
        self.clip.as_ref()?.sound.as_ref()
    }

    /// Whether something other than playback changed the time (TA-41).
    pub(crate) fn time_moved(&self, time: Tick) -> bool {
        self.left.is_some_and(|left| left != time)
    }

    /// Keeps the sound with playback, after the picture's step; `owed` is
    /// how many frames playback is past the picture.
    pub(crate) fn follow(
        &mut self,
        scene: &Scene,
        backwards: bool,
        owed: f64,
        step: Step,
        now: Instant,
    ) {
        let audio = &scene.animation.audio;
        let real_time = scene.animation.settings.real_time;
        self.waiting = step.held.unwrap_or(self.waiting);
        self.left = Some(scene.time.current);
        let reached = if real_time {
            follow::reached(scene, owed, backwards)
        } else {
            Reached {
                time: scene.time.current,
                repeated: false,
            }
        };
        // One jump for each time round, whether the time got there first
        // or the picture did.
        let ahead = std::mem::replace(&mut self.ahead, reached.repeated) && !step.moved;
        let round = if step.repeated {
            !ahead || reached.repeated
        } else {
            reached.repeated && !ahead
        };
        let playing = Playing {
            start: audio.start,
            backwards,
            reading: self.readings,
        };
        let changed = self.playing.replace(playing) != Some(playing);
        let Some(sound) = self.sound().cloned() else {
            self.speaker.mixer().stop();
            return;
        };
        let moment = Moment {
            place: (reached.time - audio.start).seconds(),
            length: sound.seconds(),
            backwards,
            real_time,
            jumped: step.moved || round || changed,
            silent: audio.mute || self.waiting,
        };
        let sounding = self.speaker.mixer().place(now);
        match self.follower.frame(moment, sounding) {
            Order::Keep => {}
            Order::Start(place) => {
                self.speaker.mixer().play(&sound, place, backwards, now);
                self.speaker.open();
            }
            Order::Stop => self.speaker.mixer().stop(),
        }
    }

    /// Playback isn't running: ends its sound (TA-35, TA-42).
    pub(crate) fn stop(&mut self) {
        if self.playing.take().is_none() {
            return;
        }
        self.speaker.mixer().stop();
        self.follower.reset();
        self.left = None;
        self.waiting = false;
        self.ahead = false;
    }

    /// The time slider was pressed at `frame`: a press is silent (TA-52).
    pub(crate) fn scrub_from(&mut self, frame: i64) {
        self.scrubbed = Some(frame);
    }

    /// The time slider was dragged to the scene's time: a new frame plays
    /// its piece of the clip (TA-50..55).
    pub(crate) fn scrub(&mut self, scene: &Scene, now: Instant) {
        let rate = scene.time.rate;
        let frame = follow::frame_reached(rate, scene.time.current);
        let new = self.scrubbed.replace(frame) != Some(frame);
        let audio = &scene.animation.audio;
        // While it plays, playback's own sound moves (TA-41).
        if !new || !audio.scrub || audio.mute || self.playing.is_some() {
            return;
        }
        let Some(sound) = self.sound().cloned() else {
            return;
        };
        if let Some(place) = follow::scrub_place(rate, frame, audio.start, sound.seconds()) {
            self.speaker.mixer().piece(&sound, place, PIECE, now);
            self.speaker.open();
        }
    }
}

/// Reads the WAV on a thread and calls `wake` when it is there.
fn read(path: &Path, wake: impl FnOnce() + Send + 'static) -> Receiver<Read> {
    let (send, receive) = channel();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let _ = send.send(WavSound::read(&path));
        wake();
    });
    receive
}
