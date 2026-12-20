//! The update check on screen (update_check.rs has the rest): the launch
//! check, `operandi.update.check` (Help > Check for Updates), the Update
//! Available prompt, Install Updates' download and Update Ready prompt
//! (update_install.rs), and the Updates section of Preferences > Defaults
//! > Application.
use crate::prefs_file::PrefsFile;
use crate::update_check::{Channel, Offer, Show, UpdatePreferences};
use crate::update_install::{self, Installer};
use crate::*;

/// The prompt's title (UIC-81).
const TITLE: &str = "Update Available";
/// The downloaded update's prompt.
const READY_TITLE: &str = "Update Ready";
const READY_MESSAGE: &str = "The update is downloaded. OK restarts Operandi to install it; \
     scenes with changes ask to be saved first. Cancel installs it the next time you quit.";
/// The manual check's report title: the command's name (UIC-81).
const REPORT_TITLE: &str = "Check for Updates";
/// `open_dialog`'s name for both.
pub(crate) const DIALOG_NAME: &str = "update check";
/// Frames a restart's quit may take to show its first question before
/// it counts as called off.
const RESTART_SETTLE_FRAMES: u8 = 4;

impl Operandi {
    /// Once per launch, after the first frame is up: the last install's
    /// report, then the launch check, if Check for Updates on Launch is
    /// on.
    pub(crate) fn launch_update_check(&mut self, ctx: &Context) {
        if self.update_check.launched {
            return;
        }
        self.update_check.launched = true;
        self.report_last_install();
        if self.update_check.prefs.check_on_launch {
            let ctx = ctx.clone();
            self.update_check
                .start(false, move || ctx.request_repaint());
        }
    }

    /// What the installer left for this launch (update_install.rs).
    fn report_last_install(&mut self) {
        match update_install::take_result(&self.environment.paths().updates()) {
            Some(Ok(_)) => {
                self.status = format!(
                    "Operandi was updated (now {})",
                    env!("OPERANDI_GIT_COMMIT").trim_end_matches("+dirty")
                );
            }
            Some(Err(why)) => {
                self.update_check.show = Some(Show::Report(format!(
                    "The update couldn't be installed: {why}. This copy wasn't changed; \
                     Check for Updates offers the update again."
                )));
            }
            None => {}
        }
    }

    /// `operandi.update.check`: check now and always report back. While
    /// an update downloads or waits, it says so instead.
    pub(crate) fn check_for_updates(&mut self) {
        match self.update_check.installer {
            Installer::Downloading(_) => {
                self.status = "The update is still downloading".into();
                return;
            }
            Installer::Ready(_) => {
                self.update_check.show = Some(Show::Ready);
                return;
            }
            Installer::Idle => {}
        }
        let wake = self.frame_ctx.clone();
        self.update_check.start(true, move || {
            if let Some(ctx) = &wake {
                ctx.request_repaint();
            }
        });
        if self.update_check.busy() {
            self.status = "Checking for updates…".into();
        }
    }

    /// Whether the prompt or report is waiting or showing.
    pub(crate) fn update_dialog_open(&self) -> bool {
        self.update_check.show.is_some()
    }

    /// Whether OK on `offer` installs it (Install Updates on, and GitHub
    /// gave the file with its checksum).
    fn offer_installs(&self, offer: &Offer) -> bool {
        self.update_check.prefs.install && offer.asset.as_ref().is_some_and(|a| a.sha256.is_some())
    }

    /// The finished check's prompt or report, once no other dialog is
    /// open (it waits behind them); the download's progress.
    pub(crate) fn update_check_dialogs(&mut self, ctx: &Context) {
        self.update_check.poll();
        self.poll_update_download(ctx);
        self.watch_restart(ctx);
        let Some(show) = self.update_check.show.clone() else {
            return;
        };
        if !matches!(self.open_dialog(), None | Some(DIALOG_NAME)) || self.crash_prompt.is_open() {
            return;
        }
        match show {
            Show::Offer(offer) => self.offer_prompt(ctx, offer),
            Show::Ready => self.ready_prompt(ctx),
            Show::Report(message) => {
                if self.show_notice(ctx, REPORT_TITLE, &message) != form::Outcome::Open {
                    self.update_check.show = None;
                }
                self.status = message;
            }
        }
    }

    /// Update Available. UIC-97 / UIC-84: OK (Ret) installs or opens the
    /// page, Cancel (Esc) changes nothing, Skip This Build under Cancel.
    fn offer_prompt(&mut self, ctx: &Context, offer: Offer) {
        let message = offer.prompt(self.offer_installs(&offer));
        match self.show_confirm(ctx, TITLE, &message, &["Skip This Build"]) {
            form::Outcome::Ok => {
                self.update_check.show = None;
                self.accept_offer(ctx, &offer);
            }
            form::Outcome::Extra(_) => {
                // Remembered through the preference setter (UIC-160).
                self.execute(&format!("pref.value updates.skipped {}", offer.key));
                self.status = "Skipped this build; the launch check won't offer it again".into();
                self.update_check.show = None;
            }
            form::Outcome::Cancel | form::Outcome::No => self.update_check.show = None,
            form::Outcome::Open => {}
        }
    }

    /// OK on Update Available: start the download, or (Install Updates
    /// off, or this copy can't replace itself) the browser as before.
    fn accept_offer(&mut self, ctx: &Context, offer: &Offer) {
        let mut why_not = None;
        if self.offer_installs(offer) {
            let wake = ctx.clone();
            let started = update_install::this_place().and_then(|place| {
                update_install::start(
                    offer,
                    place,
                    &self.environment.paths().updates(),
                    move || wake.request_repaint(),
                )
            });
            match started {
                Ok(download) => {
                    self.update_check.installer = Installer::Downloading(download);
                    self.update_check.shown_percent = None;
                    self.status = "Downloading the update…".into();
                    return;
                }
                Err(why) => why_not = Some(why),
            }
        }
        let url = offer.url();
        let opened = match self.open_in_browser(&url) {
            Ok(()) => "Opened the download page in your browser".to_owned(),
            Err(e) => {
                self.copy_next = Some(url);
                format!("Couldn't open the browser ({e}); the link is on the clipboard")
            }
        };
        self.status = match why_not {
            Some(why) => format!("{opened}. Operandi can't install it itself: {why}"),
            None => opened,
        };
    }

    /// The download's progress on the status line, and its end.
    fn poll_update_download(&mut self, ctx: &Context) {
        let Installer::Downloading(download) = &self.update_check.installer else {
            return;
        };
        match download.take() {
            None => {
                let percent = download.percent();
                if percent != self.update_check.shown_percent {
                    self.update_check.shown_percent = percent;
                    if let Some(p) = percent {
                        self.status = format!("Downloading the update… {p}%");
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
            Some(Ok(staged)) => {
                self.update_check.installer = Installer::Ready(staged);
                self.update_check.show = Some(Show::Ready);
                self.status = "The update is ready to install".into();
            }
            Some(Err(why)) => {
                self.update_check.installer = Installer::Idle;
                self.update_check.show = Some(Show::Report(format!(
                    "Couldn't install the update: {why}. Nothing was changed."
                )));
            }
        }
    }

    /// Update Ready (UIC-97): OK restarts through the normal quit (unsaved
    /// scenes ask first, UIC-96: Cancel there keeps working), Cancel
    /// leaves the update to install at the next quit.
    fn ready_prompt(&mut self, ctx: &Context) {
        match self.show_confirm(ctx, READY_TITLE, READY_MESSAGE, &[]) {
            form::Outcome::Ok => {
                self.update_check.show = None;
                self.update_check.restart = Some(0);
                self.status = "Restarting to install the update…".into();
                self.begin_quit();
            }
            form::Outcome::Cancel | form::Outcome::No | form::Outcome::Extra(_) => {
                self.update_check.show = None;
                self.status = "The update installs the next time you quit Operandi".into();
            }
            form::Outcome::Open => {}
        }
    }

    /// A restart whose quit was called off (Cancel on a save question)
    /// becomes a plain install-on-quit, so a later quit doesn't reopen
    /// Operandi by surprise.
    fn watch_restart(&mut self, ctx: &Context) {
        let Some(frames) = self.update_check.restart else {
            return;
        };
        let quitting = self.allow_close || self.pending.is_some() || self.painting.quit_prompt;
        if quitting {
            self.update_check.restart = Some(0);
        } else if frames >= RESTART_SETTLE_FRAMES {
            self.update_check.restart = None;
            self.status = "Restart called off; the update installs when you quit Operandi".into();
        } else {
            self.update_check.restart = Some(frames + 1);
            ctx.request_repaint();
        }
    }

    /// As Operandi quits: a downloaded update's helper takes over
    /// (update_install.rs), reopening Operandi after a restart.
    pub(crate) fn install_update_on_exit(&mut self) {
        let Installer::Ready(staged) = &self.update_check.installer else {
            return;
        };
        let relaunch = self.update_check.restart.is_some();
        // Nothing to tell anyone if it can't start: the old copy stays,
        // and the next launch's check offers the update again.
        let _ = update_install::spawn_helper(staged, relaunch, &self.environment.paths().updates());
    }

    /// Preferences > Defaults > Application > Updates. Row edits go
    /// through `pref.value updates.*` (the page's group, UIC-164).
    pub(crate) fn updates_preferences_ui(&mut self, ui: &mut egui::Ui) {
        use crate::form::rows;
        let d = UpdatePreferences::default();
        let p = &mut self.update_check.prefs;
        let channels: Vec<_> = Channel::ALL.iter().map(|&c| (c, c.label())).collect();
        rows::section(ui, "Updates", false, |ui| {
            // UIC-113: a dropdown, as every choice in a panel.
            rows::choice_d(
                ui,
                "Update Channel",
                &mut p.channel,
                &d.channel,
                &channels,
                "Release: published versions. Test: the rolling test build, rebuilt from the \
                 newest code",
            );
            // UIC-87: box then text, no left label.
            rows::check_d(
                ui,
                "Check for Updates on Launch",
                &mut p.check_on_launch,
                d.check_on_launch,
                "Ask GitHub for a newer build on the channel when Operandi starts. Nothing is \
                 downloaded or installed without asking",
            );
            rows::check_d(
                ui,
                "Install Updates",
                &mut p.install,
                d.install,
                "On: OK on Update Available downloads the update and installs it when \
                 Operandi restarts or quits. Off: only tell me; OK opens the download in the \
                 browser. Preferences and scenes are never touched",
            );
        });
    }

    /// The Application page's Reset: the Updates rows back to defaults
    /// (a skipped build stays skipped).
    pub(crate) fn reset_update_preferences(&mut self) -> std::io::Result<()> {
        let d = UpdatePreferences::default();
        let p = &mut self.update_check.prefs;
        p.channel = d.channel;
        p.check_on_launch = d.check_on_launch;
        p.install = d.install;
        p.save(&self.environment.paths().update_preferences())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_check::Offer;

    fn offer() -> Offer {
        Offer {
            channel: Channel::Release,
            tag: "v0.2.0".into(),
            key: "v0.2.0".into(),
            message: "Operandi 0.2.0 is available. You have 0.1.0.".into(),
            asset: None,
        }
    }

    #[test]
    fn channel_and_launch_check_are_preferences() {
        let mut a = Operandi::empty();
        a.execute("pref.value updates.channel Test");
        assert_eq!(a.update_check.prefs.channel, Channel::Test, "{}", a.status);
        a.execute("pref.value updates.check_on_launch false");
        assert!(!a.update_check.prefs.check_on_launch, "{}", a.status);
        let saved = UpdatePreferences::load(&a.environment.paths().update_preferences());
        assert_eq!(saved, a.update_check.prefs);
        a.execute("pref.value updates.channel ?");
        assert_eq!(a.status, "Test");
    }

    #[test]
    fn prompt_waits_for_other_dialogs_and_skip_is_remembered() {
        let mut a = Operandi::empty();
        let ctx = Context::default();
        a.update_check.show = Some(Show::Offer(offer()));
        assert_eq!(a.open_dialog(), Some(DIALOG_NAME));
        // Behind another modal: not drawn, still waiting.
        a.show_preferences = true;
        let _ = ctx.run(Default::default(), |ctx| a.update_check_dialogs(ctx));
        assert!(a.update_check.show.is_some());
        a.show_preferences = false;
        // Skip This Build through the setter.
        a.execute("pref.value updates.skipped v0.2.0");
        assert_eq!(a.update_check.prefs.skipped, "v0.2.0", "{}", a.status);
    }

    #[test]
    fn the_command_reports_back() {
        let mut a = Operandi::empty();
        a.execute("operandi.update.check");
        // Tests never go online: the check fails and says so.
        for _ in 0..200 {
            a.update_check.poll();
            if a.update_check.show.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        match &a.update_check.show {
            Some(Show::Report(m)) => assert!(m.starts_with("Couldn't check for updates"), "{m}"),
            other => panic!("{other:?}"),
        }
    }
}
