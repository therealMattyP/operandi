//! The 8 key and Lasso Partial (key presses measured 2026-12-22).
//!
//! - A tap switches Lasso Partial on until the next tap, like its switch
//!   in the lasso options.
//! - Holding it is Lasso Partial while the key is down only.
//! - A press is a hold once a pointer button goes down (a lasso) or it
//!   lasts [`TAP_SECONDS`]; only a two second hold was measured, so the
//!   limit is ours (docs/SPECIFICATION_QUESTIONS.md, LP-Q1).
use crate::Operandi;
use eframe::egui::{Event, RawInput};

/// The longest press that still counts as a tap.
const TAP_SECONDS: f64 = 0.5;

/// The 8 key while it is down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PartialPress {
    since: f64,
    /// A pointer button went down meanwhile: it's a hold.
    used: bool,
}

impl Operandi {
    /// Whether a lasso takes what it only partly covers.
    pub(crate) fn lasso_takes_partial(&self) -> bool {
        self.lasso_partial || self.lasso_partial_key.is_some()
    }

    /// Reads the 8 key from this frame's number keys. `allowed` is false
    /// while typing, or while a menu or dialog is open; `now` is in seconds.
    pub(crate) fn lasso_partial_frame(&mut self, input: &RawInput, allowed: bool, now: f64) {
        if !allowed
            || input
                .events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)))
        {
            self.lasso_partial_key = None;
            return;
        }
        let clicked = input
            .events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        if let Some(press) = self.lasso_partial_key.as_mut() {
            press.used |= clicked;
        }
        let changes: Vec<bool> = self
            .native_numbers
            .iter()
            .filter(|n| n.digit == 8 && !n.keypad)
            .map(|n| n.pressed)
            .collect();
        for pressed in changes {
            if pressed {
                // A key held down repeats its press; the first one counts.
                self.lasso_partial_key.get_or_insert(PartialPress {
                    since: now,
                    used: false,
                });
            } else if let Some(press) = self.lasso_partial_key.take()
                && !press.used
                && now - press.since < TAP_SECONDS
            {
                self.lasso_partial = !self.lasso_partial;
                self.status = if self.lasso_partial {
                    "Lasso Partial on · tap 8 again to turn it off".into()
                } else {
                    "Lasso Partial off".into()
                };
            }
        }
    }
}
