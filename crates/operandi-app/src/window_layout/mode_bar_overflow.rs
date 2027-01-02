//! The mode bar's parts and its overflow menu (#445). When the window is
//! too narrow for the whole bar, the parts that don't fit leave the bar's
//! end and go into a "»" menu after the last part that fits, so every
//! button stays reachable at any window width (the same idea as the tab
//! overflow, UIC-155).
//!
//! Each part's width is measured as it draws and kept for the next frame;
//! the bar shows as many parts as fit in that order.

use crate::*;
use egui::containers::PopupCloseBehavior;

/// The mode bar's parts, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeBarPart {
    /// Vertices, Edges, Polygons (MB-01..15), then Items.
    Components,
    /// Materials (polygon tag) mode and its tag type (Note 04), then the
    /// nested Center / Pivot button to its right (Jason, 2026-12-14).
    Tags,
    ActionCenter,
    Falloff,
    Symmetry,
    /// MC-03.
    MeshConstraint,
    /// SN-01.
    Snapping,
    /// Issue #142.
    WorkPlane,
    /// DA-1.
    DropAction,
    /// Render (F9) and Preview (F8).
    Render,
    /// The slot kits add buttons to (mode_bar_kits.rs); only there while
    /// something is in it.
    Kits,
    /// TK-70: the timeline's clock button.
    Timeline,
}

impl ModeBarPart {
    pub(crate) const ALL: [ModeBarPart; 12] = [
        ModeBarPart::Components,
        ModeBarPart::Tags,
        ModeBarPart::ActionCenter,
        ModeBarPart::Falloff,
        ModeBarPart::Symmetry,
        ModeBarPart::MeshConstraint,
        ModeBarPart::Snapping,
        ModeBarPart::WorkPlane,
        ModeBarPart::DropAction,
        ModeBarPart::Render,
        ModeBarPart::Kits,
        ModeBarPart::Timeline,
    ];

    /// The part's name in the overflow button's tooltip.
    pub(crate) fn name(self) -> &'static str {
        match self {
            ModeBarPart::Components => "Selection Modes",
            ModeBarPart::Tags => "Materials, Center and Pivot",
            ModeBarPart::ActionCenter => "Action Center",
            ModeBarPart::Falloff => "Falloff",
            ModeBarPart::Symmetry => "Symmetry",
            ModeBarPart::MeshConstraint => "Mesh Constraint",
            ModeBarPart::Snapping => "Snapping",
            ModeBarPart::WorkPlane => "Work Plane",
            ModeBarPart::DropAction => "Drop Action",
            ModeBarPart::Render => "Render and Preview",
            ModeBarPart::Kits => "Kit Buttons",
            ModeBarPart::Timeline => "Timeline",
        }
    }

    /// The part's place in [`Self::ALL`].
    fn place(self) -> usize {
        self as usize
    }

    /// Parts that start a group have a separator before them, as the bar
    /// always had: after the selection modes, after Materials, before what
    /// kits add and before the timeline button.
    fn starts_group(self) -> bool {
        matches!(
            self,
            ModeBarPart::Tags
                | ModeBarPart::ActionCenter
                | ModeBarPart::Kits
                | ModeBarPart::Timeline
        )
    }
}

/// The room kept at the bar's end for the overflow button: the "»" glyph
/// and egui's button padding, with a little to spare.
pub(crate) const OVERFLOW_BUTTON_WIDTH: f32 = 24.;

/// The overflow button's glyph.
pub(crate) const OVERFLOW_GLYPH: &str = "»";

/// Where each part's width from the last frame it was drawn is kept.
fn widths_id() -> Id {
    Id::new("mode-bar-part-widths")
}

/// Where the top bar's last centring offset is kept.
fn centre_offset_id() -> Id {
    Id::new("mode-bar-centre-offset")
}

/// How many of the parts, in order, fit in `available` points when they
/// are `widths` wide with `spacing` between them. When they don't all
/// fit, room for the overflow button (`overflow` wide, after one more
/// `spacing`) is kept at the end. A part never yet drawn has width 0, so
/// it is drawn (and measured) once before it can move into the menu.
pub(crate) fn shown_count(widths: &[f32], available: f32, spacing: f32, overflow: f32) -> usize {
    let total = widths.iter().sum::<f32>() + spacing * widths.len().saturating_sub(1) as f32;
    if total <= available {
        return widths.len();
    }
    let room = available - overflow - spacing;
    let mut used = 0.;
    for (count, width) in widths.iter().enumerate() {
        let gap = if count == 0 { 0. } else { spacing };
        used += gap + width;
        if used > room {
            return count;
        }
    }
    widths.len()
}

/// How far in from the row's start the centred parts (`widths` wide, with
/// `spacing` between them) begin so that they sit centred in the window.
/// The row starts `before` points into the window and has `available`
/// points for them; past that, `after` points to the window's right edge
/// are kept for the buttons pinned there. The group never leaves its
/// room, so in a narrow window it sits off centre. `None` when the parts
/// don't all fit, or one hasn't been measured yet.
pub(crate) fn centre_offset(
    widths: &[f32],
    spacing: f32,
    available: f32,
    before: f32,
    after: f32,
) -> Option<f32> {
    if widths.iter().any(|&w| w <= 0.) {
        return None;
    }
    let total = widths.iter().sum::<f32>() + spacing * widths.len().saturating_sub(1) as f32;
    if total > available {
        return None;
    }
    let window = before + available + after;
    let centred = (window - total) / 2. - before;
    Some(centred.clamp(0., available - total))
}

impl Operandi {
    /// The centring offset for the top bar's first row (`centre_offset`),
    /// from the parts' widths measured last frame. Until every part has
    /// been drawn once the row isn't centred, so another frame is asked
    /// for to centre it.
    ///
    /// While Shift, Ctrl or Alt is held, buttons swap to their variants
    /// and change width; the row keeps the offset it had before the key
    /// went down, so the buttons don't slide away from the pointer
    /// (MB-01..15, MC-03 Option-click).
    pub(crate) fn mode_bar_centre_offset(
        &self,
        ui: &Ui,
        parts: &[ModeBarPart],
        available: f32,
        before: f32,
        after: f32,
    ) -> Option<f32> {
        let widths = ui
            .data(|d| d.get_temp::<[f32; ModeBarPart::ALL.len()]>(widths_id()))
            .unwrap_or_default();
        let widths = self
            .shown_parts(parts)
            .into_iter()
            .map(|p| widths[p.place()]);
        let widths = &widths.collect::<Vec<f32>>()[..];
        if widths.iter().any(|&w| w <= 0.) {
            ui.ctx().request_repaint();
        }
        let offset = centre_offset(
            widths,
            ui.spacing().item_spacing.x,
            available,
            before,
            after,
        );
        let held = ui.input(|i| i.modifiers.any());
        let kept = ui.data(|d| d.get_temp::<f32>(centre_offset_id()));
        match (offset, kept) {
            (Some(_), Some(kept)) if held => Some(kept.min(available)),
            _ => {
                ui.data_mut(|d| match offset {
                    Some(offset) => d.insert_temp(centre_offset_id(), offset),
                    None => d.remove::<f32>(centre_offset_id()),
                });
                offset
            }
        }
    }

    /// The mode bar's parts that fit in `ui`'s row, then the overflow
    /// button with the rest.
    pub(crate) fn mode_bar_parts(&mut self, ui: &mut Ui) {
        self.mode_bar_parts_of(ui, &ModeBarPart::ALL);
    }

    /// `parts` without the kits' slot while nothing is in it.
    fn shown_parts(&self, parts: &[ModeBarPart]) -> Vec<ModeBarPart> {
        let kits = self.mode_bar_has_kits();
        let mut shown = parts.to_vec();
        shown.retain(|&p| kits || p != ModeBarPart::Kits);
        shown
    }

    /// `mode_bar_parts` for `parts`, the first of `ModeBarPart::ALL` (the
    /// top bar pins the last ones to the window's right edge).
    pub(crate) fn mode_bar_parts_of(&mut self, ui: &mut Ui, parts: &[ModeBarPart]) {
        debug_assert_eq!(parts, &ModeBarPart::ALL[..parts.len()]);
        let parts = &self.shown_parts(parts)[..];
        let mut widths = ui
            .data(|d| d.get_temp::<[f32; ModeBarPart::ALL.len()]>(widths_id()))
            .unwrap_or_default();
        // The room up to the bar's visible edge. A wider row above it (the
        // tool set bar in a narrow window) can stretch the panel's own
        // width past the window, so the clip edge decides.
        let available = ui
            .available_width()
            .min(ui.clip_rect().right() - ui.cursor().min.x);
        let count = shown_count(
            &parts.iter().map(|p| widths[p.place()]).collect::<Vec<_>>(),
            available,
            ui.spacing().item_spacing.x,
            OVERFLOW_BUTTON_WIDTH,
        );
        for &part in &parts[..count] {
            let drawn = ui.scope(|ui| {
                if part.starts_group() {
                    ui.separator();
                }
                self.mode_bar_part(ui, part);
            });
            widths[part.place()] = drawn.response.rect.width();
            #[cfg(test)]
            self.layouts
                .mode_bar_rects
                .insert(format!("part:{}", part.name()), drawn.response.rect);
        }
        ui.data_mut(|d| d.insert_temp(widths_id(), widths));
        let hidden = &parts[count..];
        #[cfg(test)]
        {
            self.layouts.mode_bar_hidden = hidden.to_vec();
            self.layouts.mode_bar_overflow_rect = None;
        }
        if !hidden.is_empty() {
            self.mode_bar_overflow(ui, hidden);
        }
    }

    /// The "»" button at the bar's end; its menu holds the parts that
    /// didn't fit, every button on a line of its own, working as they do
    /// in the bar. It stays
    /// open while its own buttons are clicked (Snapping and other
    /// switches), so their drop-downs can open from it; a click outside
    /// it, or a choice in one of those drop-downs, closes it.
    fn mode_bar_overflow(&mut self, ui: &mut Ui, hidden: &[ModeBarPart]) {
        let names: Vec<&str> = hidden.iter().map(|p| p.name()).collect();
        let response = ui
            .button(OVERFLOW_GLYPH)
            .on_hover_text(format!("More: {}", names.join(", ")));
        #[cfg(test)]
        {
            self.layouts.mode_bar_overflow_rect = Some(response.rect);
        }
        Popup::menu(&response)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                #[cfg(test)]
                self.layouts.mode_bar_menu_parts.clear();
                for (k, &part) in hidden.iter().enumerate() {
                    if k > 0 && part.starts_group() {
                        ui.separator();
                    }
                    // UIC-323: one column. A part with several buttons
                    // (Render and Preview, the selection modes) stacks
                    // them too, instead of putting them side by side on
                    // its line (#445).
                    let drawn = ui.vertical(|ui| self.mode_bar_part(ui, part));
                    #[cfg(test)]
                    self.layouts
                        .mode_bar_menu_parts
                        .push((part, drawn.response.rect));
                    #[cfg(not(test))]
                    let _ = drawn;
                }
            });
    }

    /// Draws one part of the mode bar.
    pub(crate) fn mode_bar_part(&mut self, ui: &mut Ui, part: ModeBarPart) {
        // UIC-01 / UIC-23: an "on" button takes the on-accent text colour
        // (black by default), like the Vertices/Edges/Polygons buttons. The
        // app-wide text override would otherwise paint every button's text
        // white, lit or not (Jason, 2026-12-21). Menus opened from here
        // are separate popups and keep the override.
        ui.visuals_mut().override_text_color = None;
        match part {
            ModeBarPart::Components => {
                use crate::window_layout::button_variants::ButtonId;
                // SMB-01: the four selection switches come first.
                self.selection_toggles(ui);
                // MB-01..15: each mode button swaps to its variants while
                // Shift, Ctrl or Alt is held (button_variants.rs).
                for button in [
                    ButtonId::Vertices,
                    ButtonId::Edges,
                    ButtonId::Polygons,
                    ButtonId::Items,
                ] {
                    let response = self.component_button(ui, button);
                    self.place_of(ui, button.base().shortcut_action(), response.rect);
                    self.variant_click(ui, button, &response);
                }
            }
            ModeBarPart::Tags => {
                self.tag_mode_controls(ui);
                self.center_pivot_button(ui);
            }
            ModeBarPart::ActionCenter => self.action_center_button(ui),
            ModeBarPart::Falloff => {
                let from = ui.cursor().min;
                self.falloff_button(ui);
                let to = ui.min_rect().max;
                self.place_of_part(ui, part, Rect::from_min_max(from, to));
            }
            ModeBarPart::Symmetry => self.symmetry_menu(ui),
            ModeBarPart::MeshConstraint => self.mesh_constraint_button(ui),
            ModeBarPart::Snapping => self.snapping_button(ui),
            ModeBarPart::WorkPlane => self.work_plane_button(ui),
            ModeBarPart::DropAction => self.drop_action_menu(ui),
            ModeBarPart::Render => self.render_buttons(ui),
            ModeBarPart::Kits => self.mode_bar_kits(ui),
            ModeBarPart::Timeline => self.timeline_toggle_button(ui),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACING: f32 = 4.;

    #[test]
    fn every_part_shows_when_the_bar_fits() {
        let widths = [100., 50., 80.];
        // 100 + 4 + 50 + 4 + 80 = 238.
        assert_eq!(shown_count(&widths, 238., SPACING, 24.), 3);
        assert_eq!(shown_count(&widths, 900., SPACING, 24.), 3);
    }

    #[test]
    fn a_narrow_bar_keeps_room_for_the_overflow_button() {
        let widths = [100., 50., 80.];
        // 237 is one short of all three; the button needs 24 + 4 after
        // the parts, so 100 + 4 + 50 = 154 fits under 237 - 28 = 209.
        assert_eq!(shown_count(&widths, 237., SPACING, 24.), 2);
        // 154 doesn't fit under 181 - 28 = 153: only the first part.
        assert_eq!(shown_count(&widths, 181., SPACING, 24.), 1);
        // Too narrow for even the first: everything is in the menu.
        assert_eq!(shown_count(&widths, 60., SPACING, 24.), 0);
    }

    #[test]
    fn parts_not_yet_measured_are_drawn_once() {
        // A part that was never drawn counts as 0 wide, so it is drawn
        // (and measured) before it can move into the menu.
        assert_eq!(shown_count(&[0., 0., 0.], 10., SPACING, 24.), 3);
    }

    #[test]
    fn the_row_is_centred_when_it_fits() {
        // 100 + 50 + 80 with two gaps: 238 wide. A row starting at the
        // window's edge with 438 to spare and nothing pinned right leaves
        // 100 each side.
        let offset = centre_offset(&[100., 50., 80.], SPACING, 438., 0., 0.);
        assert_eq!(offset, Some(100.));
        // Exactly full: no room either side.
        assert_eq!(
            centre_offset(&[100., 50., 80.], SPACING, 238., 0., 0.),
            Some(0.)
        );
    }

    #[test]
    fn the_row_is_centred_in_the_window_not_after_the_tool_sets() {
        // The row starts 100 into a 1000 window and stops 60 short of its
        // right edge (the pinned buttons): the group's centred start is
        // (1000 - 238) / 2 = 381 into the window, 281 into the row.
        let offset = centre_offset(&[100., 50., 80.], SPACING, 840., 100., 60.);
        assert_eq!(offset, Some(281.));
    }

    #[test]
    fn a_narrow_window_pushes_the_row_off_centre() {
        // Centred would start at (538 - 238) / 2 = 150, inside the 200
        // the tool sets take; the group starts at the row instead.
        let offset = centre_offset(&[100., 50., 80.], SPACING, 300., 200., 38.);
        assert_eq!(offset, Some(0.));
        // Centred would run into the buttons pinned on the right: the
        // group ends where they start.
        let offset = centre_offset(&[100., 50., 80.], SPACING, 300., 0., 400.);
        assert_eq!(offset, Some(62.));
    }

    #[test]
    fn the_row_is_not_centred_when_it_overflows_or_is_unmeasured() {
        assert_eq!(
            centre_offset(&[100., 50., 80.], SPACING, 237., 0., 0.),
            None
        );
        assert_eq!(centre_offset(&[100., 0., 80.], SPACING, 900., 0., 0.), None);
    }

    #[test]
    fn every_part_has_a_name() {
        for part in ModeBarPart::ALL {
            assert!(!part.name().is_empty(), "{part:?}");
        }
    }
}
