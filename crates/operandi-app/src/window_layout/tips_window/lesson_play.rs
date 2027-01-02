//! Playing a lesson (UIC-334): its practice scene, where the person is in
//! it, Show Me and Skip Step.
//!
//! - A lesson runs in a scene tab of its own, with every tool setting as
//!   shipped, so nothing in it touches the user's scene or settings. Stop
//!   Lesson closes that tab and goes back.
//! - Before the first step it is rehearsed there, out of sight: every step's
//!   own commands must bring its `done` about. A lesson that no longer fits
//!   this version closes again and leaves the list.
//! - Show Me rings where the step happens, runs its commands one by one and
//!   leaves the result up until a press, a key or My Turn. Then the scene is
//!   put back: the step stays the person's. Next Step goes straight on to
//!   showing the next step, and Show the Rest plays the lesson to its end.
//! - Previous Step and a click on a step go to it (`lesson_steps.rs`).
//! - Esc is the scene's: it drops the tool and doesn't end the lesson.
use super::View;
use super::lesson::{Detail, Lesson, Seen, VIEW};
use super::lesson_camera::Away;
use super::lesson_mouse::{Moving, draw_mouse};
use crate::toolbox::{Category, ToolSet};
use crate::*;
use operandi_core::command_registry::find;
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

/// Between two commands of Show Me (seconds).
const BETWEEN: f64 = 0.6;
/// How long it rings where a step happens before it does it.
const LOOK: f64 = 1.;

const BUSY: &str = "Finish or close what is open first, then start the lesson";
const SHOWN: &str = "That was the step. It is undone again: your turn.";
const SHOWN_MORE: &str = "Everything you saw is undone again: your turn.";

/// What was done in a lesson or the list of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Did {
    /// The lesson at this place in `Lesson::all()`.
    Start(usize),
    /// The lesson that is on, from its beginning.
    Again,
    /// The same, with the goal alone to go by.
    GoalRound,
    ShowMe,
    /// While Show Me is on: the next step now, or all that are left.
    ShowNext,
    ShowRest,
    /// Ends Show Me.
    MyTurn,
    /// Points at the button of the step to do now.
    ShowWhere,
    Skip,
    /// To the start of this step.
    GoTo(usize),
    Detail(Detail),
    Stop,
    /// Back to the practice scene from another.
    Return,
}

/// The lesson that is on.
pub(super) struct Playing {
    pub(super) lesson: Arc<Lesson>,
    /// The practice scene's tab, and the one the user came from.
    scene: u64,
    back: u64,
    /// The user's own tool settings and tool bar tab.
    theirs: Box<Editor>,
    tab: (ToolSet, Category, bool),
    /// The rehearsal: the scene before the first step and after each.
    pub(super) takes: Vec<Editor>,
    /// The person's own scene as each step began, where they came to it.
    pub(super) own: Vec<Option<Editor>>,
    /// The step to do now has just begun: `own` gets it once the pointer
    /// is up.
    pub(super) begun: bool,
    /// Steps done.
    pub done: usize,
    demo: Option<Demo>,
    /// The camera, while it is away to show a step's spot.
    pub(super) away: Option<Away>,
    /// How much it says.
    pub(super) detail: Detail,
    pub note: &'static str,
    /// What is off in the step to do now.
    pub hint: Option<String>,
    /// When its end was first drawn, for the burst.
    pub ended: std::cell::Cell<Option<f64>>,
}

/// Show Me, on its way.
struct Demo {
    before: Box<Editor>,
    /// The step it shows, and whether it goes on after it.
    step: usize,
    rest: bool,
    lines: VecDeque<String>,
    next: f64,
    /// The virtual mouse, until it has played, and the time between two
    /// commands.
    mouse: Option<Moving>,
    between: f64,
}

impl Demo {
    /// The commands to run now: one, or in a drag all that slow frames left
    /// behind the pointer.
    fn due(&mut self, now: f64) -> Vec<String> {
        let mut from = now;
        let mut count = 1;
        if let Some(moving) = &mut self.mouse
            && !moving.press(now)
        {
            from = self.next;
            count += ((now - self.next) / self.between).max(0.) as usize;
        }
        self.next = from + count as f64 * self.between;
        self.lines.drain(..count.min(self.lines.len())).collect()
    }
}

impl Playing {
    pub(super) fn lesson(&self) -> &Lesson {
        &self.lesson
    }

    pub(super) fn finished(&self) -> bool {
        self.done == self.lesson().steps.len()
    }

    pub(super) fn showing(&self) -> bool {
        self.demo.is_some()
    }

    /// The step to light: the one being shown, else the one to do.
    pub(super) fn step(&self) -> usize {
        self.demo.as_ref().map_or(self.done, |demo| demo.step)
    }

    /// Whether Show Me has steps left after the one it shows.
    pub(super) fn more_to_show(&self) -> bool {
        let last = self.lesson().steps.len() - 1;
        self.demo.as_ref().is_some_and(|d| d.step < last && !d.rest)
    }

    fn lines(&self, step: usize) -> VecDeque<String> {
        self.lesson.steps[step].show.iter().cloned().collect()
    }
}

/// The lessons of this run of the app.
#[derive(Default)]
pub(super) struct Lessons {
    pub on: Option<Playing>,
    /// Asked for while drawing, done once everything has drawn.
    pub asked: Option<Did>,
    /// Where Show Me's own buttons are in the main window: a press there
    /// doesn't end it.
    pub controls: Option<Rect>,
    /// The part of the page that shows, for tests.
    #[cfg(test)]
    pub page: Option<Rect>,
    /// Lessons that failed their rehearsal.
    broken: BTreeSet<usize>,
    /// The list's pictures, by place.
    pub(super) pictures: std::collections::BTreeMap<usize, egui::TextureHandle>,
    /// The lessons done so far, by name, once read from the file.
    pub(super) completed: Option<Vec<String>>,
    /// How the lesson before ended, for the one that asks.
    pub last: Option<Ended>,
}

/// A lesson that is over.
pub(super) struct Ended {
    pub title: String,
    pub done: usize,
    pub steps: usize,
}

/// Why a lesson didn't start.
pub(super) enum NoStart {
    Busy,
    /// Its rehearsal failed: the step, and why.
    Unfit(String),
}

impl Lessons {
    /// The lessons that fit this version, as far as is known.
    pub(super) fn usable(&self) -> impl Iterator<Item = (usize, &'static Lesson)> + '_ {
        let all = Lesson::all().iter().map(|l| &**l).enumerate();
        all.filter(|(i, l)| !self.broken.contains(i) && l.unknown_command().is_none())
    }
}

#[cfg(test)]
impl Playing {
    /// Show Me's clock, `seconds` on.
    pub(super) fn hurry(&mut self, seconds: f64) {
        if let Some(demo) = &mut self.demo {
            demo.next -= seconds;
        }
    }
}

#[cfg(test)]
impl Lessons {
    pub(super) fn leave_out(&mut self, lesson: usize) {
        self.broken.insert(lesson);
    }
}

#[cfg(test)]
impl Operandi {
    pub(super) fn try_lesson(&mut self, lesson: usize) -> std::result::Result<(), String> {
        self.try_this_lesson(&Lesson::all()[lesson])
    }

    pub(super) fn try_this_lesson(&mut self, lesson: &Lesson) -> std::result::Result<(), String> {
        self.open_practice_scene();
        self.rehearse(lesson).1
    }

    pub(super) fn start_this_lesson(&mut self, lesson: usize) {
        self.start_lesson(lesson);
    }
}

impl Operandi {
    /// Each frame, after everything has drawn.
    pub(super) fn lesson_frame(&mut self, ctx: &Context) {
        if let Some(did) = self.tips.lessons.asked.take() {
            self.do_lesson(ctx, did);
            ctx.request_repaint();
        }
        let Some(mut on) = self.tips.lessons.on.take() else {
            return;
        };
        if self.scene_place(on.scene).is_none() {
            // Its scene was closed from the Items list or the File menu.
            self.lesson_over(&on);
            return;
        }
        if self.in_lesson(&on) {
            self.camera_frame(ctx, &mut on);
            self.show_me_frame(ctx, &mut on);
            if on.demo.is_none() && !on.finished() {
                let seen = Seen::of(self);
                let mut done = on.lesson().steps_done(&seen);
                // A drag may only pass the goal: the last step is done once
                // the button is up.
                if done == on.lesson().steps.len() && ctx.input(|i| i.pointer.any_down()) {
                    done -= 1;
                }
                let now = on.lesson().steps.get(done);
                let hint = now.and_then(|s| s.hint(&seen)).map(str::to_owned);
                if hint != on.hint {
                    on.hint = hint;
                    ctx.request_repaint();
                }
                if done != on.done {
                    on.reached(done);
                    if on.finished() {
                        self.lesson_completed(&on);
                    }
                    on.note = "";
                    self.end_show_where();
                    ctx.request_repaint();
                }
                self.keep_step_start(ctx, &mut on);
            }
        }
        self.tips.lessons.on = Some(on);
    }

    /// The lesson on the command `name`, if one fits this version.
    pub(crate) fn lesson_about(&self, name: &str) -> Option<usize> {
        let named = |n: &str| find(n).map(|entry| entry.name);
        let wanted = named(name)?;
        let mut lessons = self.tips.lessons.usable();
        let found = lessons.find(|(_, lesson)| named(&lesson.about) == Some(wanted));
        found.map(|(i, _)| i)
    }

    /// The practice scene is the one being edited.
    pub(super) fn in_lesson(&self, on: &Playing) -> bool {
        self.scenes.active_tab().id == on.scene
    }

    fn do_lesson(&mut self, ctx: &Context, did: Did) {
        self.end_show_where();
        match did {
            Did::Start(lesson) => self.start_lesson(lesson),
            Did::Again => {
                let on = self.tips.lessons.on.as_ref();
                if let Some(lesson) = on.map(|on| on.lesson.clone())
                    && let Err(NoStart::Busy) = self.start_this(lesson)
                {
                    self.status = BUSY.into();
                }
            }
            Did::GoalRound => {
                self.do_lesson(ctx, Did::Again);
                if let Some(on) = &mut self.tips.lessons.on
                    && on.done == 0
                {
                    on.detail = Detail::Goal;
                }
            }
            Did::Stop => self.stop_lesson(),
            Did::Detail(detail) => {
                if let Some(on) = &mut self.tips.lessons.on {
                    on.detail = detail;
                }
            }
            Did::Return => {
                let scene = self.tips.lessons.on.as_ref().map(|on| on.scene);
                if let Some(at) = scene.and_then(|id| self.scene_place(id)) {
                    self.switch_scene(at);
                }
            }
            Did::ShowWhere => {
                let Some(mut on) = self.tips.lessons.on.take() else {
                    return;
                };
                if self.in_lesson(&on) && !on.finished() {
                    let now = on.done;
                    self.look_at_step(ctx, &mut on, now);
                    let step = &on.lesson().steps[now];
                    self.show_where_in_lesson(&step.at, step.mark.clone(), false);
                }
                self.tips.lessons.on = Some(on);
            }
            Did::MyTurn => {
                self.end_show_me();
                if let Some(on) = &mut self.tips.lessons.on {
                    on.note = SHOWN;
                }
            }
            Did::GoTo(step) => {
                self.end_show_me();
                if let Some(mut on) = self.tips.lessons.on.take() {
                    if self.in_lesson(&on) {
                        self.go_to_step(&mut on, step);
                    }
                    self.tips.lessons.on = Some(on);
                }
            }
            Did::ShowNext => {
                if let Some(mut on) = self.tips.lessons.on.take() {
                    if self.in_lesson(&on) {
                        self.show_next(ctx, &mut on);
                    }
                    self.tips.lessons.on = Some(on);
                }
            }
            Did::ShowRest => {
                let on = self.tips.lessons.on.as_mut();
                if let Some(demo) = on.and_then(|on| on.demo.as_mut()) {
                    demo.rest = true;
                    demo.next = demo.next.min(ctx.input(|i| i.time) + BETWEEN);
                }
            }
            Did::ShowMe | Did::Skip => {
                let Some(mut on) = self.tips.lessons.on.take() else {
                    return;
                };
                if self.in_lesson(&on) && !on.finished() && on.demo.is_none() {
                    on.note = "";
                    if did == Did::Skip {
                        self.skip_step(&mut on);
                    } else {
                        let mut demo = Demo {
                            before: Box::new(self.editor.clone()),
                            step: on.done,
                            rest: false,
                            lines: VecDeque::new(),
                            next: 0.,
                            mouse: None,
                            between: BETWEEN,
                        };
                        self.begin_step(ctx, &mut on, &mut demo);
                        on.demo = Some(demo);
                    }
                }
                self.tips.lessons.on = Some(on);
            }
        }
    }

    /// Starts a lesson that ships; one that fails its rehearsal leaves the
    /// list.
    fn start_lesson(&mut self, place: usize) {
        let lesson = Lesson::all()[place].clone();
        match self.start_this(lesson.clone()) {
            Ok(()) => {}
            Err(NoStart::Busy) => self.status = BUSY.into(),
            Err(NoStart::Unfit(why)) => {
                let id = &lesson.id;
                log_ring::log_line!("The lesson {id} doesn't fit this version: {why}");
                self.tips.lessons.broken.insert(place);
                if !self.has_lessons() {
                    self.tips.view = View::Tip;
                }
                self.status = "That lesson doesn't fit this version of Operandi any more, so it \
                               is off the list. The User Guide still covers it."
                    .into();
            }
        }
    }

    /// Starts `lesson`, or the one that is on from its beginning.
    pub(super) fn start_this(&mut self, lesson: Arc<Lesson>) -> std::result::Result<(), NoStart> {
        self.end_show_me();
        if let Some(on) = &mut self.tips.lessons.on
            && Arc::ptr_eq(&on.lesson, &lesson)
            && self.scenes.active_tab().id == on.scene
        {
            on.start_over();
            let start = on.takes[0].clone();
            self.put_scene(start);
            return Ok(());
        }
        let held = self.navigation.is_some() || self.editor.selection_start.is_some();
        if self.has_modal() || held {
            return Err(NoStart::Busy);
        }
        self.stop_lesson();
        let back = self.scenes.active_tab().id;
        let tab = (self.layouts.tool_set, self.category, self.layouts.uv_tab);
        let theirs = Box::new(self.open_practice_scene());
        let mut on = Playing {
            lesson,
            scene: self.scenes.active_tab().id,
            back,
            theirs,
            tab,
            takes: Vec::new(),
            own: Vec::new(),
            begun: false,
            done: 0,
            demo: None,
            away: None,
            detail: Detail::Detailed,
            note: "",
            hint: None,
            ended: Default::default(),
        };
        on.start_over();
        let (takes, rehearsed) = self.rehearse(on.lesson());
        on.takes = takes;
        self.give_tab_back(&on);
        self.tips.view = View::Lesson;
        self.status = format!("Lesson: {}", on.lesson().title);
        self.tips.lessons.on = Some(on);
        if let Err(why) = rehearsed {
            self.stop_lesson();
            self.tips.lessons.last = None;
            return Err(NoStart::Unfit(why));
        }
        Ok(())
    }

    /// Makes the lesson's scene in the open practice scene, plays every step
    /// with its own commands and goes back to the start. Returns the scene
    /// before the first step and after each, and which step fails, and why.
    fn rehearse(&mut self, lesson: &Lesson) -> (Vec<Editor>, std::result::Result<(), String>) {
        let scene = lesson.scene.iter().try_for_each(|line| {
            self.try_line(line)
                .map_err(|why| format!("the scene's \"{line}\": {why}"))
        });
        let history = &mut self.editor.history;
        history.undo.clear();
        history.redo.clear();
        let mut takes = vec![self.editor.clone()];
        let result = scene.and_then(|()| self.rehearse_steps(lesson, &mut takes));
        self.put_scene(takes[0].clone());
        (takes, result)
    }

    fn rehearse_steps(
        &mut self,
        lesson: &Lesson,
        takes: &mut Vec<Editor>,
    ) -> std::result::Result<(), String> {
        let early = lesson.steps_done(&Seen::of(self));
        if early > 0 {
            return Err(format!("step {early} is done before the lesson starts"));
        }
        for (i, step) in lesson.steps.iter().enumerate() {
            let n = i + 1;
            if let Some(say) = step.hint(&Seen::of(self)) {
                return Err(format!("step {n} says \"{say}\" before anything is off"));
            }
            if step.mark.is_some() && step.at != VIEW {
                return Err(format!("step {n} has a mark, so its at must be {VIEW}"));
            }
            if let Some(why) = step.mark.as_ref().and_then(|mark| self.mark_unfit(mark)) {
                return Err(format!("step {n} can't mark its spot: {why}"));
            }
            if let Some(why) = step.mouse.as_ref().and_then(|mouse| mouse.unfit(step)) {
                return Err(format!("step {n} {why}"));
            }
            for line in &step.show {
                // A line that fails may still leave the step done.
                let ran = self.try_line(line);
                if let (Err(why), true) = (ran, self.has_modal()) {
                    return Err(format!("step {n} ({}): \"{line}\" {why}", step.text));
                }
            }
            let seen = Seen::of(self);
            if let Some(missing) = step.done.missing(&seen) {
                let (text, said) = (&step.text, &self.status);
                return Err(format!(
                    "step {n} ({text}): after its commands {missing}. Operandi said: {said}"
                ));
            }
            let done = lesson.steps_done(&seen);
            if done != n {
                return Err(format!("doing step {n} does step {done} as well"));
            }
            takes.push(self.editor.clone());
        }
        Ok(())
    }

    /// Runs a line; fails with what it said, or the dialog it opened.
    fn try_line(&mut self, line: &str) -> std::result::Result<(), String> {
        self.last_failure = None;
        self.execute_line(line);
        if let Some(dialog) = self.open_dialog() {
            return Err(format!("opens the {dialog}: give it its values"));
        }
        self.last_failure.take().map_or(Ok(()), Err)
    }

    /// Runs the step's commands on the scene as the person has it; where
    /// that doesn't do, the rehearsal's scene takes its place.
    pub(super) fn skip_step(&mut self, on: &mut Playing) {
        let next = on.done + 1;
        for line in on.lines(on.done) {
            self.execute_line(&line);
        }
        if on.lesson().steps_done(&Seen::of(self)) != next {
            self.put_scene(on.takes[next].clone());
        }
        on.reached(next);
        on.own[next] = Some(self.editor.clone());
        on.begun = false;
        if on.finished() {
            self.lesson_completed(on);
        }
    }

    /// Show Me begins its step: first where it happens, then what it does.
    fn begin_step(&mut self, ctx: &Context, on: &mut Playing, demo: &mut Demo) {
        let look = LOOK + self.look_at_step(ctx, on, demo.step);
        let step = &on.lesson().steps[demo.step];
        self.show_where_in_lesson(&step.at, step.mark.clone(), true);
        demo.lines = on.lines(demo.step);
        demo.next = ctx.input(|i| i.time) + look;
        demo.mouse = self.mouse_for(step, look);
        let mouse = step.mouse.as_ref();
        let between = mouse.and_then(|mouse| mouse.between(demo.lines.len()));
        demo.between = between.unwrap_or(BETWEEN);
    }

    fn show_me_frame(&mut self, ctx: &Context, on: &mut Playing) {
        let controls = self.tips.lessons.controls;
        let Some(demo) = &mut on.demo else {
            return;
        };
        let (now, stopped) = ctx.input(|i| {
            let key = |e: &Event| matches!(e, Event::Key { pressed: true, .. });
            let at = i.pointer.interact_pos();
            let own = at.is_some_and(|at| controls.is_some_and(|r| r.contains(at)));
            let press = i.pointer.any_pressed() && !own;
            (i.time, press || i.events.iter().any(key))
        });
        if let Some(moving) = &mut demo.mouse {
            self.mouse_follows(moving, &on.lesson.steps[demo.step]);
        }
        if let Some(moving) = &demo.mouse
            && !stopped
            && !draw_mouse(ctx, self.viewport_rect, moving, demo.next)
        {
            demo.mouse = None;
        }
        if !stopped && now < demo.next {
            if demo.next.is_finite() {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(demo.next - now));
            }
            return;
        }
        // The way through the menus is shown to its end first.
        if let Some(left) = self.menu_tour_left(ctx).filter(|_| !stopped) {
            demo.next = now + left;
            ctx.request_repaint();
            return;
        }
        if !demo.lines.is_empty() && !stopped {
            let last = demo.step + 1 == on.lesson.steps.len();
            let lines = demo.due(now);
            // The result stays until the person has seen it.
            if demo.lines.is_empty() {
                demo.next = if last || !demo.rest {
                    f64::INFINITY
                } else {
                    now + demo.between + BETWEEN
                };
            }
            for line in lines {
                self.execute_line(&line);
            }
            ctx.request_repaint();
            return;
        }
        if demo.rest && !stopped && demo.step + 1 < on.lesson().steps.len() {
            self.show_next(ctx, on);
            return;
        }
        if let Some(demo) = on.demo.take() {
            on.note = if demo.step == on.done {
                SHOWN
            } else {
                SHOWN_MORE
            };
            self.put_scene(*demo.before);
            self.end_show_where();
        }
        ctx.request_repaint();
    }

    /// Show Me goes on to the next step, from where this one ends.
    fn show_next(&mut self, ctx: &Context, on: &mut Playing) {
        let Some(mut demo) = on.demo.take() else {
            return;
        };
        for line in demo.lines.drain(..) {
            self.execute_line(&line);
        }
        let next = demo.step + 1;
        if on.lesson().steps_done(&Seen::of(self)) != next {
            self.put_scene(on.takes[next].clone());
        }
        if next < on.lesson().steps.len() {
            demo.step = next;
            self.begin_step(ctx, on, &mut demo);
        }
        on.demo = Some(demo);
        ctx.request_repaint();
    }

    /// Ends Show Me now, with the scene as it was before.
    pub(super) fn end_show_me(&mut self) {
        let here = self.scenes.active_tab().id;
        let on = self.tips.lessons.on.as_mut();
        let demo = on
            .filter(|on| on.scene == here)
            .and_then(|on| on.demo.take());
        if let Some(demo) = demo {
            self.put_scene(*demo.before);
        }
    }

    /// Puts an earlier state of the practice scene back. The views have
    /// drawn up to the revision now, so it goes on from there.
    pub(super) fn put_scene(&mut self, mut state: Editor) {
        state.revision = self.editor.revision.wrapping_add(1);
        self.editor = state;
        self.clear_fields();
    }

    /// Stop Lesson: the practice scene closes, and the user's comes back.
    pub(super) fn stop_lesson(&mut self) {
        let Some(on) = self.tips.lessons.on.take() else {
            return;
        };
        self.lesson_over(&on);
        if self
            .scene_place(on.scene)
            .is_some_and(|at| self.is_practice(at))
        {
            self.close_practice_scene(on.scene, *on.theirs, on.back);
        } else {
            // Saved as a file meanwhile: it is the user's and stays open.
            self.keep_tool_memory();
        }
        self.status = format!("Lesson stopped; back in {}", self.scene_label());
    }

    fn lesson_over(&mut self, on: &Playing) {
        self.tips.lessons.last = Some(Ended {
            title: on.lesson.title.clone(),
            done: on.done,
            steps: on.lesson.steps.len(),
        });
        self.give_tab_back(on);
        if self.tips.view == View::Lesson {
            self.tips.view = View::Lessons;
        }
    }

    /// The tool bar tab from before the lesson, whose tools changed it.
    fn give_tab_back(&mut self, on: &Playing) {
        (self.layouts.tool_set, self.category, self.layouts.uv_tab) = on.tab;
    }
}
