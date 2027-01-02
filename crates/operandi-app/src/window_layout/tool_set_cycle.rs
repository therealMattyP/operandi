//! Alt+Tab / Alt+Shift+Tab on macOS (Ctrl+PageDown / Ctrl+PageUp on
//! Windows and Linux, whose Alt+Tab is the system's app switcher; #430)
//! switch straight to the next or previous tool set
//! of the tool set bar (**Model**, **UV**, **Brush**, …; Sylvain,
//! 2026-12-03), as Ctrl+Tab pages the tool tabs (tool_tab_cycle.rs): each
//! press switches at once, in the bar's order, wrapping at the ends. No
//! focus outline to move and no Enter to confirm, as egui's own Tab focus
//! travel over the bar's buttons needed.
//!
//! The keys come from the Input Map ("Next Tool Set", "Previous Tool Set"),
//! so they can be rebound (UIC-04). They are taken out of the raw input
//! before egui sees them. "Alt" is the Option key on a Mac. A press runs
//! `operandi.toolbox.set`, the same as a click on the bar.
use crate::toolbox::ToolSet;
use crate::*;

/// The Input Map actions.
pub(crate) const NEXT: &str = "Next Tool Set";
pub(crate) const PREVIOUS: &str = "Previous Tool Set";

/// Where the pending steps wait between the raw-input hook and the frame.
fn steps_id() -> Id {
    Id::new("tool-set-cycle-steps")
}

impl Operandi {
    /// Raw-input hook: take the Next/Previous Tool Set presses (and their
    /// releases) out of the main window's input and keep their steps for
    /// [`Self::tool_set_cycle_keys`]. Key repeats count, one set each.
    pub(crate) fn take_tool_set_keys(&mut self, ctx: &Context, input: &mut RawInput) {
        // Dialogs, menus, pop-ups, pies and the layout switcher keep their
        // keys.
        if self.has_modal()
            || egui::Popup::is_any_open(ctx)
            || native_menu::tracking()
            || self.pie.is_some()
            || self.layouts.switcher.is_some()
        {
            return;
        }
        let next = self.bindings.get(NEXT).cloned().unwrap_or_default();
        let previous = self.bindings.get(PREVIOUS).cloned().unwrap_or_default();
        if next.is_empty() && previous.is_empty() {
            return;
        }
        // A rebound plain key (no Ctrl/Alt/Cmd) still types in a field.
        let typing = self.text_editor_focused(ctx);
        let mut steps = 0i32;
        input.events.retain(|event| {
            let Event::Key {
                key,
                modifiers,
                pressed,
                ..
            } = event
            else {
                return true;
            };
            if typing && !(modifiers.ctrl || modifiers.alt || modifiers.mac_cmd) {
                return true;
            }
            let step = if input::matches_chord(&next, *key, *modifiers) {
                1
            } else if input::matches_chord(&previous, *key, *modifiers) {
                -1
            } else {
                return true;
            };
            if *pressed {
                steps += step;
            }
            false
        });
        if steps != 0 {
            ctx.data_mut(|d| {
                let pending = d.get_temp::<i32>(steps_id()).unwrap_or(0);
                d.insert_temp(steps_id(), pending + steps);
            });
        }
    }

    /// What changes the tool bar's tabs, before it draws: Alt+Tab and
    /// Alt+Shift+Tab presses the raw-input hook kept, and Show Me Where.
    pub(crate) fn tool_bar_frame_begin(&mut self, ctx: &Context) {
        self.tool_set_cycle_keys(ctx);
        self.show_where_frame(ctx);
    }

    /// Run the steps the raw-input hook kept, once per frame.
    fn tool_set_cycle_keys(&mut self, ctx: &Context) {
        let steps = ctx.data_mut(|d| d.remove_temp::<i32>(steps_id()).unwrap_or(0));
        if steps == 0 {
            return;
        }
        // Not in the middle of a mouse drag.
        if self.pointer_held || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.step_tool_set(steps);
        ctx.request_repaint();
    }

    /// Show the tool set `steps` places along the bar, wrapping, as a click
    /// on it does. Also the "Next Tool Set" / "Previous Tool Set" commands.
    pub(crate) fn step_tool_set(&mut self, steps: i32) {
        let sets = ToolSet::ALL;
        let at = sets
            .iter()
            .position(|&s| s == self.layouts.tool_set)
            .unwrap_or(0) as i32;
        let target = sets[(at + steps).rem_euclid(sets.len() as i32) as usize];
        self.execute(&format!("operandi.toolbox.set {}", target.label()));
    }
}

/// The "Next Tool Set" / "Previous Tool Set" commands (the Input Map's keys
/// and scripts run them).
pub(crate) fn register(r: &mut crate::commands::command_handlers::Commands) {
    use crate::commands::command_handlers::on;
    on(r, &[NEXT], |a, _| a.step_tool_set(1));
    on(r, &[PREVIOUS], |a, _| a.step_tool_set(-1));
}
