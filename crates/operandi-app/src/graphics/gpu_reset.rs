//! Keeping the user's work when the graphics driver resets.
//!
//! A driver reset (Windows calls it a TDR; a crashed or updated driver, an
//! unplugged external card) loses the window's GPU device for good: the
//! app can't draw again. Operandi used to log one line and then crash on
//! the next GPU call ("is invalid"), taking any changes made since the
//! last recovery journal write with it.
//!
//! Now the lost-device callback raises a flag and wakes the window. The
//! next frame, before it draws, writes the active scene's recovery journal
//! at once (other open scenes' journals are already up to date: switching
//! tabs writes them), tells the user in a native message box (egui can't
//! draw any more), starts Operandi again and quits. The new copy offers to
//! recover the journals as after any crash, and reopens saved scenes that
//! had no unsaved changes.
//!
//! After the loss, wgpu reports every call on the dead device as an
//! "uncaptured error", which by default panics. Until the flag is raised
//! those still panic as before (a real bug gets its crash report); after
//! it they are only logged, so the frame in flight can finish.
//!
//! A copy started by such a restart doesn't restart again: a device lost
//! at once (out of graphics memory opening the same scene) must not loop.
//!
//! The approach follows TextureCraft's (github.com/storytold/texturecraft,
//! MIT OR Apache-2.0), written anew for Operandi's recovery journal.

use egui_wgpu::wgpu;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the lost-device callback on a real loss; never cleared.
static LOST: AtomicBool = AtomicBool::new(false);
/// Set once a frame has started the save-and-restart.
static HANDLED: AtomicBool = AtomicBool::new(false);
/// Set once an error on the dead device has been logged, so a frame's
/// hundreds of them leave one line.
static LOGGED_AFTER_LOSS: AtomicBool = AtomicBool::new(false);

/// Marks a copy started by `relaunch`.
const RESTARTED_ENV: &str = "OPERANDI_RESTARTED_AFTER_GPU_RESET";

/// Watches `device` for a driver reset. `ctx` wakes the window so the
/// save runs even when nothing else asks for a frame (`None` offscreen).
pub fn watch(device: &wgpu::Device, ctx: Option<eframe::egui::Context>) {
    device.set_device_lost_callback(move |reason, message| {
        crate::log_ring::log_line!("GPU device lost ({reason:?}): {message}");
        if note_lost(&LOST, reason)
            && let Some(ctx) = &ctx
        {
            ctx.request_repaint();
        }
    });
    device.on_uncaptured_error(Arc::new(|error| {
        match after_loss(&LOST, &LOGGED_AFTER_LOSS, &error) {
            AfterLoss::Log(line) => crate::log_ring::log_line!("{line}"),
            AfterLoss::Quiet => {}
            // wgpu's own default: a GPU error is a bug, so a crash report.
            AfterLoss::Fatal => panic!("wgpu error: {error}\n"),
        }
    }));
}

/// Raises `lost` when the device is gone by itself. A device the app
/// destroys on purpose (`Destroyed`) is no reset.
fn note_lost(lost: &AtomicBool, reason: wgpu::DeviceLostReason) -> bool {
    let real = reason == wgpu::DeviceLostReason::Unknown;
    if real {
        lost.store(true, Ordering::Release);
    }
    real
}

/// What an uncaptured GPU error does.
#[derive(Debug, PartialEq, Eq)]
enum AfterLoss {
    /// Before a loss: panic, as wgpu does by default.
    Fatal,
    /// The first error after a loss: log this line and go on.
    Log(String),
    /// Later errors after a loss: go on.
    Quiet,
}

fn after_loss(lost: &AtomicBool, logged: &AtomicBool, error: &wgpu::Error) -> AfterLoss {
    if !lost.load(Ordering::Acquire) {
        AfterLoss::Fatal
    } else if logged.swap(true, Ordering::AcqRel) {
        AfterLoss::Quiet
    } else {
        AfterLoss::Log(format!(
            "GPU error after the device was lost (not fatal): {error}"
        ))
    }
}

/// True once, in the first frame after a real loss.
fn take_lost(lost: &AtomicBool, handled: &AtomicBool) -> bool {
    lost.load(Ordering::Acquire) && !handled.swap(true, Ordering::AcqRel)
}

/// What happened to the unsaved work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// Every open scene was saved; nothing to recover.
    NothingUnsaved,
    /// The recovery journals hold every unsaved change.
    Journaled,
    /// The latest journal write failed; older journals may still exist.
    Failed(String),
}

const INTRO: &str = "Your graphics card's driver stopped and restarted, so Operandi can't \
                     draw its window any more.";

/// The message box text. `restart`: Operandi starts again by itself.
pub(crate) fn message(kept: &Kept, restart: bool) -> String {
    let work = match kept {
        Kept::NothingUnsaved => "Nothing was unsaved.".to_owned(),
        Kept::Journaled => "Your unsaved changes were kept.".to_owned(),
        Kept::Failed(e) => format!(
            "Operandi couldn't keep your latest changes ({e}). The last recovery copy it \
             wrote may still hold most of them."
        ),
    };
    let next = match (restart, kept) {
        (true, Kept::NothingUnsaved) => "Operandi will now restart and open your scenes again.",
        (true, _) => "Operandi will now restart and offer to recover your work.",
        (false, _) => {
            "Operandi already restarted once for this, so it will close now instead. Start it \
             again; it will offer to recover any unsaved work."
        }
    };
    format!("{INTRO}\n\n{work}\n\n{next}")
}

/// Whether this copy may start another (`restarted`: the marker this copy
/// was started with, if any).
fn may_restart(restarted: Option<std::ffi::OsString>) -> bool {
    restarted.is_none()
}

/// Starts Operandi again, opening `files`, without waiting for it. An
/// AppImage starts its image, not the mounted copy that goes away when
/// this process ends.
fn relaunch(files: &[PathBuf]) -> Result<(), String> {
    let program = match std::env::var_os("APPIMAGE").filter(|image| !image.is_empty()) {
        Some(image) => PathBuf::from(image),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    std::process::Command::new(program)
        .args(files)
        .env(RESTARTED_ENV, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// A native message box: the window can't draw one.
fn tell(text: &str) {
    crate::log_ring::log_line!("Operandi: {text}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Operandi")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

impl crate::Operandi {
    /// Start of every frame: after a driver reset, keep the work, tell the
    /// user, restart and quit. Does nothing otherwise.
    pub(crate) fn restart_after_gpu_reset(&mut self) {
        if !take_lost(&LOST, &HANDLED) {
            return;
        }
        let kept = self.journal_now();
        self.keep_kit_surfaces_off();
        crate::log_ring::log_line!("Driver reset: {kept:?}");
        let reopen = self.clean_scene_files();
        let restart = may_restart(std::env::var_os(RESTARTED_ENV));
        tell(&message(&kept, restart));
        // The new copy must find this one's recovery journals free to
        // take (recovery_owner.rs): let go of the locks first. The files
        // stay on disk.
        self.scenes.owner = Default::default();
        if restart && let Err(e) = relaunch(&reopen) {
            tell(&format!(
                "Operandi couldn't restart by itself ({e}). Start it again; it will offer to \
                 recover any unsaved work."
            ));
        }
        // Not a normal quit: that would delete the journals of scenes the
        // user didn't save. Renders may still be running, on a graphics
        // card that is gone: don't wait for them.
        super::leave_now::leave_now();
    }

    /// Brings the active scene's recovery journal up to date now, on this
    /// thread (the GPU isn't needed). Parked scenes' journals were written
    /// when they were switched away from.
    fn journal_now(&mut self) -> Kept {
        self.finish_journal();
        let parked_dirty = self
            .scenes
            .tabs
            .iter()
            .any(|tab| tab.parked.as_ref().is_some_and(|s| s.dirty()));
        if !self.dirty() {
            return if parked_dirty {
                Kept::Journaled
            } else {
                Kept::NothingUnsaved
            };
        }
        if self.journal_blocked {
            return Kept::Failed("an earlier session's recovery copies are still waiting".into());
        }
        if self
            .journaled
            .as_ref()
            .is_some_and(|j| crate::same_document(j, &self.editor.scene))
        {
            return Kept::Journaled;
        }
        let path = self.journal_path();
        match operandi_core::journal_parts::save(&path, &self.editor.scene, || true) {
            Ok(_) => Kept::Journaled,
            Err(e) => Kept::Failed(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_loss_the_app_did_not_cause_counts() {
        let lost = AtomicBool::new(false);
        assert!(!note_lost(&lost, wgpu::DeviceLostReason::Destroyed));
        assert!(!lost.load(Ordering::Acquire));
        assert!(note_lost(&lost, wgpu::DeviceLostReason::Unknown));
        assert!(lost.load(Ordering::Acquire));
    }

    #[test]
    fn the_save_and_restart_runs_once() {
        let (lost, handled) = (AtomicBool::new(false), AtomicBool::new(false));
        assert!(!take_lost(&lost, &handled), "no loss yet");
        lost.store(true, Ordering::Release);
        assert!(take_lost(&lost, &handled));
        assert!(
            !take_lost(&lost, &handled),
            "a second frame doesn't repeat it"
        );
    }

    #[test]
    fn gpu_errors_stay_fatal_until_the_device_is_lost() {
        let (lost, logged) = (AtomicBool::new(false), AtomicBool::new(false));
        let error = wgpu::Error::OutOfMemory {
            source: Box::new(std::io::Error::other("test")),
        };
        assert_eq!(after_loss(&lost, &logged, &error), AfterLoss::Fatal);
        lost.store(true, Ordering::Release);
        let AfterLoss::Log(first) = after_loss(&lost, &logged, &error) else {
            panic!("the first error after the loss is logged");
        };
        assert!(first.contains("not fatal"), "{first}");
        assert_eq!(after_loss(&lost, &logged, &error), AfterLoss::Quiet);
    }

    #[test]
    fn a_restarted_copy_does_not_restart_again() {
        assert!(may_restart(None));
        assert!(!may_restart(Some("1".into())));
    }

    #[test]
    fn the_message_says_what_was_kept_and_what_happens_next() {
        let saved = message(&Kept::Journaled, true);
        assert!(saved.contains("were kept") && saved.contains("offer to recover"));
        let clean = message(&Kept::NothingUnsaved, true);
        assert!(clean.contains("open your scenes again"), "{clean}");
        let failed = message(&Kept::Failed("disk full".into()), true);
        assert!(failed.contains("disk full"), "{failed}");
        let last = message(&Kept::Journaled, false);
        assert!(last.contains("close now"), "{last}");
    }
}
