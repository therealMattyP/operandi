//! Going back and forth in a lesson (UIC-334): Previous Step, and a click on
//! a step in the list.
//!
//! Going back gives the person their own scene as it was when that step
//! began. Where they never came to it themselves, because the lesson did the
//! step before, it is the rehearsal's. Going forward does the steps between
//! as Skip Step would.
use super::lesson::Seen;
use super::lesson_play::Playing;
use crate::*;

impl Playing {
    /// Back to the first step, with nothing of the person's kept.
    pub(super) fn start_over(&mut self) {
        self.own = vec![None; self.lesson().steps.len() + 1];
        self.begun = false;
        self.done = 0;
        self.detail = self.lesson().level.detail();
        self.note = "";
        self.hint = None;
        self.ended.set(None);
    }

    /// `done` steps are done now. What was kept of the steps after belongs
    /// to another way through.
    pub(super) fn reached(&mut self, done: usize) {
        if done > self.done {
            self.own[self.done + 1..].fill(None);
        }
        // A drag may do a step and undo it again: that one didn't just begin.
        self.begun = done > self.done;
        self.done = done;
    }
}

impl Operandi {
    /// Keeps the scene a step begins with, not in the middle of the drag
    /// that did the step before.
    pub(super) fn keep_step_start(&mut self, ctx: &Context, on: &mut Playing) {
        if on.begun && !ctx.input(|i| i.pointer.any_down()) {
            on.own[on.done] = Some(self.editor.clone());
            on.begun = false;
        }
    }

    /// Puts the lesson at the start of `step`.
    pub(super) fn go_to_step(&mut self, on: &mut Playing, step: usize) {
        if step == on.done || step >= on.lesson().steps.len() {
            return;
        }
        if step < on.done || on.own[step].is_some() {
            let own = on.own[step].clone();
            self.put_scene(own.unwrap_or_else(|| on.takes[step].clone()));
            if on.lesson().steps_done(&Seen::of(self)) != step {
                self.put_scene(on.takes[step].clone());
            }
            on.done = step;
            on.begun = false;
        } else {
            while on.done < step {
                self.skip_step(on);
            }
        }
        on.note = "";
        on.hint = None;
    }
}
