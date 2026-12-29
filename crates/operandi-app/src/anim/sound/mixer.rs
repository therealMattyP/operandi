//! What the sound output plays: at most one voice, and the few
//! milliseconds in which the one before fades. The output's thread fills
//! its buffers here; the timeline starts and stops voices.
//!
//! A voice always runs at normal speed and pitch (TA-32), whatever the
//! output's own sample rate (TA-60).
use operandi_core::anim::wav_sound::WavSound;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Starts and stops are faded this long, so they don't click (TA-44).
const FADE: f64 = 0.003;
/// A voice the output first gets to later than this (it was still opening)
/// goes on from where playback is by then.
const LATE: f64 = super::follow::SLIP;

/// One stretch of a sound.
struct Voice {
    sound: Arc<WavSound>,
    /// Where it is in the sound, in the sound's own sample frames.
    at: f64,
    /// Where it ends, in the same unit.
    end: f64,
    backwards: bool,
    /// Follows playback; a scrub's piece doesn't.
    playback: bool,
    gain: f64,
    /// When it was asked for, until the output first gets to it.
    waiting: Option<Instant>,
    /// Where it was (seconds) when the output last asked, when that was,
    /// and how much it took.
    mark: (f64, Instant, f64),
}

impl Voice {
    fn direction(&self) -> f64 {
        if self.backwards { -1. } else { 1. }
    }

    /// Sample frames of the sound still to play.
    fn left(&self) -> f64 {
        (self.end - self.at) * self.direction()
    }

    /// Where it is in the sound at `now`, in seconds.
    fn place(&self, now: Instant) -> f64 {
        let (at, since, block) = self.mark;
        let passed = now.saturating_duration_since(since).as_secs_f64();
        at + self.direction() * passed.min(block)
    }

    /// Adds the voice to `out`; false once it has ended.
    fn add_to(&mut self, out: &mut [f32], channels: usize, rate: f64, leaving: bool) -> bool {
        let step = f64::from(self.sound.rate()) / rate;
        let fade_step = 1. / (FADE * rate);
        for frame in out.chunks_exact_mut(channels) {
            let left = self.left() / step;
            if left <= 0. || (leaving && self.gain <= 0.) {
                return false;
            }
            let gain = self.gain.min(left * fade_step) as f32;
            let [l, r] = between(&self.sound, self.at);
            match frame {
                [one] => *one += (l + r) / 2. * gain,
                [a, b, ..] => {
                    *a += l * gain;
                    *b += r * gain;
                }
                [] => {}
            }
            let change = if leaving { -fade_step } else { fade_step };
            self.gain = (self.gain + change).clamp(0., 1.);
            self.at += self.direction() * step;
        }
        true
    }
}

/// The sound between two of its samples: a smooth curve through the four
/// around `at` (Catmull-Rom).
fn between(sound: &WavSound, at: f64) -> [f32; 2] {
    let whole = at.floor();
    let t = (at - whole) as f32;
    let around = [-1, 0, 1, 2].map(|k| sound.stereo(whole as i64 + k));
    [0, 1].map(|side| {
        let [a, b, c, d] = around.map(|s| s[side]);
        let curve = (3. * (b - c) + d - a) * t + 2. * a - 5. * b + 4. * c - d;
        b + 0.5 * t * (c - a + t * curve)
    })
}

/// The voices the output plays.
#[derive(Default)]
pub(crate) struct Mixer {
    voice: Option<Voice>,
    leaving: Vec<Voice>,
    /// When there last was something to hear.
    heard: Option<Instant>,
    /// Tests: every start, as its place in seconds, whether it runs
    /// backwards and whether it follows playback.
    #[cfg(test)]
    pub(crate) starts: Vec<(f64, bool, bool)>,
}

impl Mixer {
    /// Plays `sound` from `place` (seconds) to its end, or to its
    /// beginning when `backwards`, in place of what sounds now.
    pub(crate) fn play(
        &mut self,
        sound: &Arc<WavSound>,
        place: f64,
        backwards: bool,
        now: Instant,
    ) {
        let end = if backwards { 0. } else { sound.seconds() };
        self.start(sound, place, end, true, now);
    }

    /// Plays the `length` seconds from `place`, or what the sound has left
    /// there (TA-50, TA-55).
    pub(crate) fn piece(&mut self, sound: &Arc<WavSound>, place: f64, length: f64, now: Instant) {
        let end = (place + length).min(sound.seconds());
        self.start(sound, place, end, false, now);
    }

    fn start(&mut self, sound: &Arc<WavSound>, place: f64, end: f64, playback: bool, now: Instant) {
        self.stop();
        let rate = f64::from(sound.rate());
        let backwards = end < place;
        #[cfg(test)]
        self.starts.push((place, backwards, playback));
        self.heard = Some(now);
        self.voice = Some(Voice {
            sound: sound.clone(),
            at: place * rate,
            end: end * rate,
            backwards,
            playback,
            gain: 0.,
            waiting: Some(now),
            mark: (place, now, f64::INFINITY),
        });
    }

    pub(crate) fn stop(&mut self) {
        // One the output never got to has nothing to fade.
        let voice = self.voice.take().filter(|v| v.waiting.is_none());
        self.leaving.extend(voice);
    }

    /// Where playback's voice is in its sound at `now` (seconds); `None`
    /// when it has ended or there is none.
    pub(crate) fn place(&self, now: Instant) -> Option<f64> {
        let voice = self.voice.as_ref().filter(|v| v.playback)?;
        Some(voice.place(now))
    }

    /// Nothing to hear for `time`.
    pub(crate) fn idle(&self, time: Duration, now: Instant) -> bool {
        let long = |t: Instant| now.saturating_duration_since(t) >= time;
        self.heard.is_none_or(long)
    }

    /// The output closed: what was fading is over (TA-44: it must not
    /// sound when the output opens again).
    pub(crate) fn cut(&mut self) {
        self.leaving.clear();
    }

    /// Fills the output's next buffer: interleaved, `channels` wide, at
    /// `rate` sample frames a second.
    pub(crate) fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32, now: Instant) {
        out.fill(0.);
        if channels == 0 || rate == 0 {
            return;
        }
        let rate = f64::from(rate);
        self.leaving
            .retain_mut(|v| v.add_to(out, channels, rate, true));
        if let Some(voice) = &mut self.voice {
            self.heard = Some(now);
            let own_rate = f64::from(voice.sound.rate());
            if let Some(asked) = voice.waiting.take() {
                let late = now.saturating_duration_since(asked).as_secs_f64();
                if voice.playback && late > LATE {
                    voice.at += voice.direction() * late * own_rate;
                }
            }
            let block = (out.len() / channels) as f64 / rate;
            voice.mark = (voice.at / own_rate, now, block);
            if !voice.add_to(out, channels, rate, false) {
                self.voice = None;
            }
        }
        for s in out {
            *s = s.clamp(-1., 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 8_000;

    /// One second whose samples rise from 0 to 0.5, so a sample tells
    /// where in the sound it is from.
    fn ramp() -> Arc<WavSound> {
        let samples = (0..RATE).map(|i| i as f32 / RATE as f32 / 2.);
        Arc::new(WavSound::new(RATE, 1, samples.collect()))
    }

    fn fill(m: &mut Mixer, seconds: f64, rate: u32, now: Instant) -> Vec<f32> {
        let mut out = vec![0.; (seconds * f64::from(rate)) as usize * 2];
        m.fill(&mut out, 2, rate, now);
        out.chunks(2).map(|f| f[0]).collect()
    }

    /// The place in the ramp (seconds) of output sample `i`.
    fn place(out: &[f32], i: usize) -> f64 {
        f64::from(out[i]) * 2.
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3, "{a} isn't {b}");
    }

    #[test]
    fn it_plays_at_normal_speed_on_any_output() {
        for rate in [RATE, 44_100, 48_000, 6_000] {
            let mut m = Mixer::default();
            let now = Instant::now();
            m.play(&ramp(), 0.25, false, now);
            let out = fill(&mut m, 0.5, rate, now);
            near(place(&out, rate as usize / 4), 0.5);
            near(place(&out, rate as usize * 2 / 5), 0.65);
        }
    }

    #[test]
    fn backwards_runs_to_the_beginning_and_stops() {
        let mut m = Mixer::default();
        let now = Instant::now();
        m.play(&ramp(), 0.5, true, now);
        let out = fill(&mut m, 0.75, RATE, now);
        near(place(&out, RATE as usize / 4), 0.25);
        assert!(out[RATE as usize / 2 + 1..].iter().all(|s| *s == 0.));
        assert_eq!(m.place(now), None);
    }

    #[test]
    fn a_piece_is_short_and_a_new_one_takes_over() {
        let mut m = Mixer::default();
        let now = Instant::now();
        m.piece(&ramp(), 0.5, 0.07, now);
        let out = fill(&mut m, 0.1, RATE, now);
        near(place(&out, 280), 0.535);
        assert!(out[561..].iter().all(|s| *s == 0.));
        assert_eq!(m.place(now), None, "a piece isn't playback");
        m.piece(&ramp(), 0.2, 0.07, now);
        fill(&mut m, 0.02, RATE, now);
        m.piece(&ramp(), 0.6, 0.07, now);
        let out = fill(&mut m, 0.02, RATE, now);
        near(place(&out, 100), 0.6125);
    }

    #[test]
    fn starts_and_stops_do_not_jump() {
        let loud = Arc::new(WavSound::new(RATE, 1, vec![0.8; RATE as usize]));
        let mut m = Mixer::default();
        let now = Instant::now();
        let mut out = Vec::new();
        m.play(&loud, 0.2, false, now);
        out.extend(fill(&mut m, 0.05, RATE, now));
        m.play(&loud, 0.5, false, now);
        out.extend(fill(&mut m, 0.05, RATE, now));
        m.stop();
        out.extend(fill(&mut m, 0.05, RATE, now));
        let step = out.windows(2).map(|w| (w[1] - w[0]).abs());
        assert!(step.fold(0., f32::max) < 0.05);
        assert_eq!(out.last(), Some(&0.));
    }

    #[test]
    fn a_stop_leaves_nothing_for_the_next_start() {
        let mut m = Mixer::default();
        let now = Instant::now();
        m.play(&ramp(), 0.9, false, now);
        fill(&mut m, 0.01, RATE, now);
        m.stop();
        m.cut();
        m.play(&ramp(), 0., false, now);
        let out = fill(&mut m, 0.01, RATE, now);
        assert!(out.iter().all(|s| *s < 0.01));
    }

    #[test]
    fn place_follows_the_clock_and_a_late_output_catches_up() {
        let mut m = Mixer::default();
        let now = Instant::now();
        let after = |s: f64| now + Duration::from_secs_f64(s);
        m.play(&ramp(), 0.1, false, now);
        near(m.place(after(0.3)).unwrap(), 0.4);
        // The output opened 0.3 s after the start.
        fill(&mut m, 0.02, RATE, after(0.3));
        near(m.place(after(0.31)).unwrap(), 0.41);
        // It asks for nothing more: the sound stands still.
        near(m.place(after(0.9)).unwrap(), 0.42);
    }

    #[test]
    fn one_channel_gets_both_sides() {
        let sound = Arc::new(WavSound::new(RATE, 2, [0.2, 0.6].repeat(800)));
        let mut m = Mixer::default();
        let now = Instant::now();
        m.play(&sound, 0., false, now);
        let mut out = vec![0.; 400];
        m.fill(&mut out, 1, RATE, now);
        near(f64::from(out[200]), 0.4);
    }
}
