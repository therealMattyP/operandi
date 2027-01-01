//! The tool set buttons (Model, UV, Brush, …) at the mode bar's left end
//! (Jason, 2026-12-17, "centred modes" mock-up). The row that held them
//! under the menu bar, with the logo, is gone, so the views gain its
//! height.
//!
//! Each button shows its set's flat glyph instead of its name (Jason,
//! 2026-12-18); the name is in the tooltip (UIC-04), and the glyph takes
//! the button's text colour, so the current set reads like a selected
//! label (UIC-197).
//!
//! The buttons sit in a segment as wide as Open's shipped toolbox column,
//! whatever width the column has now: dragging the tool bar wider or
//! narrower, or folding it to Compact or Collapsed, moves neither them
//! nor the selection modes after them (Jason, 2026-12-31 and 2027-01-01).
//! That width holds every set, so none ever goes into a menu. With no
//! toolbox column under the bar (the toolbox floats, its column is
//! collapsed, or the bar sits beside the message line at the bottom) the
//! buttons take their natural width.
//!
//! A click runs `operandi.toolbox.set <set>`, as the old row's buttons
//! did: it only swaps the toolbox tabs, never the layout.
use crate::toolbar_mode::OPEN_DEFAULT;
use crate::window_layout::toolbox::ToolSet;
use crate::*;

/// The horizontal button padding over the toolbox column, where the normal
/// padding is too wide for every set: enough to keep the selected button's
/// fill around its glyph.
const TIGHT_PADDING: f32 = 3.;
/// A tool set glyph's size in points: inside the mode bar's 22-point row,
/// the same height as the selection modes' 20-point pictures once the
/// flat glyph's own 1-point margin is counted (Jason, 2026-12-18: "small,
/// match the row").
pub(crate) const ICON_SIZE: f32 = 18.;
/// How far the toolbox column's left edge may sit from the bar's left
/// edge and still count as the column under the bar (panel margins).
const COLUMN_SLACK: f32 = 16.;

impl Operandi {
    /// The tool set segment at the start of the mode bar's row. Returns
    /// the right edge of its last button.
    pub(crate) fn tool_set_segment(&mut self, ui: &mut Ui) -> f32 {
        #[cfg(test)]
        self.layouts.tool_set_rects.clear();
        let start = ui.cursor().min.x;
        let spacing = ui.spacing().item_spacing.x;
        // The segment ends one item gap before the shipped column's right
        // edge, so the next part (the selection modes) starts there.
        let room = self
            .toolbox_column_left(ui)
            .map(|left| left + OPEN_DEFAULT - start - spacing);
        ui.scope(|ui| {
            if room.is_some() {
                ui.spacing_mut().button_padding.x = TIGHT_PADDING;
            }
            for &set in ToolSet::ALL {
                self.tool_set_button(ui, set);
            }
        });
        let buttons_end = ui.cursor().min.x - spacing;
        match room {
            Some(room) => {
                let used = ui.cursor().min.x - start - spacing;
                ui.add_space((room - used).max(0.));
            }
            None => {
                ui.separator();
            }
        }
        #[cfg(test)]
        {
            self.layouts.tool_set_segment_rect = Some(Rect::from_x_y_ranges(
                start..=ui.cursor().min.x,
                ui.max_rect().y_range(),
            ));
        }
        buttons_end
    }

    /// A set's button: its glyph on the bar, its name in the tooltip
    /// (UIC-04).
    fn tool_set_button(&mut self, ui: &mut Ui, set: ToolSet) {
        let line = format!("operandi.toolbox.set {}", set.label());
        let on = self
            .commands
            .state(self, &line)
            .is_some_and(|state| state.on);
        // `Button::new` keeps the glyph at its full size (the image
        // constructors cap it at the font height).
        let button = match crate::icons::image(ui, set.icon(), ICON_SIZE) {
            Some(image) => Button::selectable(on, image),
            // No picture (it failed to load): the name stands in.
            None => Button::selectable(on, set.label()),
        };
        let response = ui.add(button.image_tint_follows_text_color(true));
        response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, set.label()));
        #[cfg(test)]
        self.layouts.tool_set_rects.push((set, response.rect));
        let response = response.on_hover_text(set.label());
        if response.clicked() {
            self.execute(&line);
        }
        self.pick_opener_menu(&response, &line);
    }

    /// The screen x of the docked toolbox column's left edge, when that
    /// column starts at the bar's left end. The edge a drag moves is the
    /// other one, so this stays put.
    fn toolbox_column_left(&self, ui: &Ui) -> Option<f32> {
        if self.is_floating(floating::Panel::Toolbox) || self.layouts.left_collapsed {
            return None;
        }
        let laid_out = if self.layouts.mixed_dock {
            let tree = &self.views.main;
            let id = crate::toolbar_mode::bar_column(tree)
                .map(|bar| bar.split)
                .or_else(|| tree.tiles.find_pane(&operandi_layout::Pane::Toolbox))?;
            tree.tiles.rect(id)
        } else {
            egui::containers::panel::PanelState::load(ui.ctx(), Id::new("tools")).map(|s| s.rect)
        };
        // The views are laid out after this bar, so on a layout's first
        // frame the column has no rect yet: assume the window's left edge,
        // so the bar doesn't jump a frame later.
        let left = laid_out.map_or_else(|| ui.ctx().content_rect().left(), |r| r.left());
        (left <= ui.max_rect().left() + COLUMN_SLACK).then_some(left)
    }
}
