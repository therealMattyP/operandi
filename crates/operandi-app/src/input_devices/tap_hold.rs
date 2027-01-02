//! Tap or hold a key (the maintainer, 2026-12-25 for Space; any key since
//! 2027-01-02). The Input Map says what each does (hold_keys.rs):
//!
//! - With a hold on the key, its tap acts when the key comes up: until then
//!   it may be a hold. A key with no hold acts on the press, as always.
//! - After [`HOLD_SECONDS`] down it is a hold:
//!   - **Show Dynamic Toolbox** opens it beside the pointer, with or
//!     without a tool on. Letting go closes it.
//!   - **Suspend Tool** drops the tool; letting go brings it back
//!     (drop_hold.rs).
//!   - A tool starts; letting go drops it and brings back the one before
//!     (key_toggles.rs).
//! - A press in a view while the key is down makes it a hold at once for
//!   the last two, so a quick click isn't the old tool's.
//! - With nothing on the tap those two act on the press. Drop on the same
//!   key as Suspend Tool does too: the press drops the tool either way
//!   (drop_hold.rs). With no tool to suspend there is no hold.
//! - Clicking a tool in the toolbox starts the tool; the toolbox stays
//!   until the key comes up, also through clicks and drags outside it. A
//!   press still down in the toolbox finishes first.
//! - A Tool Properties panel that would open by itself for that tool waits
//!   for the release (floating_props.rs), so the two don't pile up. One
//!   that was already showing stays.
//! - A toolbox that is open already (pinned, or by a key the user gave it) is
//!   left alone. That key or its circle during a hold keeps the held one open.
//! - In a text field the key types (`Operandi::keyboard` stops before it).
//! - Input > Keys > Key Toggles off: no holds, and every key acts on the
//!   press.
use crate::form_editor::dynamic::OPEN_LINE;
use crate::input_devices::drop_hold::DropHold;
use crate::input_devices::hold_keys::{SHOW_TOOLBOX, SUSPEND};
use crate::input_devices::input;
use crate::input_devices::key_toggles::KeyHold;
use crate::input_devices::space_tap::TapAction;
use crate::panel_popover::{self, PopPanel};
use crate::*;
use operandi_core::{ActiveTask, Source};
use std::time::Duration;

/// How long the key is down before it is a hold, in seconds. The number to
/// tune by feel: shorter opens the toolbox sooner, longer forgives slow
/// taps.
pub(crate) const HOLD_SECONDS: f64 = 0.2;

/// What holding a key does.
#[derive(Clone, Debug, PartialEq)]
enum HoldJob {
    /// Shows the Dynamic Toolbox.
    Toolbox,
    /// Pauses this tool.
    Suspend(Tool),
    /// Borrows the tool this line starts.
    Borrow(String),
}

/// A key with a hold while it is down: waiting to be a tap or a hold, or
/// holding the toolbox open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TapHold {
    key: Key,
    /// What letting go runs if it was only a tap.
    tap: TapAction,
    job: HoldJob,
    /// When it went down (egui's clock).
    pub(super) since: f64,
    /// It has been down long enough: letting go is no longer a tap.
    long: bool,
    /// Tool Properties already showed when the toolbox opened.
    props_shown: bool,
    /// The key is up; a press in the toolbox finishes first.
    released: bool,
}

/// This frame's fresh key presses.
fn fresh_presses(ctx: &Context) -> Vec<(Modifiers, Key)> {
    ctx.input(|i| {
        let fresh = i.events.iter().filter_map(|event| match event {
            Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => Some((*modifiers, *key)),
            _ => None,
        });
        fresh.collect()
    })
}

/// Whether `key` is up: egui says so, or its release came under the name
/// it has without Shift (or with it).
fn came_up(i: &egui::InputState, key: Key) -> bool {
    !i.key_down(key)
        || i.events.iter().any(|e| {
            matches!(e, Event::Key { key: k, pressed: false, .. }
                if input::unshifted(*k) == input::unshifted(key))
        })
}

/// The toolbox the hold opens.
fn toolbox() -> Option<PopPanel> {
    panel_popover::line_panel(OPEN_LINE)
}

impl Operandi {
    /// This frame's presses of keys that have a hold, and of the Mini
    /// Properties key, that no text field or dialog owns. True when nothing
    /// else should see the frame's keys.
    pub(crate) fn tap_hold_keys(&mut self, ctx: &Context) -> bool {
        if self.item_mode_key_drops(ctx) {
            return true;
        }
        let presses = fresh_presses(ctx);
        if presses.is_empty() {
            return false;
        }
        let scope = self.key_scope(ctx);
        let mini = self
            .bindings
            .get(mini_properties::ACTION)
            .cloned()
            .unwrap_or_default();
        for (modifiers, key) in presses {
            let press = self.key_press(key, modifiers);
            let job = self
                .hold_command(&scope, press)
                .and_then(|command| self.hold_job(key, command));
            let tap = if input::matches_chord(&mini, key, modifiers) {
                TapAction::MiniProperties
            } else if job.is_none() {
                continue;
            } else {
                match self.key_event_commands(&scope, press).as_slice() {
                    [] => TapAction::Nothing,
                    // Two commands on one key: `run_key_commands` says so.
                    [_, _, ..] => continue,
                    // It drops the tool on the press either way.
                    [tap] if tap == "Drop" && matches!(job, Some(HoldJob::Suspend(_))) => continue,
                    [tap] => TapAction::Line(tap.clone()),
                }
            };
            ctx.input_mut(|i| i.consume_key(modifiers, key));
            match job {
                Some(job) => self.tap_hold_pressed(ctx, key, tap, job),
                None => self.key_tapped(ctx, tap),
            }
        }
        false
    }

    /// What holding `key` for `command` would do now, if anything.
    fn hold_job(&self, key: Key, command: String) -> Option<HoldJob> {
        if !self.input_preferences.key_toggles {
            return None;
        }
        // One hold at a time: with another key held, this one only taps.
        if self.tap_hold.as_ref().is_some_and(|h| h.key != key) {
            return None;
        }
        match command.as_str() {
            SHOW_TOOLBOX => Some(HoldJob::Toolbox),
            SUSPEND => match self.editor.session.active_task() {
                Some(ActiveTask::Live(tool)) => Some(HoldJob::Suspend(tool)),
                _ => None,
            },
            _ => Some(HoldJob::Borrow(command)),
        }
    }

    /// A key with a hold went down: a tap if it is up already, else the
    /// start of a tap or a hold.
    fn tap_hold_pressed(&mut self, ctx: &Context, key: Key, tap: TapAction, job: HoldJob) {
        // Pressed and let go within one slow frame is a tap too.
        if ctx.input(|i| came_up(i, key)) {
            self.key_tapped(ctx, tap);
        } else if let Some(hold) = self.tap_hold.as_mut().filter(|h| h.long) {
            // Down again while a press in the toolbox was finishing.
            hold.released = false;
        } else if tap == TapAction::Nothing && job != HoldJob::Toolbox {
            self.start_hold(ctx, key, job);
        } else {
            self.tap_hold = Some(TapHold {
                key,
                tap,
                job,
                since: ctx.input(|i| i.time),
                long: false,
                props_shown: false,
                released: false,
            });
            ctx.request_repaint_after(Duration::from_secs_f64(HOLD_SECONDS));
        }
    }

    /// The key is held: suspends the tool or borrows another. The toolbox's
    /// hold stays in `tap_hold_frame`.
    fn start_hold(&mut self, ctx: &Context, key: Key, job: HoldJob) {
        let before = self.editor.session.active_task();
        match job {
            HoldJob::Toolbox => {}
            HoldJob::Suspend(tool) => {
                // Dropped or switched some other way since the press.
                if before != Some(ActiveTask::Live(tool)) {
                    return;
                }
                self.execute_from(Source::Key, "Drop");
                if self.editor.session.active_task().is_none() {
                    self.drop_hold = Some(DropHold {
                        key,
                        tool,
                        // Not a tap of Drop: the tool always comes back.
                        used: true,
                        released: false,
                    });
                    self.status = format!("{} paused · let go to bring it back", tool.label());
                }
            }
            HoldJob::Borrow(line) => {
                let scope = self.key_scope(ctx);
                self.run_key_line(&scope, &line);
                if let Some(task) = self.editor.session.active_task()
                    && Some(task) != before
                {
                    self.key_hold = Some(KeyHold {
                        key,
                        task,
                        previous: before,
                        used: true,
                        released: false,
                    });
                }
            }
        }
        ctx.request_repaint();
    }

    /// Before anything reads the frame's clicks: a press in a view while
    /// the key waits to be a tap or a hold makes it a hold, so the press is
    /// for the selection or the borrowed tool.
    pub(crate) fn tap_hold_before_clicks(&mut self, ctx: &Context) {
        let waits = |h: &&TapHold| !h.long && h.job != HoldJob::Toolbox;
        if self.tap_hold.as_ref().filter(waits).is_none() {
            return;
        }
        let pressed_in_view = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, Event::PointerButton { pos, pressed: true, .. }
                    if self.viewport_rect.contains(*pos)
                        || self.corner.areas.values().any(|a| a.contains(*pos)))
            })
        });
        if pressed_in_view && let Some(hold) = self.tap_hold.take() {
            self.start_hold(ctx, hold.key, hold.job);
        }
    }

    /// Before egui reads the frame's input: the held key's auto-repeats
    /// don't type into a field clicked meanwhile or press a focused button.
    pub(crate) fn tap_hold_take_repeats(&self, input: &mut RawInput) {
        let Some(hold) = self.tap_hold.as_ref().filter(|h| !h.released) else {
            return;
        };
        input.events.retain(|event| match event {
            Event::Key { key, pressed, .. } => !(*key == hold.key && *pressed),
            Event::Text(text) => {
                !(hold.key == Key::Space && text == " "
                    || text.eq_ignore_ascii_case(hold.key.symbol_or_name()))
            }
            _ => true,
        });
    }

    /// Each frame: runs the tap of a key let go in time, starts the hold once
    /// it has been down long enough, and closes the toolbox when the key
    /// comes up.
    pub(crate) fn tap_hold_frame(&mut self, ctx: &Context) {
        let Some(mut hold) = self.tap_hold.clone() else {
            return;
        };
        let (now, key_up, left_window) = ctx.input(|i| {
            let left = i
                .events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)));
            (i.time, came_up(i, hold.key), left)
        });
        if !hold.long && (key_up || left_window) {
            self.tap_hold = None;
            // However late a slow frame reports it, nothing opened yet.
            if !left_window {
                self.key_tapped(ctx, hold.tap);
            }
            return;
        }
        hold.released |= key_up || left_window;
        if !hold.long {
            let left = HOLD_SECONDS - (now - hold.since);
            if left > 0. {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
                return;
            }
            if hold.job != HoldJob::Toolbox {
                self.tap_hold = None;
                self.start_hold(ctx, hold.key, hold.job);
                return;
            }
            hold.long = true;
            hold.props_shown = self.floating_props_shown();
            self.open_held_toolbox();
            ctx.request_repaint();
        }
        let released = hold.released;
        self.tap_hold = Some(hold);
        if released && !self.pressing_held_toolbox(ctx) {
            self.tap_hold = None;
            if self.toolbox_held() {
                self.panel_popovers.active = None;
            }
            ctx.request_repaint();
        }
    }

    /// Opens the Dynamic Toolbox for the hold, unless it is open already or
    /// a dialog came up since the press.
    fn open_held_toolbox(&mut self) {
        let Some(panel) = toolbox() else {
            return;
        };
        if self.panel_popover_open(&panel) || self.has_modal() {
            return;
        }
        self.execute_from(Source::Key, OPEN_LINE);
        if let Some(open) = self.panel_popovers.active.as_mut()
            && open.panel == panel
        {
            open.held = true;
        }
    }

    /// The open popover is there only while the key is down.
    pub(crate) fn toolbox_held(&self) -> bool {
        self.panel_popovers.active.as_ref().is_some_and(|p| p.held)
    }

    /// A mouse press that started in the held toolbox is still down: its
    /// click or drag ends before the toolbox goes.
    fn pressing_held_toolbox(&self, ctx: &Context) -> bool {
        let Some(rect) = self
            .panel_popovers
            .active
            .as_ref()
            .filter(|p| p.held)
            .and_then(|p| p.rect)
        else {
            return false;
        };
        ctx.input(|i| {
            i.pointer.any_down()
                && [i.pointer.press_origin(), i.pointer.latest_pos()]
                    .into_iter()
                    .flatten()
                    .any(|p| rect.contains(p))
        })
    }

    /// A Tool Properties panel about to open by itself waits until the held
    /// toolbox closes.
    pub(crate) fn props_wait_for_toolbox(&self) -> bool {
        self.toolbox_held() && self.tap_hold.as_ref().is_some_and(|h| !h.props_shown)
    }
}
