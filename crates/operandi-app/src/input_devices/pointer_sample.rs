//! The pen pressure and the time of one pointer move. egui's pointer events
//! carry neither, and several can arrive in one frame; the sculpt Spin
//! brush turns by the time between them (SPN-05).
//!
//! - **macOS, and the MCP bridge's strokes:** `tablet` keeps each event's
//!   own pressure and time.
//! - **Windows and Linux:** winit gives no event time, so it is when the move
//!   reached the window (our patched egui-winit).
//! - Otherwise it is when the app handled the move.

use crate::tablet;
use eframe::egui::Pos2;
use std::time::Instant;

/// When a pointer move happened.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PointerTime {
    /// The system's own time for the event, in seconds.
    event: Option<f64>,
    /// When it reached the window, or the app handled it.
    seen: Instant,
}

impl PointerTime {
    /// The seconds from `earlier` to this move, never negative.
    pub fn seconds_since(self, earlier: Self) -> f64 {
        match (self.event, earlier.event) {
            (Some(now), Some(then)) => (now - then).max(0.),
            _ => self
                .seen
                .saturating_duration_since(earlier.seen)
                .as_secs_f64(),
        }
    }
}

/// One pointer move's pressure and time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PointerSample {
    /// 0..1, after the pressure curve; 1 for a mouse.
    pub pressure: f64,
    pub time: PointerTime,
}

impl PointerSample {
    /// The sample for the pointer move to `p`. Ask once per move, in order:
    /// it uses the sample up.
    pub fn take(p: Pos2) -> Self {
        let pos = [p.x, p.y];
        let arrived = egui_winit::operandi_pointer_times::take(pos);
        let matched = tablet::matched_sample_at(pos);
        let pen = matched.unwrap_or_else(tablet::latest);
        Self {
            pressure: f64::from(pen.pressure).clamp(0., 1.),
            time: PointerTime {
                // Pens on Windows and Linux are recorded without a time (0).
                event: matched.map(|s| s.timestamp).filter(|&t| t > 0.),
                seen: arrived.unwrap_or_else(Instant::now),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tablet::{Phase, Raw, record};
    use eframe::egui::pos2;

    /// SPN-05: two moves handled in one frame keep their own times.
    #[test]
    fn moves_in_one_frame_keep_their_own_times() {
        let mouse = |x: f32, timestamp: f64, phase| {
            record(Raw::Mouse {
                phase,
                timestamp,
                pos: Some([x, 0.]),
            })
        };
        mouse(0., 7., Phase::Down);
        for (x, t) in [(10., 7.01), (20., 7.05), (30., 7.13)] {
            mouse(x, t, Phase::Drag);
        }
        let times = [10., 20., 30.].map(|x| PointerSample::take(pos2(x, 0.)).time);
        assert!((times[1].seconds_since(times[0]) - 0.04).abs() < 1e-9);
        assert!((times[2].seconds_since(times[1]) - 0.08).abs() < 1e-9);
        assert_eq!(times[0].seconds_since(times[1]), 0.);
    }
}
