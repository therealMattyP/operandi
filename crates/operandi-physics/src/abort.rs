//! Giving a frame up part-way (`Abort`). A frame of material points,
//! liquid or smoke can take many seconds; the long loops of its step
//! look here between two steps of theirs, so whoever waits for the
//! frame (a Cancel, a changed setup, a closing window) waits for one of
//! those steps at most.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tells a frame being stepped to give up. Once it has said so it keeps
/// saying so, whatever becomes of the flags it reads: a loop that left
/// early is never taken for a finished frame.
pub struct Abort<'a> {
    flags: [&'a AtomicBool; 2],
    gave_up: Cell<bool>,
    /// Gives up at this many more looks (tests: a frame given up at a
    /// known place).
    #[cfg(test)]
    looks_left: Cell<Option<u32>>,
}

static NEVER: AtomicBool = AtomicBool::new(false);

impl<'a> Abort<'a> {
    /// Gives up once either flag is set.
    pub fn when(first: &'a AtomicBool, second: &'a AtomicBool) -> Abort<'a> {
        Abort {
            flags: [first, second],
            gave_up: Cell::new(false),
            #[cfg(test)]
            looks_left: Cell::new(None),
        }
    }

    /// Never gives up: the frame is stepped to its end.
    pub fn never() -> Abort<'static> {
        Abort::when(&NEVER, &NEVER)
    }

    /// Gives up at the `looks`th look from now (the first when 0).
    #[cfg(test)]
    pub(crate) fn after(looks: u32) -> Abort<'static> {
        let abort = Abort::never();
        abort.looks_left.set(Some(looks));
        abort
    }

    /// Whether to give up now. A long loop asks between two of its
    /// steps and leaves at once when told so; what it was working on is
    /// thrown away.
    pub fn asked(&self) -> bool {
        if self.gave_up.get() {
            return true;
        }
        #[cfg(test)]
        if let Some(left) = self.looks_left.get() {
            self.looks_left.set(Some(left.saturating_sub(1)));
            if left == 0 {
                self.gave_up.set(true);
                return true;
            }
        }
        if self.flags.iter().any(|f| f.load(Ordering::Relaxed)) {
            self.gave_up.set(true);
        }
        self.gave_up.get()
    }

    /// Whether a loop was told to give up: the frame isn't whole.
    pub fn gave_up(&self) -> bool {
        self.gave_up.get()
    }
}
