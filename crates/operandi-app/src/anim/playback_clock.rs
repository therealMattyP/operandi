//! Playback's own clock (TK-60/61, issue #768): which UI frames step the
//! scene while it plays.
//!
//! A step (posing every item, stepping physics) runs inside a UI frame.
//! Playback used to step on every frame, so on a heavy scene each frame
//! waited for the scene and the timeline buttons and viewport navigation ran
//! at the scene's speed. The clock measures how much longer a frame that
//! steps takes than a plain one and keeps plain frames free after each step:
//! [`BUSY_SHARE`] times that extra time while the user works the UI (pointer,
//! keys, navigation), [`WATCH_SHARE`] while they only watch. A plain frame
//! draws the items' cached geometry where they are, so it stays cheap. A
//! scene that steps cheaply still steps on every frame.
//!
//! Play Real Time keeps the scene's rate by skipping frames: the time owed
//! grows during the free frames and the next step catches up. With it off,
//! every frame is shown and playback slows down instead of the UI.
use std::time::{Duration, Instant};

/// The free time after a step, as a share of the step's extra cost, while
/// the user works the UI: two thirds of the time go to the UI.
pub(crate) const BUSY_SHARE: f64 = 2.0;
/// The same while the user only watches: playback keeps most of the time,
/// and hover and the first click still get frames.
pub(crate) const WATCH_SHARE: f64 = 0.25;
/// How long after the last input the user still counts as working the UI
/// (a click comes a moment after the pointer stops).
const BUSY_HOLD: Duration = Duration::from_millis(600);
/// A plain frame's cost until one has been measured (a 60 Hz display).
const PLAIN_GUESS: f64 = 1. / 60.;
/// Longer gaps (a hidden window, a dialog) are not frame costs.
const LONGEST_SAMPLE: f64 = 1.;
/// How fast the cost averages follow new frames.
const FOLLOW: f64 = 0.3;

/// How one playback frame is paced.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace {
    /// The scene's frames per second.
    pub fps: f64,
    /// Play Real Time: keep the rate, skipping frames.
    pub real_time: bool,
    /// Time Snap: step whole frames only.
    pub snap: bool,
    /// The user gave input this frame or is navigating.
    pub input: bool,
}

/// Playback's clock; [`PlaybackClock::stop`] when playback ends.
#[derive(Debug, Default)]
pub(crate) struct PlaybackClock {
    /// The previous frame while playing, and whether it stepped.
    last: Option<(Instant, bool)>,
    /// Real-time frames owed since the last step.
    owed: f64,
    /// No step before this.
    next_step: Option<Instant>,
    /// The last frame with input.
    last_input: Option<Instant>,
    /// Running averages of a frame that stepped and of a plain one
    /// (seconds).
    step_frame: Option<f64>,
    plain_frame: Option<f64>,
}

impl PlaybackClock {
    /// Playback stopped: forget the timing. True when it was running, so
    /// the caller writes the final time into the history once.
    pub(crate) fn stop(&mut self) -> bool {
        let was = self.last.is_some();
        self.last = None;
        self.owed = 0.;
        self.next_step = None;
        self.last_input = None;
        was
    }

    /// One frame while playing: how many frames to step the scene now
    /// (0: not this frame). The first frame only starts the clock.
    pub(crate) fn tick(&mut self, now: Instant, pace: Pace) -> f64 {
        if pace.input {
            self.last_input = Some(now);
        }
        let Some((last, stepped)) = self.last.replace((now, false)) else {
            return 0.;
        };
        let dt = now.saturating_duration_since(last).as_secs_f64();
        if dt < LONGEST_SAMPLE {
            let average = if stepped {
                &mut self.step_frame
            } else {
                &mut self.plain_frame
            };
            *average = Some(average.map_or(dt, |a| a + (dt - a) * FOLLOW));
        }
        if pace.real_time {
            self.owed += dt * pace.fps;
        }
        if self.next_step.is_some_and(|t| now < t) {
            return 0.;
        }
        let step = match (pace.real_time, pace.snap) {
            (false, _) => 1.,
            (true, true) => self.owed.floor(),
            (true, false) => self.owed,
        };
        if step <= 0. {
            return 0.;
        }
        if pace.real_time {
            self.owed -= step;
        }
        let busy = self
            .last_input
            .is_some_and(|t| now.saturating_duration_since(t) < BUSY_HOLD);
        let share = if busy { BUSY_SHARE } else { WATCH_SHARE };
        // The step frame lasts about a plain frame plus `extra`; the next
        // step waits until `share × extra` of plain frames followed it.
        let extra = self.extra_cost();
        self.next_step = Some(now + Duration::from_secs_f64(extra * (1. + share)));
        self.last = Some((now, true));
        step
    }

    /// Frames playback is past the last step (Play Real Time only).
    pub(crate) fn owed(&self) -> f64 {
        self.owed
    }

    /// How much longer a frame that steps takes than a plain one
    /// (seconds).
    pub(crate) fn extra_cost(&self) -> f64 {
        let plain = self.plain_frame.unwrap_or(PLAIN_GUESS);
        self.step_frame.map_or(0., |s| (s - plain).max(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pace(real_time: bool, input: bool) -> Pace {
        Pace {
            fps: 24.,
            real_time,
            snap: true,
            input,
        }
    }

    /// Runs `seconds` of display frames every `frame` seconds; a frame
    /// that steps takes `step_cost` longer. Returns (steps, frames, frames
    /// stepped).
    fn run(
        clock: &mut PlaybackClock,
        p: Pace,
        frame: f64,
        step_cost: f64,
        seconds: f64,
    ) -> (f64, usize, usize) {
        let start = Instant::now();
        let mut t = 0.;
        let (mut steps, mut frames, mut stepping) = (0., 0, 0);
        while t < seconds {
            let s = clock.tick(start + Duration::from_secs_f64(t), p);
            frames += 1;
            t += frame;
            if s > 0. {
                steps += s;
                stepping += 1;
                t += step_cost;
            }
        }
        (steps, frames, stepping)
    }

    #[test]
    fn a_cheap_scene_steps_on_every_frame() {
        let mut clock = PlaybackClock::default();
        let (steps, frames, stepping) = run(&mut clock, pace(false, true), 1. / 60., 0., 2.);
        assert_eq!(stepping, frames - 1, "every frame after the first");
        assert_eq!(steps, (frames - 1) as f64);
    }

    #[test]
    fn real_time_on_a_cheap_scene_keeps_the_rate() {
        let mut clock = PlaybackClock::default();
        let (steps, _, _) = run(&mut clock, pace(true, false), 1. / 120., 0., 4.);
        assert!((steps - 96.).abs() <= 2., "24 fps for 4 s: {steps}");
    }

    #[test]
    fn a_heavy_scene_leaves_plain_frames_while_the_user_works() {
        let mut clock = PlaybackClock::default();
        // 120 ms per step on a 60 Hz display.
        let (_, frames, stepping) = run(&mut clock, pace(false, true), 1. / 60., 0.12, 6.);
        let plain = frames - stepping;
        // Each step is followed by about 2 × 120 ms of plain frames.
        assert!(
            plain >= stepping * 10,
            "{plain} plain frames for {stepping} steps"
        );
        let ui_share = plain as f64 / 60. / 6.;
        assert!(ui_share > 0.5, "UI time {ui_share:.2}");
    }

    #[test]
    fn a_heavy_scene_mostly_plays_while_the_user_watches() {
        let mut clock = PlaybackClock::default();
        let (_, frames, stepping) = run(&mut clock, pace(false, false), 1. / 60., 0.12, 6.);
        let plain = frames - stepping;
        // Still a few plain frames after each step, for hover and clicks.
        assert!(plain + 1 >= stepping, "{plain} plain for {stepping} steps");
        assert!(plain <= stepping * 4, "{plain} plain for {stepping} steps");
    }

    #[test]
    fn real_time_skips_frames_instead_of_slowing_down() {
        let mut clock = PlaybackClock::default();
        let p = Pace {
            input: true,
            ..pace(true, true)
        };
        let (steps, _, stepping) = run(&mut clock, p, 1. / 60., 0.12, 6.);
        // What is still owed comes with the next step.
        let played = steps + clock.owed;
        assert!((played - 144.).abs() <= 2., "24 fps for 6 s: {played}");
        assert!(stepping < 25, "skipped frames: {stepping} steps");
    }

    #[test]
    fn stop_reports_a_running_clock_once() {
        let mut clock = PlaybackClock::default();
        assert!(!clock.stop());
        clock.tick(Instant::now(), pace(false, false));
        assert!(clock.stop());
        assert!(!clock.stop());
    }
}
