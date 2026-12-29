//! The timeline's sound driven through the app without a sound output: the
//! mixer's list of starts says what would be heard, and tests turn the
//! clock themselves.
use crate::tests::{box_app, pointer};
use crate::*;
use operandi_core::anim::timeline_audio::{LOAD, REMOVE};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FPS: f64 = 24.;
/// The tall strip's size in these tests.
const SIZE: egui::Vec2 = egui::vec2(1200., 300.);
/// One frame of a 60 Hz display.
const TICK: f64 = 1. / 60.;
/// The output's buffer, in seconds.
const RATE: u32 = 8_000;

struct Rig {
    app: Operandi,
    ctx: Context,
    now: Instant,
    folder: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A WAV of `seconds` whose sample rate is 8000 a second.
fn wav(path: &Path, seconds: f64) {
    let data = vec![0u8; (seconds * f64::from(RATE)) as usize * 2];
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // PCM, one channel.
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    // Two bytes a sample, 16 bits.
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    std::fs::write(path, out).unwrap();
}

impl Rig {
    /// A `seconds` long clip on a timeline from `start` to `end`, read.
    fn new(name: &str, seconds: f64, start: i64, end: i64) -> Rig {
        let folder = format!("operandi-sound-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("voice.wav");
        wav(&file, seconds);
        let mut app = box_app();
        app.execute(&format!(
            "operandi.time.settings fps:{FPS} start:-24 end:200 rangeStart:{start} rangeEnd:{end}"
        ));
        app.execute(&format!("{LOAD} filename:{{{}}}", file.display()));
        let mut rig = Rig {
            app,
            ctx: Context::default(),
            now: Instant::now(),
            folder,
        };
        rig.read();
        rig
    }

    fn read(&mut self) {
        for _ in 0..500 {
            let trouble = self.app.anim_ui.sound.update(&self.app.editor, || {});
            assert_eq!(trouble, None);
            if self.app.anim_ui.sound.sound().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the clip wasn't read: {}", self.app.status);
    }

    fn go(&mut self, frame: i64) {
        self.app
            .execute(&format!("operandi.time.set frame:{frame}"));
    }

    /// One frame of the window, `seconds` after the last; the output runs
    /// on meanwhile.
    fn frame(&mut self, seconds: f64) {
        self.now += Duration::from_secs_f64(seconds);
        let (app, now) = (&mut self.app, self.now);
        let _ = self
            .ctx
            .run(Default::default(), |ctx| app.tick_playback(ctx, now));
        let mut out = vec![0.; (seconds * f64::from(RATE)) as usize * 2];
        let mut mixer = self.app.anim_ui.sound.speaker.mixer();
        mixer.fill(&mut out, 2, RATE, self.now);
    }

    fn play_for(&mut self, seconds: f64) {
        for _ in 0..(seconds / TICK).round() as usize {
            self.frame(TICK);
        }
    }

    /// What started since the last call, to the hundredth of a second.
    fn starts(&mut self) -> Vec<(f64, bool, bool)> {
        let mut mixer = self.app.anim_ui.sound.speaker.mixer();
        let round = |s: f64| (s * 100.).round() / 100.;
        let starts = std::mem::take(&mut mixer.starts).into_iter();
        starts.map(|(at, b, p)| (round(at), b, p)).collect()
    }

    fn sounding(&self) -> Option<f64> {
        self.app.anim_ui.sound.speaker.mixer().place(self.now)
    }

    /// One drawn frame of the strip, with `events`.
    fn draw(&mut self, events: Vec<Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let _ = self.ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| app.timeline_ui(ui));
        });
    }

    fn ruler_at(&self, frame: f64) -> Pos2 {
        const ABOVE_RANGE_BAR: f32 = 15.;
        let (x, rows) = self.app.timeline_test_points(frame);
        pos2(x, rows[1] - ABOVE_RANGE_BAR)
    }

    /// Drags the slider through `frames`, pressing at the first.
    fn scrub(&mut self, frames: &[i64]) {
        let at: Vec<Pos2> = frames.iter().map(|f| self.ruler_at(*f as f64)).collect();
        self.draw(vec![Event::PointerMoved(at[0])]);
        self.draw(vec![pointer(at[0], true, Modifiers::NONE)]);
        for p in &at[1..] {
            self.draw(vec![Event::PointerMoved(*p)]);
            // Holding still.
            self.draw(vec![]);
        }
        let last = at[at.len() - 1];
        self.draw(vec![pointer(last, false, Modifiers::NONE)]);
        self.draw(vec![]);
    }

    fn with_strip(mut self) -> Rig {
        self.app.execute("operandi.anim.timeline open:tall");
        self.draw(vec![]);
        self.draw(vec![]);
        self
    }
}

/// A playback start and a scrub's piece, as `starts` lists them.
fn played(place: f64) -> (f64, bool, bool) {
    (place, false, true)
}
fn piece(place: f64) -> (f64, bool, bool) {
    (place, false, false)
}

#[test]
fn play_begins_at_the_sliders_place_and_stop_is_silent() {
    let mut rig = Rig::new("play", 4., 0, 120);
    rig.go(36);
    rig.frame(TICK);
    assert_eq!(rig.starts(), []);
    rig.app.execute("operandi.time.play");
    rig.play_for(1.);
    assert_eq!(rig.starts(), [played(1.5)], "one start, never pulled back");
    assert!((rig.sounding().unwrap() - 2.5).abs() < 0.03);
    rig.app.execute("operandi.time.play");
    rig.frame(TICK);
    assert_eq!(rig.sounding(), None);
}

#[test]
fn every_round_of_the_range_starts_the_sound_again() {
    // TA-40: frames 10 to 30 inside a 2 s clip, 21 frames a round.
    let mut rig = Rig::new("loop", 2., 10, 30);
    rig.go(20);
    rig.app.execute("operandi.time.play");
    rig.play_for(3.);
    let starts = rig.starts();
    assert_eq!(starts[0], played(0.83));
    assert_eq!(starts.len(), 4, "{starts:?}");
    for again in &starts[1..] {
        assert!((0.41..=0.44).contains(&again.0), "{starts:?}");
    }
}

#[test]
fn a_whole_clip_on_repeat_plays_whole() {
    // 2 s are frames 0 to 47.
    let mut rig = Rig::new("whole", 2., 0, 47);
    rig.app.execute("operandi.time.play");
    rig.play_for(1.9);
    assert!(rig.sounding().is_some_and(|at| at > 1.8));
    rig.play_for(4.2);
    let starts = rig.starts();
    assert_eq!(starts.len(), 4, "{starts:?}");
    assert!(starts.iter().all(|s| s.0 <= 0.03), "{starts:?}");
}

#[test]
fn a_slow_picture_does_not_disturb_the_sound() {
    // TA-36: four pictures a second.
    let mut rig = Rig::new("slow", 4., 0, 200);
    rig.app.execute("operandi.time.play");
    for _ in 0..12 {
        rig.frame(0.25);
    }
    assert_eq!(rig.starts(), [played(0.)]);
}

#[test]
fn backwards_plays_backwards_and_goes_round_too() {
    let mut rig = Rig::new("back", 4., 0, 47);
    rig.go(24);
    rig.app.execute("operandi.time.play backwards:true");
    rig.play_for(1.5);
    let starts = rig.starts();
    assert_eq!(starts[0], (1., true, true));
    assert_eq!(starts.len(), 2, "{starts:?}");
    assert!(starts[1].1 && (1.92..=1.97).contains(&starts[1].0));
}

#[test]
fn hold_and_wrap_end_with_silence() {
    for end in ["hold", "wrap"] {
        let mut rig = Rig::new(end, 4., 0, 24);
        rig.app
            .execute(&format!("operandi.time.settings endBehavior:{end}"));
        rig.app.execute("operandi.time.play");
        rig.play_for(2.);
        assert_eq!(rig.app.editor.anim.playing, None);
        assert_eq!(rig.starts(), [played(0.)], "{end}");
        assert_eq!(rig.sounding(), None, "{end}");
    }
}

#[test]
fn a_new_time_start_time_or_mute_moves_the_sound() {
    let mut rig = Rig::new("moves", 8., 0, 200);
    rig.app.execute("operandi.time.play");
    rig.play_for(0.5);
    rig.starts();
    // TA-41, by a command and by one frame only.
    rig.go(96);
    rig.frame(TICK);
    rig.play_for(0.5);
    let starts = rig.starts();
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!((4. ..4.05).contains(&starts[0].0), "{starts:?}");

    rig.app.execute("operandi.audio.settings start:24");
    rig.play_for(0.1);
    let starts = rig.starts();
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!((3.45..3.6).contains(&starts[0].0), "{starts:?}");

    // TA-33.
    rig.app.execute("operandi.audio.settings mute:true");
    rig.play_for(0.5);
    assert_eq!((rig.sounding(), rig.starts()), (None, vec![]));
    rig.app.execute("operandi.audio.settings mute:false");
    rig.play_for(0.1);
    let starts = rig.starts();
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!((4.05..4.25).contains(&starts[0].0), "{starts:?}");

    rig.app.execute(REMOVE);
    rig.frame(TICK);
    rig.app.anim_ui.sound.update(&rig.app.editor, || {});
    rig.frame(TICK);
    assert_eq!(rig.sounding(), None);
}

#[test]
fn without_play_real_time_the_sound_keeps_its_own_speed() {
    // TA-37: a frame every tick, faster than the sound; TA-40 still.
    let mut rig = Rig::new("free", 2., 0, 47);
    rig.app.execute("operandi.time.settings realTime:false");
    rig.app.execute("operandi.time.play");
    rig.play_for(0.5);
    assert_eq!(rig.starts(), [played(0.)]);
    assert!((rig.sounding().unwrap() - 0.5).abs() < 0.03);
    rig.play_for(0.5);
    assert_eq!(rig.starts(), [played(0.)], "again with the round");
}

#[test]
fn dragging_the_slider_plays_a_piece_for_each_new_frame() {
    let mut rig = Rig::new("scrub", 1., 0, 48).with_strip();
    // TA-50..52: the press at 12 is silent, each new frame sounds once.
    rig.scrub(&[12, 13, 14, 13]);
    assert_eq!(rig.starts(), [piece(0.54), piece(0.58), piece(0.54)]);
    // TA-54: past the clip's end.
    rig.scrub(&[30, 31, 32]);
    assert_eq!(rig.starts(), []);
    rig.scrub(&[22, 23, 24]);
    assert_eq!(rig.starts(), [piece(0.96)]);
}

#[test]
fn only_dragging_the_slider_is_heard() {
    // TA-53, TA-54.
    let mut rig = Rig::new("silent", 2., 0, 48).with_strip();
    let at = rig.ruler_at(20.);
    rig.draw(vec![Event::PointerMoved(at)]);
    rig.draw(vec![pointer(at, true, Modifiers::NONE)]);
    rig.draw(vec![pointer(at, false, Modifiers::NONE)]);
    rig.draw(vec![]);
    assert_eq!(rig.app.editor.scene.time.current_frame(), 20);
    rig.app.execute("operandi.time.step frames:1");
    rig.go(5);
    rig.frame(TICK);
    assert_eq!(rig.starts(), []);

    for off in ["scrub:false", "scrub:true mute:true"] {
        rig.app.execute(&format!("operandi.audio.settings {off}"));
        rig.scrub(&[10, 12, 14]);
        assert_eq!(rig.starts(), [], "{off}");
    }
}

#[test]
fn a_file_recorded_again_is_read_again() {
    let mut rig = Rig::new("again", 1., 0, 48);
    let file = rig.folder.join("voice.wav");
    wav(&file, 3.);
    rig.app
        .execute(&format!("{LOAD} filename:{{{}}}", file.display()));
    rig.read();
    let sound = rig.app.anim_ui.sound.sound().unwrap();
    assert_eq!(sound.seconds(), 3.);
}
