//! The Tips window (UIC-334; the maintainer, 2026-12-25): one tip at a time
//! about new features and what is different here, at launch and from
//! Help > Tips.
//!
//! - It opens at launch, last: after the recovery question, the crash
//!   prompt and the update question, and never before the first frame.
//! - Each launch shows the next tip; the arrows go round.
//! - Don't Show This Again stops the everyday tips. A tip marked as news
//!   still shows once, after the update that brings it.
//! - It is a floating window (UIC-183), so what a tip shows can be tried
//!   beside it, but Esc closes it.
//!
//! `tip.rs` holds the tips (`assets/tips`: one text file and one picture
//! each) and `ui.rs` draws the window. What was seen is in `tips.json`
//! (`report_bug_dialog::Tips`).
#[cfg(test)]
mod tests;
mod tip;
mod ui;

use crate::command_handlers::{Commands, on};
use crate::prefs_file::PrefsFile;
use crate::report_bug_dialog::Tips;
use crate::snapping::PopoverState;
use crate::update_install::Installer;
use crate::window_layout::option_popovers::OptionPopover;
use crate::*;
use std::collections::BTreeMap;
use tip::{Tip, TryIt};

/// How long the launch waits for the update check's answer (seconds).
const UPDATE_WAIT: f64 = 2.;
/// Between the Tips window and what Try It opens beside it.
const TRY_GAP: f32 = 24.;

/// The Tips window's state between frames.
#[derive(Default)]
pub(crate) struct TipsWindow {
    open: Option<Open>,
    /// This launch showed its tip, or never will.
    launch_done: bool,
    /// When the launch started to wait for the update check.
    waiting_since: Option<f64>,
}

/// The open window.
struct Open {
    /// The tips it goes through, as places in `Tip::all()`.
    pages: Vec<usize>,
    /// The one showing, counted over `pages`.
    at: usize,
    /// Only the update's news, for someone who turned the tips off.
    news_only: bool,
    /// Don't Show This Again.
    hide: bool,
    /// The page last written to tips.json.
    noted: Option<usize>,
    /// The pictures shown so far, by page.
    pictures: BTreeMap<usize, TextureHandle>,
    /// Bring the window to the front on the next frame.
    raise: bool,
}

/// What was done in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Did {
    Close,
    Step {
        back: bool,
    },
    Hide(bool),
    Try(TryIt),
    /// Star Us on GitHub.
    Star,
}

/// What decides whether the launch's tip can show yet.
#[derive(Clone, Copy, Debug)]
struct LaunchState {
    /// The first frame is up and the update check has started.
    started: bool,
    /// A dialog, the recovery question or the crash prompt is open.
    asking: bool,
    /// The update check has no answer yet.
    checking: bool,
    /// Seconds since the wait began.
    waited: f64,
    /// An update is downloading or waits for the restart.
    updating: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LaunchStep {
    Wait,
    Show,
    /// Not this launch.
    Skip,
}

fn launch_step(s: LaunchState) -> LaunchStep {
    if s.updating {
        LaunchStep::Skip
    } else if !s.started || s.asking || (s.checking && s.waited < UPDATE_WAIT) {
        LaunchStep::Wait
    } else {
        LaunchStep::Show
    }
}

impl Open {
    fn new(pages: Vec<usize>, at: usize, news_only: bool, hide: bool) -> Self {
        Self {
            pages,
            at,
            news_only,
            hide,
            noted: None,
            pictures: BTreeMap::new(),
            raise: false,
        }
    }

    /// What a launch shows, if anything.
    fn at_launch(tips: &[Tip], seen: &Tips) -> Option<Self> {
        let unseen: Vec<usize> = (0..tips.len())
            .filter(|&i| tips[i].news)
            .filter(|&i| {
                // No list yet: the first launch with tips, where nothing
                // is news.
                let list = seen.seen_news.as_ref();
                list.is_some_and(|ids| !ids.contains(&tips[i].id))
            })
            .collect();
        if seen.hide {
            return (!unseen.is_empty()).then(|| Self::new(unseen, 0, true, true));
        }
        let next = tips
            .iter()
            .position(|t| t.id == seen.last_tip)
            .map_or(0, |i| (i + 1) % tips.len().max(1));
        let at = unseen.first().copied().unwrap_or(next);
        (!tips.is_empty()).then(|| Self::new((0..tips.len()).collect(), at, false, false))
    }

    /// Help > Tips: every tip, from the one seen last.
    fn from_help(tips: &[Tip], seen: &Tips) -> Self {
        let last = tips.iter().position(|t| t.id == seen.last_tip);
        let pages = (0..tips.len()).collect();
        Self::new(pages, last.unwrap_or(0), false, seen.hide)
    }

    fn page(&self) -> usize {
        self.pages[self.at]
    }

    fn step(&mut self, back: bool) {
        let count = self.pages.len();
        self.at = (self.at + if back { count - 1 } else { 1 }) % count;
    }
}

/// Writes down that `tip` was shown. The first launch with tips counts all
/// of today's news as seen: there, everything is new.
fn note_shown(seen: &mut Tips, tips: &[Tip], tip: &Tip, news_only: bool) {
    let news = seen.seen_news.get_or_insert_with(|| {
        let news = tips.iter().filter(|t| t.news);
        news.map(|t| t.id.clone()).collect()
    });
    if tip.news && !news.contains(&tip.id) {
        news.push(tip.id.clone());
    }
    // The everyday round goes on where it was.
    if !news_only {
        seen.last_tip = tip.id.clone();
    }
}

impl Operandi {
    /// `operandi.help.tips`: opens the window, or brings it to the front
    /// with every tip in it.
    pub(crate) fn show_tips(&mut self) {
        self.tips.launch_done = true;
        if let Some(open) = self.tips.open.as_mut().filter(|o| !o.news_only) {
            open.raise = true;
            return;
        }
        let seen = Tips::load(&self.environment.paths().tips());
        self.tips.open = Some(Open::from_help(Tip::all(), &seen));
    }

    /// Each frame: the launch's tip once it's due, then the open window.
    pub(crate) fn tips_frame(&mut self, ctx: &Context) {
        if self.native_panels && !self.tips.launch_done {
            self.tips_at_launch(ctx);
        }
        let Some(mut open) = self.tips.open.take() else {
            return;
        };
        let page = open.page();
        if open.noted != Some(page) {
            open.noted = Some(page);
            let news_only = open.news_only;
            self.change_tips(|seen| note_shown(seen, Tip::all(), &Tip::all()[page], news_only));
        }
        let (did, place) = self.draw_tips(ctx, &mut open);
        match did {
            Some(Did::Close) => return,
            Some(Did::Step { back }) => open.step(back),
            Some(Did::Hide(hide)) => {
                open.hide = hide;
                self.change_tips(|seen| seen.hide = hide);
            }
            Some(Did::Try(what)) => self.try_tip(ctx, what, place),
            // The command Help > Star Us on GitHub runs.
            Some(Did::Star) => self.execute("operandi.help.starOnGitHub"),
            None => {}
        }
        self.tips.open = Some(open);
    }

    fn tips_at_launch(&mut self, ctx: &Context) {
        if std::env::var("OPERANDI_TIPS").is_ok_and(|v| v == "0") {
            self.tips.launch_done = true;
            return;
        }
        let now = ctx.input(|i| i.time);
        let started = self.update_check.launched;
        if started {
            self.tips.waiting_since.get_or_insert(now);
        }
        let waited = self.tips.waiting_since.map_or(0., |since| now - since);
        let checking = self.update_check.busy();
        match launch_step(LaunchState {
            started,
            asking: self.has_modal() || self.crash_prompt.is_open(),
            checking,
            waited,
            updating: !matches!(self.update_check.installer, Installer::Idle),
        }) {
            LaunchStep::Wait if !started => ctx.request_repaint(),
            LaunchStep::Wait if checking => {
                let left = (UPDATE_WAIT - waited).max(0.);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            // A dialog: closing it draws a frame.
            LaunchStep::Wait => {}
            LaunchStep::Skip => self.tips.launch_done = true,
            LaunchStep::Show => {
                self.tips.launch_done = true;
                let seen = Tips::load(&self.environment.paths().tips());
                self.tips.open = Open::at_launch(Tip::all(), &seen);
            }
        }
    }

    /// Read again each time: another copy of Operandi may have written it.
    fn change_tips(&mut self, change: impl FnOnce(&mut Tips)) {
        let path = self.environment.paths().tips();
        let mut seen = Tips::load(&path);
        change(&mut seen);
        if let Err(e) = seen.save(&path) {
            log_ring::log_line!("Tips not saved: {e}");
        }
    }

    /// Opens what the tip is about, beside the Tips window (`tips`: its
    /// place in the main window, when the system tells).
    fn try_tip(&mut self, ctx: &Context, what: TryIt, tips: Option<Rect>) {
        let at = self.room_beside_tips(ctx, what.width(), tips);
        match what {
            TryIt::Find => self.show_find_at(at),
            TryIt::Symmetry => {
                // An earlier tip's Find is in the same place.
                if self.find_is_open() {
                    self.toggle_find();
                }
                self.pin_option_popover(OptionPopover::Symmetry, at);
            }
        }
        // Its keys go to it at once.
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    /// Where something `width` wide goes, left of the Tips window. That
    /// window moves over when there isn't room and the main window has it.
    fn room_beside_tips(&self, ctx: &Context, width: f32, tips: Option<Rect>) -> Pos2 {
        let screen = ctx.content_rect();
        let view = self.viewport_rect.left_top() + vec2(TRY_GAP, TRY_GAP);
        let Some(tips) = tips else {
            return view;
        };
        let top = tips.top().clamp(screen.top(), screen.center().y);
        let beside = tips.left() - TRY_GAP - width;
        if beside >= screen.left() {
            return pos2(beside, top);
        }
        let left = screen.left() + TRY_GAP;
        let moved = left + width + TRY_GAP;
        let main = ctx.input(|i| i.viewport().inner_rect);
        if let Some(main) = main.filter(|_| moved + tips.width() <= screen.right()) {
            ctx.send_viewport_cmd_to(
                ui::window_id(),
                egui::ViewportCommand::OuterPosition(main.min + vec2(moved, tips.top())),
            );
        }
        pos2(left, top)
    }

    /// Opens one of the mode bar's option panels at `at`, pinned.
    fn pin_option_popover(&mut self, which: OptionPopover, at: Pos2) {
        self.option_popovers.set_state(
            which,
            Some(PopoverState {
                at,
                pinned: true,
                entered: false,
                opening: false,
            }),
        );
    }
}

pub(crate) fn register(r: &mut Commands) {
    on(r, &["operandi.help.tips"], |a, _| a.show_tips());
}
