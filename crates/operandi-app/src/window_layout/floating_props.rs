//! The floating Tool Properties panel is Mini Properties (UIC-64/66; the
//! maintainer, 2026-12-24): one panel, one place, the same rows as the
//! docked Tool Properties.
//!
//! - Tool bar Compact or Collapsed: it opens by itself with a tool
//!   (Auto-Show Tool Properties, on by default); Space hides it and brings
//!   it back. Hidden, it stays hidden for that tool and returns with the
//!   next one. While Space holds the Dynamic Toolbox open, it waits for
//!   the release (space_hold.rs).
//! - Tool bar Open: Space opens it as well as the docked Tool Properties.
//! - With no tool on, Space shows the selected item's Name and Item
//!   Transform in it, under the item's name.
//!
//! The panel itself (its place, size, title strip and corner grip) is
//! drawn by `toolbar_mode.rs`; this file decides when it shows. The older
//! Mini Properties window is switched off in `tools/mini_properties.rs`.
use crate::toolbar_mode::{OPEN_DEFAULT, ToolbarMode};
use crate::*;

/// How solid the panel's background is: a little of the view shows
/// through. Its text and fields stay fully solid. On top of Preferences >
/// Defaults > UI > Popup Transparency.
const BACKGROUND_OPACITY: f32 = 0.95;

/// When the floating Tool Properties panel shows. Not saved: only its
/// place and size are (`ui_preferences.tool_properties_popover`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FloatingProps {
    /// Space opened it, and Space (or its circle) closes it.
    pub(crate) open: bool,
    /// Space hid the panel the tool bar shows by itself, for this tool.
    hidden: bool,
    /// The tool it last saw, to notice the next one.
    tool: Option<&'static str>,
    /// The tool bar has no Tool Properties of its own in its column, so
    /// the panel is where they show (as of the last frame drawn).
    bar_pops_out: bool,
    /// The tool bar asked for the panel this frame.
    asked: bool,
    /// The tool bar drew it this frame.
    drawn: bool,
}

/// The panel's background.
pub(crate) fn fill() -> Color32 {
    theme::popup_fill().gamma_multiply(BACKGROUND_OPACITY)
}

/// The panel's shadow, only outside `panel`: egui's own runs on under the
/// panel, where it would darken what shows through.
pub(crate) fn shadow_around(ui: &Ui, panel: Rect) {
    let visuals = &ui.style().visuals;
    let shadow = visuals
        .popup_shadow
        .as_shape(panel, visuals.menu_corner_radius);
    let all = ui.clip_rect();
    let beside = |x: egui::Rangef| Rect::from_x_y_ranges(x, panel.y_range());
    for strip in [
        Rect::from_min_max(all.min, pos2(all.right(), panel.top())),
        Rect::from_min_max(pos2(all.left(), panel.bottom()), all.max),
        beside(egui::Rangef::new(all.left(), panel.left())),
        beside(egui::Rangef::new(panel.right(), all.right())),
    ] {
        ui.painter().with_clip_rect(strip).add(shadow.clone());
    }
}

impl Operandi {
    /// The panel shows by itself while a tool is on. A narrow Open bar
    /// always does it; Compact and Collapsed ask the preference.
    fn floating_props_auto(&self) -> bool {
        self.toolbar.floating.bar_pops_out
            && self.tool_is_active()
            && (self.ui_preferences.auto_show_tool_properties
                || self.toolbar_mode() == ToolbarMode::Open)
    }

    /// Whether the panel shows now.
    pub(crate) fn floating_props_shown(&mut self) -> bool {
        let tool = self.tool_is_active().then(|| self.tool_properties_title());
        let auto = self.floating_props_auto();
        let waits = self.props_wait_for_toolbox();
        let state = &mut self.toolbar.floating;
        if state.tool != tool {
            state.tool = tool;
            state.hidden = false;
        }
        if auto {
            !state.hidden && !waits
        } else {
            state.open
        }
    }

    /// Shows or hides the panel (Space; `None` switches it over). True
    /// when it now shows.
    pub(crate) fn show_floating_props(&mut self, show: Option<bool>) -> bool {
        let show = show.unwrap_or(!self.floating_props_shown());
        let auto = self.floating_props_auto();
        let state = &mut self.toolbar.floating;
        state.hidden = auto && !show;
        // One that shows by itself still goes with its tool.
        state.open = show && (state.open || !auto);
        show
    }

    /// The panel's circle: closes it, and drops the tool it came with.
    pub(crate) fn close_floating_props(&mut self) {
        let auto = self.floating_props_auto();
        self.toolbar.floating.open = false;
        if auto {
            self.run(Command::Drop);
        }
    }

    /// The tool bar has no room for Tool Properties in its column
    /// (Compact, Collapsed, a narrow Open): they show in the panel, beside
    /// the bar's `column` and `width` wide the first time.
    pub(crate) fn tool_properties_popout(&mut self, ui: &Ui, column: Rect, width: f32) {
        self.toolbar.floating.asked = true;
        self.toolbar.floating.bar_pops_out = true;
        if self.floating_props_shown() {
            self.toolbar.floating.drawn = true;
            self.draw_floating_props(ui.ctx(), column, width);
        }
    }

    /// Once a frame, after the tool bar: draws the panel when it shows and
    /// the bar hasn't drawn it. Returns its place, so the 3D views leave
    /// its presses alone and a field in it keeps the keyboard while the
    /// pointer is over the view (field_handoff.rs).
    pub(crate) fn floating_props_frame(&mut self, ctx: &Context) -> Option<Rect> {
        let state = &mut self.toolbar.floating;
        state.bar_pops_out = std::mem::take(&mut state.asked);
        let drawn = std::mem::take(&mut state.drawn);
        if !self.floating_props_shown() {
            self.toolbar.popout_rect = None;
        } else if !drawn {
            // The view starts where the tool bar's column ends.
            let view = self.viewport_rect;
            let column = Rect::from_min_max(view.left_top(), view.left_bottom());
            let width = self.toolbar.popout_width.unwrap_or(OPEN_DEFAULT);
            self.draw_floating_props(ctx, column, width);
        }
        self.toolbar.popout_rect
    }

    /// The title strip's text: the tool's name, or with no tool the item's.
    pub(crate) fn floating_props_title(&self) -> String {
        if self.tool_is_active() {
            return self.tool_properties_title().to_owned();
        }
        match self.editor.scene.active() {
            Some(item) => item.name.clone(),
            None => mini_properties::ACTION.to_owned(),
        }
    }

    /// The rows under the title strip.
    pub(crate) fn floating_props_body(&mut self, ui: &mut Ui) {
        if self.tool_is_active() {
            let body = ui.available_rect_before_wrap();
            self.tool_properties_panel(ui, body, false);
            return;
        }
        ScrollArea::vertical()
            .id_salt("mini-properties-rows")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = crate::form::layout::panel::ROW_GAP;
                // GitHub #31: rows stop short of the scroll bar.
                let room = crate::form::layout::scroll_bar_room(ui);
                ui.set_max_width((ui.available_width() - room).max(0.));
                crate::form::rows::scope(ui, "mini-properties", |ui| {
                    if self.editor.scene.active().is_some() {
                        self.item_mini_properties(ui);
                    } else {
                        ui.weak("Select an item or a tool.");
                    }
                });
            });
    }
}
