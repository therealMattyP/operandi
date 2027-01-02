//! The Tips window (UIC-334; the maintainer, 2026-12-25): one tip at a time
//! about new features and what is different here, at launch and from
//! Help > Tips.
//!
//! - It opens at launch, last: after the recovery question, the crash
//!   prompt and the update question, and never before the first frame.
//! - A launch shows the first tip not shown yet, newest first, and no
//!   window once every tip was shown (Jason, 2026-12-31). The arrows go
//!   through every tip, the seen ones last, and round.
//! - Don't Show This Again stops that. A tip marked as news still shows
//!   once, after the update that brings it.
//! - It is a floating window (UIC-183), so what a tip shows can be tried
//!   beside it, but Esc closes it.
//! - Window > Panels > Tips keeps the tips as a panel instead (Jason,
//!   2026-12-31), docked, tabbed or floated like any other. While that
//!   panel shows, no window opens: the launch's tip comes up in it, and an
//!   open window hands its tip over.
//!
//! - Lessons share the window and the panel with the tips (Jason,
//!   2027-01-01): a list of them, and the one being played.
//!
//! `lesson.rs` holds the lessons (`assets/lessons`), `lesson_play.rs` plays
//! them, `lesson_steps.rs` goes back and forth in one, `lesson_end.rs` is
//! what comes after the last step and `lesson_ui.rs` draws them.
//!
//! `tip.rs` holds the tips (`assets/tips`: one text file and one picture
//! each) and `ui.rs` draws the window. What was seen is in `tips.json`
//! (`report_bug_dialog::Tips`).
mod lesson;
mod lesson_camera;
mod lesson_end;
mod lesson_mouse;
mod lesson_outside;
mod lesson_play;
mod lesson_steps;
#[cfg(test)]
mod lesson_tests;
mod lesson_ui;
#[cfg(test)]
mod tests;
mod tip;
mod ui;

use crate::command_handlers::{Commands, on, on_words};
use crate::prefs_file::PrefsFile;
use crate::report_bug_dialog::Tips;
use crate::snapping::PopoverState;
use crate::update_install::Installer;
use crate::window_layout::option_popovers::OptionPopover;
use crate::window_layout::panel_registry::PanelKind;
use crate::*;
use lesson_play::Lessons;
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
    /// The Tips panel's tips, from the first time it draws.
    panel: Option<Open>,
    /// This launch showed its tip, or never will.
    launch_done: bool,
    /// When the launch started to wait for the update check.
    waiting_since: Option<f64>,
    /// What the window or the panel shows.
    view: View,
    lessons: Lessons,
}

/// What the window or the panel shows; never both at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View {
    #[default]
    Tip,
    /// The list of lessons.
    Lessons,
    /// The lesson that is on.
    Lesson,
}

/// What the open window, or the panel, goes through.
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
    View(View),
    Lesson(lesson_play::Did),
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

    /// What a launch shows, if anything: the tips not shown yet, and with
    /// every one shown nothing. The arrows go on to the seen ones.
    fn at_launch(tips: &[Tip], seen: &Tips, usable: &dyn Fn(&Tip) -> bool) -> Option<Self> {
        if !seen.hide {
            let (pages, unseen) = unseen_first(tips, seen, usable);
            return (unseen > 0).then(|| Self::new(pages, 0, false, false));
        }
        // No list yet: the first launch with tips, where nothing is news.
        let known = seen.seen_news.as_ref()?;
        let news: Vec<usize> = newest_first(tips)
            .filter(|&i| tips[i].news && usable(&tips[i]) && !known.contains(&tips[i].id))
            .collect();
        (!news.is_empty()).then(|| Self::new(news, 0, true, true))
    }

    /// Help > Tips and the panel: every tip, from the first not shown yet,
    /// else from the one seen last. None when every tip is about a key the
    /// user hasn't set.
    fn every(tips: &[Tip], seen: &Tips, usable: &dyn Fn(&Tip) -> bool) -> Option<Self> {
        let (pages, unseen) = unseen_first(tips, seen, usable);
        let last = pages.iter().position(|&p| tips[p].id == seen.last_tip);
        let at = if unseen > 0 { 0 } else { last.unwrap_or(0) };
        (!pages.is_empty()).then(|| Self::new(pages, at, false, seen.hide))
    }

    /// The same tip, with every other one to go on to.
    fn with_the_rest(mut self, tips: &[Tip], usable: &dyn Fn(&Tip) -> bool) -> Self {
        for (i, tip) in tips.iter().enumerate() {
            if usable(tip) && !self.pages.contains(&i) {
                self.pages.push(i);
            }
        }
        self.news_only = false;
        self
    }

    fn page(&self) -> usize {
        self.pages[self.at]
    }

    fn step(&mut self, back: bool) {
        let count = self.pages.len();
        self.at = (self.at + if back { count - 1 } else { 1 }) % count;
    }
}

/// The places of the tips, newest first; of one day, in file order.
fn newest_first(tips: &[Tip]) -> impl Iterator<Item = usize> {
    let mut places: Vec<usize> = (0..tips.len()).collect();
    places.sort_by(|&a, &b| tips[b].added.cmp(&tips[a].added));
    places.into_iter()
}

/// The ids of the tips already shown. A file from before every tip was
/// written down has the news and how far the round had come, in file order.
fn shown(seen: &Tips, tips: &[Tip]) -> Vec<String> {
    if let Some(ids) = &seen.seen {
        return ids.clone();
    }
    let round = tips.iter().position(|t| t.id == seen.last_tip);
    let before = tips.iter().take(round.map_or(0, |i| i + 1));
    let news = seen.seen_news.iter().flatten().cloned();
    before.map(|t| t.id.clone()).chain(news).collect()
}

/// The `usable` tips, those not shown yet first (the maintainer,
/// 2026-12-31), and how many those are. They go newest first; for someone
/// new everything is, so they get the file order. The rest follows in file
/// order.
fn unseen_first(tips: &[Tip], seen: &Tips, usable: &dyn Fn(&Tip) -> bool) -> (Vec<usize>, usize) {
    let shown = shown(seen, tips);
    let mut pages: Vec<usize> = if shown.is_empty() {
        (0..tips.len()).collect()
    } else {
        newest_first(tips).collect()
    };
    pages.retain(|&i| usable(&tips[i]) && !shown.contains(&tips[i].id));
    let unseen = pages.len();
    pages.extend((0..tips.len()).filter(|&i| usable(&tips[i]) && shown.contains(&tips[i].id)));
    (pages, unseen)
}

/// Writes down that `tip` was shown. The first launch with tips counts all
/// of today's news as seen: there, everything is new.
fn note_shown(seen: &mut Tips, tips: &[Tip], tip: &Tip) {
    let mut ids = shown(seen, tips);
    if !ids.contains(&tip.id) {
        ids.push(tip.id.clone());
    }
    seen.seen = Some(ids);
    seen.last_tip = tip.id.clone();
    let news = seen.seen_news.get_or_insert_with(|| {
        let news = tips.iter().filter(|t| t.news);
        news.map(|t| t.id.clone()).collect()
    });
    if tip.news && !news.contains(&tip.id) {
        news.push(tip.id.clone());
    }
}

impl Operandi {
    /// `operandi.help.tips`: opens the window, or brings it to the front
    /// with every tip in it. The Tips panel comes to the front instead
    /// where it is open.
    pub(crate) fn show_tips(&mut self) {
        self.tips.launch_done = true;
        if self.registry_panel_open(PanelKind::Tips) {
            if let Err(e) = self.reveal_registry_panel(PanelKind::Tips) {
                self.status = e;
            }
            return;
        }
        if let Some(open) = self.tips.open.take() {
            let mut open = open.with_the_rest(Tip::all(), &|tip| self.tip_usable(tip));
            open.raise = true;
            self.tips.open = Some(open);
            return;
        }
        self.tips.open = self.every_tip();
    }

    /// `operandi.help.lessons`: the list, or the lesson on a command.
    fn show_lessons(&mut self, about: Option<&str>) -> std::result::Result<(), String> {
        let lesson = match about {
            Some(name) => Some(
                self.lesson_about(name)
                    .ok_or_else(|| format!("There is no lesson on {name}"))?,
            ),
            None => None,
        };
        self.tips.view = if self.tips.lessons.on.is_some() {
            View::Lesson
        } else {
            View::Lessons
        };
        self.show_tips();
        if let Some(lesson) = lesson {
            self.tips.lessons.asked = Some(lesson_play::Did::Start(lesson));
        }
        Ok(())
    }

    fn every_tip(&self) -> Option<Open> {
        let seen = Tips::load(&self.environment.paths().tips());
        Open::every(Tip::all(), &seen, &|tip| self.tip_usable(tip))
    }

    /// A tip about a key the user hasn't set is left out.
    fn tip_usable(&self, tip: &Tip) -> bool {
        let mut keys = tip.keys.iter().filter(|k| k.fixed.is_none());
        keys.all(|k| self.tip_key(&k.action).is_some())
    }

    /// Each frame: the launch's tip once it's due, then the open window.
    pub(crate) fn tips_frame(&mut self, ctx: &Context) {
        if self.native_panels && !self.tips.launch_done {
            self.tips_at_launch(ctx);
        }
        self.tips_window_frame(ctx);
        self.lesson_frame(ctx);
    }

    fn tips_window_frame(&mut self, ctx: &Context) {
        let Some(mut open) = self.tips.open.take() else {
            return;
        };
        self.note_tip(&mut open);
        let (did, place) = self.draw_tips(ctx, &mut open);
        if did == Some(Did::Close) {
            // A lesson without its window would leave its scene behind.
            if self.tips.lessons.on.is_some() {
                self.tips.lessons.asked = Some(lesson_play::Did::Stop);
            }
            return;
        }
        self.do_tip(ctx, &mut open, did, place);
        self.tips.open = Some(open);
    }

    /// The Tips panel (`PanelKind::Tips`).
    pub(crate) fn tips_panel(&mut self, ui: &mut Ui, area: Rect) {
        // The launch's tip comes up here, not in a window on top.
        self.tips.launch_done = true;
        // One Tips at a time: an open window hands over to the panel.
        let window = self.tips.open.take();
        let usable = |tip: &Tip| self.tip_usable(tip);
        let window = window.map(|open| open.with_the_rest(Tip::all(), &usable));
        let kept = self.tips.panel.take();
        let Some(mut open) = window.or(kept).or_else(|| self.every_tip()) else {
            return;
        };
        self.note_tip(&mut open);
        let did = self.draw_tips_panel(ui, area, &mut open);
        let ctx = ui.ctx().clone();
        self.do_tip(&ctx, &mut open, did, None);
        self.tips.panel = Some(open);
    }

    /// Writes down the tip that shows, once.
    fn note_tip(&mut self, open: &mut Open) {
        let page = open.page();
        if open.noted != Some(page) {
            open.noted = Some(page);
            self.change_tips(|seen| note_shown(seen, Tip::all(), &Tip::all()[page]));
        }
    }

    /// Does what was clicked. `place`: where the Tips window is.
    fn do_tip(&mut self, ctx: &Context, open: &mut Open, did: Option<Did>, place: Option<Rect>) {
        match did {
            Some(Did::Step { back }) => open.step(back),
            Some(Did::Hide(hide)) => {
                open.hide = hide;
                self.change_tips(|seen| seen.hide = hide);
            }
            Some(Did::Try(what)) => self.try_tip(ctx, what, place),
            // The command Help > Star Us on GitHub runs.
            Some(Did::Star) => self.execute("operandi.help.starOnGitHub"),
            Some(Did::View(view)) => self.tips.view = view,
            Some(Did::Lesson(did)) => self.tips.lessons.asked = Some(did),
            // The window's alone (`tips_window_frame`).
            Some(Did::Close) | None => {}
        }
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
                self.tips.open = Open::at_launch(Tip::all(), &seen, &|tip| self.tip_usable(tip));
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
        let at = what
            .width()
            .map_or(Pos2::ZERO, |width| self.room_beside_tips(ctx, width, tips));
        match what {
            TryIt::Find => self.show_find_at(at),
            TryIt::PropertiesSearch => self.try_properties_search(),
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

    /// Puts the keyboard in Properties' search box. With no properties on
    /// show there is no box: the selected item's come up instead of the
    /// Shader Tree's, and with nothing selected at all, Preferences does.
    fn try_properties_search(&mut self) {
        self.bring_to_front(PanelKind::Properties);
        if self.property_tabs().is_empty() {
            self.bring_to_front(PanelKind::Items);
        }
        if self.property_tabs().is_empty() {
            self.open_preferences();
            self.preferences_ui.search.start();
        } else {
            self.property_pages.search.start();
        }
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
                ui::window_id(self.tips.view),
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
    on(r, &["operandi.help.tips"], |a, _| {
        if a.tips.lessons.on.is_none() {
            a.tips.view = View::Tip;
        }
        a.show_tips();
    });
    on_words(r, &["operandi.help.showWhere"], |a, c| {
        let words = crate::command::tokens(c.rest).map_err(str::to_owned);
        let args = words.and_then(|words| {
            let keys = ["command"];
            let args = operandi_core::command_args::bind("operandi.help.showWhere", &words, &keys)?;
            args[0].map(str::to_owned).ok_or("Name a command".into())
        });
        match args {
            Ok(line) => a.show_where(&line, &line),
            Err(error) => a.refuse(&error),
        }
    });
    on_words(r, &["operandi.help.lessons"], |a, c| {
        let words = crate::command::tokens(c.rest).map_err(str::to_owned);
        let shown = words.and_then(|words| {
            let args =
                operandi_core::command_args::bind("operandi.help.lessons", &words, &["about"])?;
            a.show_lessons(args[0])
        });
        if let Err(error) = shown {
            a.refuse(&error);
        }
    });
}
