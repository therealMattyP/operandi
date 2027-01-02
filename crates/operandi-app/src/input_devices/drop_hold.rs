//! Sticky Drop key (pilot of Greg's "sticky keys" idea, Jason
//! 2026-12-21; a deliberate departure from the reference, not parity).
//!
//! - The Input Map has a row for each since 2027-01-02: **Drop** (a tap of
//!   Q on the factory map) and **Suspend Tool** (hold Q). This file is for
//!   both on one key; on a key of its own, or with another command on the
//!   tap, Suspend Tool starts in tap_hold.rs and ends here.
//! - A tap drops the tool, as before.
//! - Holding it suspends the tool: the tool drops on the press, so
//!   clicks, drags and selection keys select as with no tool on. Letting
//!   go brings the same tool back, live on the new selection (Jason
//!   2026-12-21: "yes that is correct").
//! - What was done decides, not how long the key was down, as for the
//!   tool key toggles (MN-02.3, key_toggles.rs): a press in a 3D view or
//!   another shortcut while the key is down makes it a hold. A press and
//!   release with nothing in between is a tap, however slow.
//! - A drag still going when the key comes up finishes first; the tool
//!   comes back on its release.
//! - Picking another tool during the hold keeps that tool; the suspended
//!   one doesn't come back over it.
//! - Only tools the input map's Drop drops (live editor tools). Esc's
//!   drop fallback (UIC-24) stays a plain drop.
//! - Input > Keys > Key Toggles turns this off with the tool key toggles
//!   (MN-02.8): one switch for "holding a key does something else".
use crate::Operandi;
use eframe::egui::{Context, Event, Key};
use operandi_core::{ActiveTask, Tool};

/// A key held down after it suspended a tool.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DropHold {
    pub(crate) key: Key,
    /// The tool the press dropped, to bring back on release.
    pub(crate) tool: Tool,
    /// Something was picked (or another shortcut ran) while the key was
    /// down: the release brings the tool back.
    pub(crate) used: bool,
    /// The key is up; the tool waits for the drag to end.
    pub(crate) released: bool,
}

impl Operandi {
    /// After `key` ran the input map's Drop: start a hold when it dropped a
    /// live tool and the map also has Suspend Tool on that key (`suspends`;
    /// never Esc's fallback).
    pub(crate) fn note_drop_hold(&mut self, key: Key, before: Option<ActiveTask>, suspends: bool) {
        if !suspends || !self.input_preferences.key_toggles {
            return;
        }
        let Some(ActiveTask::Live(tool)) = before else {
            return;
        };
        if self.editor.session.active_task().is_some() {
            return;
        }
        self.drop_hold = Some(DropHold {
            key,
            tool,
            used: false,
            released: false,
        });
        self.status = format!(
            "{} dropped · keep the key down to pick, let go to bring it back",
            tool.label()
        );
    }

    /// Another shortcut ran while the Drop key was down: it counts as use.
    pub(crate) fn drop_hold_key_used(&mut self) {
        if let Some(hold) = self.drop_hold.as_mut()
            && !hold.released
        {
            hold.used = true;
        }
    }

    /// Each frame: mark the hold used by a press in a view, and end it when
    /// the key comes up (after any drag in progress).
    pub(crate) fn drop_hold_frame(&mut self, ctx: &Context) {
        let Some(hold) = self.drop_hold.as_ref() else {
            return;
        };
        let key = hold.key;
        let (pressed_in_view, button_down, key_up) = ctx.input(|i| {
            // From the events, not the pointer's state: in a slow scene a
            // whole click can fit in one frame, and the state then says the
            // button is up again.
            let pressed_in_view = i.events.iter().any(|e| {
                matches!(e, Event::PointerButton { pos, pressed: true, .. }
                    if self.viewport_rect.contains(*pos)
                        || self.corner.areas.values().any(|a| a.contains(*pos)))
            });
            let up = i.events.iter().any(|e| {
                matches!(e, Event::Key { key: k, pressed: false, .. } if *k == key)
                    || matches!(e, Event::WindowFocused(false))
            });
            (pressed_in_view, i.pointer.any_down(), up)
        });
        let hold = self.drop_hold.as_mut().unwrap();
        if pressed_in_view && !hold.released {
            hold.used = true;
        }
        if key_up {
            hold.released = true;
        }
        if !hold.released {
            return;
        }
        if !hold.used {
            // A tap: the tool stays dropped.
            self.drop_hold = None;
            return;
        }
        if button_down || self.pointer_held {
            // Let the pick finish first.
            return;
        }
        let hold = self.drop_hold.take().unwrap();
        if self.editor.session.active_task().is_none() {
            self.activate(hold.tool);
        }
        ctx.request_repaint();
    }
}
