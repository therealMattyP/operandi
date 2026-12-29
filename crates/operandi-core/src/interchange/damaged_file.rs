//! A damaged file must not take the app down. Readers return errors for
//! what they check; [`guarded`] turns a panic in one that missed something
//! (the glTF crates index past a damaged file's lists) into an error too.
//! It runs the reader where it's called, so a small import is as quick as
//! before and still reads the per-thread preferences.
//!
//! It can't catch a crash in a C++ library; Alembic files are read in a
//! helper process for that (`operandi_alembic::read_watched`).
use crate::Result;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What the person is told; the app puts the file's name in front.
const DAMAGED: &str =
    "Operandi couldn't make sense of this file, so it is probably damaged. Nothing was imported";

thread_local! {
    /// How many [`guarded`] calls this thread is inside.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Whether a panic on this thread now becomes an import error, so the app
/// shouldn't report it as a crash.
pub fn is_guarded() -> bool {
    DEPTH.get() > 0
}

/// Runs `read`, which only builds something new from a file; a panic in it
/// is an error, and what it was building is dropped.
pub fn guarded<T>(read: impl FnOnce() -> Result<T>) -> Result<T> {
    DEPTH.set(DEPTH.get() + 1);
    // Nothing the caller holds is half changed after a panic: `read` hands
    // over what it built only by returning it.
    let result = catch_unwind(AssertUnwindSafe(read));
    DEPTH.set(DEPTH.get() - 1);
    result.unwrap_or_else(|_| Err(DAMAGED.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_an_error_and_the_guard_ends_with_the_call() {
        assert!(!is_guarded());
        let inner = guarded(|| {
            assert!(is_guarded());
            // An import inside an import (a scene naming other files).
            let nested = guarded(|| -> Result<()> { panic!("bad index") });
            assert!(is_guarded());
            nested
        });
        assert_eq!(inner.unwrap_err(), DAMAGED);
        assert!(!is_guarded());
        assert_eq!(guarded(|| Ok(3)), Ok(3));
        assert_eq!(guarded(|| Err::<(), _>("why".into())), Err("why".into()));
    }
}
