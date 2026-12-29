//! How fast a Simulate goes (`SimulateJob`, physics_runtime.rs): the time
//! one frame takes, smoothed over the last few, and from it the time
//! left. The Dynamics Solver's tab shows both beside the frame count.

use std::time::Instant;

use crate::physics::physics_runtime::JobProgress;

/// How much the newest frames count against those before them: a heavy
/// stretch (the splash) shows within a few frames, one slow frame alone
/// doesn't double the time left.
const NEWEST: f64 = 0.3;

/// The pace of a running Simulate.
#[derive(Clone, Copy, Debug, Default)]
pub struct JobPace {
    /// When the last progress came, and how many frames were done then.
    last: Option<(Instant, u32)>,
    seconds_per_frame: Option<f64>,
}

impl JobPace {
    /// A pace for a job that starts at `now` with `done` frames done.
    pub fn starting(done: u32, now: Instant) -> Self {
        JobPace {
            last: Some((now, done)),
            seconds_per_frame: None,
        }
    }

    /// Takes in the job's progress at `now`. Progress that went back (a
    /// setup changed under the run) only moves where counting goes on.
    pub fn record(&mut self, progress: JobProgress, now: Instant) {
        if let Some((then, before)) = self.last
            && progress.done > before
        {
            let frames = f64::from(progress.done - before);
            let each = now.saturating_duration_since(then).as_secs_f64() / frames;
            self.seconds_per_frame = Some(match self.seconds_per_frame {
                Some(so_far) => so_far + NEWEST * (each - so_far),
                None => each,
            });
        }
        self.last = Some((now, progress.done));
    }

    /// Seconds one frame takes now; `None` before the first frame is done.
    pub fn seconds_per_frame(&self) -> Option<f64> {
        self.seconds_per_frame
    }

    /// Seconds until the job is through at this pace.
    pub fn seconds_left(&self, progress: JobProgress) -> Option<f64> {
        let left = progress.total.saturating_sub(progress.done);
        Some(self.seconds_per_frame? * f64::from(left))
    }

    /// The timeline's text: "37 of 250, about 2 min left".
    pub fn short_text(&self, progress: JobProgress) -> String {
        let frames = format!("{} of {}", progress.done, progress.total);
        match self.seconds_left(progress) {
            Some(left) if progress.done < progress.total => {
                format!("{frames}, about {} left", time_left_text(left))
            }
            _ => frames,
        }
    }

    /// The progress row's text: "37 of 250 frames, 0.4 s a frame, about
    /// 2 min left"; the frame count alone before the first frame is done.
    pub fn text(&self, progress: JobProgress) -> String {
        let frames = format!("{} of {} frames", progress.done, progress.total);
        match (self.seconds_per_frame, self.seconds_left(progress)) {
            (Some(each), Some(left)) if progress.done < progress.total => format!(
                "{frames}, {} a frame, about {} left",
                frame_time_text(each),
                time_left_text(left)
            ),
            _ => frames,
        }
    }
}

/// "35 ms", "0.4 s", "12 s": one frame's time.
fn frame_time_text(seconds: f64) -> String {
    if seconds < 0.0995 {
        format!("{:.0} ms", (seconds * 1000.0).max(1.0))
    } else if seconds < 9.95 {
        format!("{seconds:.1} s")
    } else {
        format!("{seconds:.0} s")
    }
}

/// "40 s", "12 min", "2 h 5 min": an estimate, so no more exact than it
/// can be.
fn time_left_text(seconds: f64) -> String {
    let seconds = seconds.max(1.0).round() as u64;
    let minutes = (seconds + 30) / 60;
    if seconds < 90 {
        format!("{seconds} s")
    } else if minutes < 90 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}
