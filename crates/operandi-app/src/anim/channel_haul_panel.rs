//! C opens Channel Haul's panel (Jason 2026-12-16): turning Channel Haul
//! on with its command (the C key over a 3D view, the menu) opens Mini
//! Properties centred at the bottom of the 3D view, showing each channel
//! the tool hauls with its name and value
//! (`channel_haul_ui::channel_haul_properties`); the values drag there
//! too. The panel goes when Channel Haul turns off (C again, Q, Esc,
//! another tool). A Mini Properties the Space key opened is left alone:
//! it was the user's, not the tool's (UIC-66). While the tool is on, the
//! status line reads "Channel Haul [Snap: ON/OFF]". The panel opens
//! where it was last left (CC-41), and a row's dot turns yellow once its
//! value is edited; clicking it puts the value back (CC-42).
use crate::tools::mini_properties::{self, MiniProperties};
use crate::*;

/// The status line's text while Channel Haul is on starts with this.
const STATUS: &str = "Channel Haul [Snap: ";
/// Gap between the panel's bottom and the 3D view's bottom edge, points.
const BOTTOM_GAP: f32 = 12.;

impl Operandi {
    /// After the Channel Haul command: when the tool came on and Mini
    /// Properties isn't open, opens it as the tool's panel.
    pub(crate) fn open_channel_haul_panel(&mut self) {
        if self.editor.session.channel_haul.is_none() {
            return;
        }
        self.status = self.channel_haul_status();
        if self.mini_properties.is_some() || self.toolbar.floating.open {
            return;
        }
        // CC-41: it opens where it was last left.
        if let Some(last) = self.until_quit.haul_panel {
            self.mini_properties = Some(last);
            return;
        }
        // The pop-over hangs above-left of `at` (MP-04), so `at` is the
        // bottom-right corner of a panel centred on the view's bottom.
        let view = self.viewport_rect;
        let mut panel = MiniProperties {
            at: view.center(),
            moved: Vec2::ZERO,
            top_left: None,
            by_haul: true,
        };
        // Set first: its width depends on being the Channel Haul panel.
        self.mini_properties = Some(panel);
        let width = mini_properties::width(self);
        panel.at = pos2(
            view.center().x + width / 2. + mini_properties::OFFSET,
            view.bottom() - BOTTOM_GAP + mini_properties::OFFSET,
        );
        self.mini_properties = Some(panel);
    }

    /// "Channel Haul [Snap: OFF]".
    fn channel_haul_status(&self) -> String {
        let snap = if self.snapping.enabled { "ON" } else { "OFF" };
        format!("{STATUS}{snap}]")
    }

    /// Once a frame: the panel C opened closes once Channel Haul is off,
    /// and the status line follows the tool (and Snap) while it is on.
    pub(crate) fn channel_haul_panel_frame(&mut self) {
        let on = self.editor.session.channel_haul.is_some();
        if self.mini_properties.is_some_and(|m| m.by_haul) && !on {
            // CC-41: remember where it was for next time.
            self.until_quit.haul_panel = self.mini_properties.take();
        }
        if !on {
            // CC-42: edits count from the next time the tool comes on.
            self.haul_panel_starts.clear();
        }
        if self.status.starts_with(STATUS) {
            self.status = if on {
                self.channel_haul_status()
            } else {
                String::new()
            };
        }
    }
}

/// Radius of a row's edited dot (CC-42), points.
const DOT_RADIUS: f32 = 3.5;
/// The edited dot's colour (CC-42: yellow once the value has changed).
const DOT_YELLOW: Color32 = Color32::from_rgb(235, 200, 40);

impl Operandi {
    /// CC-42: a row's dot at its right. It turns yellow once the channel's
    /// value differs from what it was when the panel first listed it;
    /// clicking the yellow dot puts that value back (one undo step).
    /// Returns the command line the click asks for.
    pub(crate) fn channel_haul_edit_dot(
        &mut self,
        ui: &Ui,
        rect: Rect,
        response: &Response,
        key: &operandi_core::animation::ChannelKey,
    ) -> Option<String> {
        let now = operandi_core::animation::read(&self.editor.scene, key)?;
        let start = *self.haul_panel_starts.entry(key.clone()).or_insert(now);
        if now == start {
            return None;
        }
        ui.painter()
            .circle_filled(rect.center(), DOT_RADIUS, DOT_YELLOW);
        response
            .clone()
            .on_hover_text("Edited: click to put the value back");
        response.clicked().then(|| {
            let time = self.editor.key_time();
            operandi_core::channel_set_values::line(&[(key.clone(), start)], time)
        })
    }
}
