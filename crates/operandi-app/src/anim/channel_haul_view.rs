//! Channel Haul in a 3D view (FreeHaul stage 1c): presses, drags and
//! releases while the tool is on, and the overlay naming what a drag
//! changes. The drag itself is a core transaction
//! (`channel_haul_session.rs`): preview with no history, ONE
//! `operandi.channel.setValues` line on release (UIC-53), nothing on
//! cancel.
//!
//! Press routing while Channel Haul is on (provisional rules, Jason
//! 2026-12-12 "pick sensible rules for now"):
//! - navigation presses navigate as always;
//! - a button with channels assigned starts a drag of those channels;
//! - an unassigned left or right press does nothing: clicks in a 3D view
//!   never select while a tool is on (UIC-77, UIC-78; OH-Q8);
//! - an unassigned middle press falls through to the view's own middle
//!   gestures.
use crate::*;
use operandi_core::animation::{ChannelKey, HaulRate};
use operandi_core::haul::Button;

/// UIC-53: Shift moves a drag 10 times faster, Ctrl (Option on a Mac) 10
/// times slower, from the moment the key goes down.
const FAST_SPEED: f64 = 10.;
const SLOW_SPEED: f64 = 0.1;

/// The overlay lists at most this many channels; the rest are counted.
const OVERLAY_ROWS: usize = 6;
/// The overlay sits this far right of and below the pointer, points.
const OVERLAY_OFFSET: Vec2 = vec2(18., 18.);
const OVERLAY_FONT: f32 = 11.;
const OVERLAY_ROW_HEIGHT: f32 = 14.;
const OVERLAY_PAD: f32 = 4.;
const OVERLAY_WIDTH: f32 = 220.;

/// A channel's drag rate: the Channels panel's Value-column rate, so a
/// channel moves the same in the panel and in a view.
fn rate(scene: &operandi_core::Scene, key: &ChannelKey) -> HaulRate {
    let (per_px, whole) = crate::anim::channels_list_values::drag_step(scene, key);
    HaulRate { per_px, whole }
}

/// The speed the held modifiers ask for (UIC-53).
pub(crate) fn speed(modifiers: Modifiers) -> f64 {
    if modifiers.shift {
        FAST_SPEED
    } else if modifiers.ctrl || modifiers.alt {
        SLOW_SPEED
    } else {
        1.
    }
}

impl Operandi {
    /// Whether a press in a 3D view belongs to Channel Haul: the tool is
    /// on, no drag is held and the press isn't navigation.
    pub(crate) fn channel_haul_takes_press(
        &self,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> bool {
        self.editor.session.channel_haul.is_some()
            && self.editor.channel_haul_button().is_none()
            && self
                .input_preferences
                .navigation
                .navigation(button, modifiers)
                .is_none()
            && crate::haul_view::button_of(button)
                .is_some_and(|b| b != Button::Middle || self.channel_haul_button_assigned(b))
    }

    /// Whether any channel a press of `button` would drag is assigned to it.
    fn channel_haul_button_assigned(&self, button: Button) -> bool {
        self.channel_haul_rows()
            .iter()
            .any(|row| row.slot.button == button)
    }

    /// A press Channel Haul takes: starts a drag when the button drives
    /// any editable channel, else does nothing (UIC-78).
    pub(crate) fn channel_haul_press_view(&mut self, pos: Pos2, button: PointerButton) {
        let Some(which) = crate::haul_view::button_of(button) else {
            return;
        };
        if !self.confirm_fields() {
            return;
        }
        if !self.editor.channel_haul_press(which, [pos.x, pos.y], &rate) {
            self.status = "Channel Haul: nothing is assigned to this button".into();
        }
    }

    /// The pointer moved during a held drag: preview the new values.
    pub(crate) fn channel_haul_motion_view(&mut self, ui: &Ui, pos: Pos2) {
        let speed = speed(ui.input(|i| i.modifiers));
        // DF-01: the user's drag feel, as for every other haul.
        let feel = self.drag_feel();
        if self
            .editor
            .channel_haul_motion([pos.x, pos.y], speed, &feel)
        {
            ui.ctx().request_repaint();
        }
    }

    /// Whether a release ends the held drag (the same button as its press).
    pub(crate) fn channel_haul_owns_release(&self, button: PointerButton) -> bool {
        self.editor.channel_haul_button().is_some()
            && self.editor.channel_haul_button() == crate::haul_view::button_of(button)
    }

    /// Ends the held drag: runs its one command line, if anything moved.
    pub(crate) fn channel_haul_release_view(&mut self) {
        if let Some(line) = self.editor.channel_haul_release() {
            self.execute(&line);
        }
    }

    /// Handles, in order, and takes out of `events` the ones Channel Haul
    /// owns: its presses in view `r`, the moves and the release of its
    /// held drag. A drag whose release was never seen ends first.
    pub(crate) fn channel_haul_take_events(&mut self, ui: &Ui, r: Rect, events: &mut Vec<Event>) {
        self.channel_haul_lost_release(ui);
        if self.editor.session.channel_haul.is_none() {
            return;
        }
        events.retain(|event| match *event {
            Event::PointerButton {
                pos,
                button,
                pressed: true,
                modifiers,
            } if r.contains(pos) && self.channel_haul_takes_press(button, modifiers) => {
                self.channel_haul_press_view(pos, button);
                false
            }
            Event::PointerMoved(pos) if self.editor.channel_haul_button().is_some() => {
                self.channel_haul_motion_view(ui, pos);
                false
            }
            Event::PointerButton {
                button,
                pressed: false,
                ..
            } if self.channel_haul_owns_release(button) => {
                self.channel_haul_release_view();
                false
            }
            _ => true,
        });
    }

    /// A drag whose release this view never saw (outside the window, a
    /// path that returned early) ends like a release once no button is
    /// down.
    fn channel_haul_lost_release(&mut self, ui: &Ui) {
        if self.editor.channel_haul_button().is_some() && !ui.input(|i| i.pointer.any_down()) {
            self.channel_haul_release_view();
        }
    }

    /// The lines the overlay shows during a drag: each channel's name and
    /// value, at most [`OVERLAY_ROWS`], then how many more.
    pub(crate) fn channel_haul_overlay_lines(&self) -> Vec<String> {
        let Some(targets) = self.editor.channel_haul_targets() else {
            return Vec::new();
        };
        let scene = &self.editor.scene;
        let mut lines: Vec<String> = targets
            .iter()
            .take(OVERLAY_ROWS)
            .map(|t| {
                let item = scene
                    .item(t.key.item)
                    .map_or_else(|| t.key.item.to_string(), |i| i.name.clone());
                let name = crate::anim::channels_list_ui::display_name(scene, &t.key);
                let value = crate::anim::channels_list_values::number_text(scene, &t.key)
                    .unwrap_or_default();
                format!("{item}: {name}  {value}")
            })
            .collect();
        if targets.len() > OVERLAY_ROWS {
            lines.push(format!("and {} more", targets.len() - OVERLAY_ROWS));
        }
        lines
    }

    /// Draws the overlay next to the pointer while a drag is held.
    pub(crate) fn draw_channel_haul_overlay(&self, painter: &Painter, r: Rect) {
        let lines = self.channel_haul_overlay_lines();
        let Some(at) = painter.ctx().pointer_latest_pos() else {
            return;
        };
        if lines.is_empty() || !r.contains(at) {
            return;
        }
        let height = lines.len() as f32 * OVERLAY_ROW_HEIGHT + 2. * OVERLAY_PAD;
        let rect = Rect::from_min_size(at + OVERLAY_OFFSET, vec2(OVERLAY_WIDTH, height));
        painter.rect_filled(rect, 3., theme::popup_fill());
        for (i, line) in lines.iter().enumerate() {
            painter.text(
                rect.min + vec2(OVERLAY_PAD, OVERLAY_PAD + i as f32 * OVERLAY_ROW_HEIGHT),
                Align2::LEFT_TOP,
                line,
                FontId::proportional(OVERLAY_FONT),
                theme::text(),
            );
        }
    }
}
