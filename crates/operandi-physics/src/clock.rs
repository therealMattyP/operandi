//! Simulated time: how many seconds each frame's step covers. In real
//! time that is the frame's own length (`FrameRate::frame_seconds`); a
//! time scale below 1 slows the simulation down (slow motion), above 1
//! speeds it up. The scale may change from frame to frame, so a run can
//! ease into slow motion and out again.
//!
//! Every solver takes its step length from here, and so does everything
//! that reads the time (forces' noise, rules' `time` and `dt`). Tracks
//! of animated items stay in frames: an item keyed to move a metre in a
//! frame still does, which in slow motion is a faster move in simulated
//! time (Houdini's DOP Time Scale works the same way).
//!
//! The name and the range are Operandi's own and *provisional*
//! (PHYS-Q01).

use crate::setup::SolverSettings;

/// The smallest time scale: 1/1000, a thousand frames for each
/// simulated frame. Below that a run takes forever to show anything.
pub const MIN_TIME_SCALE: f32 = 0.001;
/// The largest time scale: a hundred simulated frames in one.
pub const MAX_TIME_SCALE: f32 = 100.0;

/// The simulated time of one run, ready to ask per frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Clock {
    frame_start: i32,
    /// Seconds per frame at real time.
    frame_seconds: f64,
    /// The scale of each step from the one into `frame_start + 1`; the
    /// last holds after. Empty is real time.
    scales: Vec<f64>,
    /// Simulated seconds from `frame_start` to the end of each step in
    /// `scales` (a running sum, so a long run doesn't add up every time).
    ends: Vec<f64>,
}

impl Clock {
    pub fn new(s: &SolverSettings) -> Clock {
        let frame_seconds = s.frame_rate.frame_seconds();
        let scales: Vec<f64> = s.time_scale.iter().map(|&v| f64::from(v)).collect();
        let ends = scales
            .iter()
            .scan(0.0, |sum, scale| {
                *sum += scale * frame_seconds;
                Some(*sum)
            })
            .collect();
        Clock {
            frame_start: s.frame_start,
            frame_seconds,
            scales,
            ends,
        }
    }

    pub fn frame_start(&self) -> i32 {
        self.frame_start
    }

    /// Which step leads into `frame`: 0 for the one into `frame_start + 1`.
    fn step_index(&self, frame: i32) -> usize {
        usize::try_from(i64::from(frame) - i64::from(self.frame_start) - 1).unwrap_or(0)
    }

    /// The scale of the step into `frame`.
    pub fn scale(&self, frame: i32) -> f64 {
        let i = self.step_index(frame);
        self.scales
            .get(i)
            .or(self.scales.last())
            .copied()
            .unwrap_or(1.0)
    }

    /// Simulated seconds the step into `frame` covers.
    pub fn step_seconds(&self, frame: i32) -> f64 {
        self.frame_seconds * self.scale(frame)
    }

    /// Whether every step has the same length.
    fn steady(&self) -> bool {
        self.scales.windows(2).all(|w| w[0] == w[1])
    }

    /// Simulated seconds from `frame_start` to `t` (0 to 1) through the
    /// step into `frame`. A steady clock gives exactly what a run without
    /// a scale gave before (the same f32 sum), so old caches still match.
    pub fn elapsed(&self, frame: i32, t: f32) -> f32 {
        let step = self.step_seconds(frame) as f32;
        if self.steady() {
            return (frame - 1 - self.frame_start) as f32 * step + t * step;
        }
        let i = self.step_index(frame);
        let before = match i.checked_sub(1) {
            None => 0.0,
            Some(j) if j < self.ends.len() => self.ends[j],
            Some(j) => {
                let last = self.ends.last().copied().unwrap_or(0.0);
                let held = (j + 1 - self.ends.len()) as f64;
                last + held * self.step_seconds(frame)
            }
        };
        (before + f64::from(t) * self.step_seconds(frame)) as f32
    }

    /// Simulated seconds between `a` and `b`, each in frames since the
    /// start frame (fractions inside a step). A steady clock gives
    /// `(b - a) × step`, as before.
    pub fn seconds_between(&self, a: f64, b: f64) -> f64 {
        let at = |x: f64| -> f64 {
            let whole = x.floor().max(0.0);
            let frame = self.frame_start + 1 + whole as i32;
            f64::from(self.elapsed(frame, (x - whole) as f32))
        };
        if self.steady() {
            return (b - a) * self.step_seconds(self.frame_start + 1);
        }
        at(b) - at(a)
    }

    /// The time at the end of the step into `frame`, counted from frame 0
    /// as a real-time clock would at the start frame (rules' `time`). A
    /// steady clock gives `frame × step`, as before.
    pub fn time(&self, frame: i32) -> f32 {
        let step = self.step_seconds(frame) as f32;
        if self.steady() {
            return frame as f32 * step;
        }
        let start =
            f64::from(self.frame_start) * self.frame_seconds * self.scale(self.frame_start + 1);
        (start + f64::from(self.elapsed(frame, 1.0))) as f32
    }
}

/// The part of a frame's step a solver takes at once: all of it, or one
/// slice when two solvers take turns through the frame
/// (`stepper_slices.rs`). `from` and `to` run from 0 to 1 through the
/// frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slice {
    pub from: f32,
    pub to: f32,
}

impl Slice {
    pub const WHOLE: Slice = Slice { from: 0.0, to: 1.0 };

    /// Slice `n` of `count` equal ones.
    pub fn nth(n: u32, count: u32) -> Slice {
        let count = count.max(1) as f32;
        Slice {
            from: n as f32 / count,
            to: (n + 1) as f32 / count,
        }
    }

    /// How much of the frame it covers.
    pub fn share(self) -> f32 {
        self.to - self.from
    }

    /// `t` through the slice as a time through the frame.
    pub fn frame_t(self, t: f32) -> f32 {
        self.from + t * self.share()
    }

    /// The substeps a slice takes of a solver that takes `whole` in a
    /// frame: its share, at least one. Equal slices no more than `whole`
    /// add up to exactly `whole`.
    pub fn substeps(self, whole: u32) -> u32 {
        let whole = whole.max(1) as f32;
        let at = |t: f32| (whole * t).round() as u32;
        at(self.to).saturating_sub(at(self.from)).max(1)
    }
}
