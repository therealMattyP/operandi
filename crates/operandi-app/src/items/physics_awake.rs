//! Keeps macOS from napping the app while a Simulate runs.
//!
//! A window that is hidden or behind others is put into App Nap: its
//! threads drop to the background priority and share about one core. A
//! Simulate on its worker thread (physics_ui.rs) then takes many times as
//! long. While one runs, the app tells macOS that the user started work
//! that has to go on (`NSProcessInfo` activity); elsewhere this is nothing.

/// Held while a Simulate runs; dropping it lets macOS nap the app again.
#[derive(Default)]
pub(crate) struct Awake(Option<imp::Activity>);

impl Awake {
    /// Begins or ends the activity, so that it is held exactly while
    /// `running`.
    pub(crate) fn hold(&mut self, running: bool) {
        match (running, self.0.is_some()) {
            (true, false) => self.0 = imp::Activity::begin(),
            (false, true) => self.0 = None,
            _ => {}
        }
    }

    /// Whether the activity is held.
    #[cfg(test)]
    pub(crate) fn held(&self) -> bool {
        self.0.is_some()
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2_foundation::{NSActivityOptions, NSObject, NSProcessInfo, NSString};

    pub(super) struct Activity(Retained<NSObject>);

    impl Activity {
        pub(super) fn begin() -> Option<Self> {
            let reason = NSString::from_str("Simulating physics");
            // SAFETY: the shared process info object takes an option set
            // and a reason string; the token it returns is kept until
            // `endActivity` in `drop`.
            let token = unsafe {
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                    NSActivityOptions::NSActivityUserInitiatedAllowingIdleSystemSleep,
                    &reason,
                )
            };
            Some(Self(token))
        }
    }

    impl Drop for Activity {
        fn drop(&mut self) {
            // SAFETY: the token came from `beginActivityWithOptions_reason`
            // and is ended once.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    /// Nothing to hold off: other systems don't nap a hidden window.
    pub(super) struct Activity;

    impl Activity {
        pub(super) fn begin() -> Option<Self> {
            Some(Self)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_held_exactly_while_a_simulate_runs() {
        let mut awake = Awake::default();
        assert!(!awake.held());
        awake.hold(true);
        assert!(awake.held());
        awake.hold(true);
        assert!(awake.held());
        awake.hold(false);
        assert!(!awake.held());
    }
}
