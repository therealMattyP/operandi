//! Where a 3D handle's tooltip shows (UIC-05; Jason, 2026-12-31): beside
//! the pointer, just above or below it, on the side facing away from what
//! the tool works on. A handle isn't a widget of its own, so without this
//! the tooltip is placed for the whole view and lands at its edge.
use super::*;
use crate::handle_tips::HandleTip;
use eframe::egui::{RectAlign, Tooltip};

/// Room kept above the pointer, enough to leave the handle in sight.
const ABOVE_POINTER: f32 = 14.;
/// Room kept below it, enough for the arrow cursor too.
const BELOW_POINTER: f32 = 22.;
/// The widest a handle's tooltip gets. Longer texts wrap, so one fits
/// beside the handles instead of reaching across them.
const TIP_WIDTH: f32 = 260.;
/// Room around the tooltip's text.
const TIP_MARGIN: Vec2 = vec2(6., 3.);
/// The tooltip's background: black, half see-through, so the model still
/// shows behind it (Jason, 2026-12-31).
const TIP_SHADE: u8 = 128;
const TIP_ROUNDING: f32 = 3.;

/// Where a tooltip of `size` goes for `pointer` in the view `r`: above or
/// below, and its left edge. Away from `middle`; the other way up where
/// there is no room, and slid along to stay in the view.
fn place(pointer: Pos2, middle: Pos2, size: Vec2, r: Rect) -> (bool, f32) {
    let over = pointer.y - ABOVE_POINTER - r.top();
    let under = r.bottom() - pointer.y - BELOW_POINTER;
    let above = if pointer.y <= middle.y {
        over >= size.y || over >= under
    } else {
        under < size.y && over > under
    };
    let outward = if pointer.x >= middle.x {
        pointer.x
    } else {
        pointer.x - size.x
    };
    (above, outward.min(r.right() - size.x).max(r.left()))
}

impl Operandi {
    /// The middle of what the live tool works on, on screen; the view's
    /// middle when it has no handles there.
    fn worked_on_middle(&self, r: Rect) -> Pos2 {
        let project = |at: DVec3| self.camera.project(at, r).map(|(p, _)| p);
        if let Some(bend) = self.shown_bend() {
            return project(bend.on_curve(0.5, DVec3::ZERO)).unwrap_or(r.center());
        }
        if let Some(spiral) = self.shown_spiral() {
            let middle = spiral.point(spiral.options.current);
            return project(middle).unwrap_or(r.center());
        }
        let handles = self.handles(r);
        if handles.is_empty() {
            return r.center();
        }
        let sum = handles
            .iter()
            .fold(Vec2::ZERO, |sum, h| sum + h.1.to_vec2());
        (sum / handles.len() as f32).to_pos2()
    }

    /// Shows `tip`'s name beside the handle under the pointer, and leaves
    /// its how-to for the center bar
    /// (center_bar.rs). `response` is the 3D view `r`'s.
    pub(crate) fn show_handle_tip(&self, response: &Response, r: Rect, tip: HandleTip) {
        let Some(pointer) = response.hover_pos() else {
            return;
        };
        let HandleTip { name, how } = tip;
        let ctx = &response.ctx;
        self.center_bar.tell(how);
        let mut tooltip = Tooltip::for_enabled(response);
        if !tooltip.popup.is_open() {
            return;
        }
        let font = egui::TextStyle::Body.resolve(&ctx.style());
        let size = ctx.fonts_mut(|f| {
            f.layout(name.clone(), font, Color32::WHITE, TIP_WIDTH)
                .size()
        }) + TIP_MARGIN * 2.;
        let (above, left) = place(pointer, self.worked_on_middle(r), size, r);
        let clear = Rect::from_min_max(
            pos2(left, pointer.y - ABOVE_POINTER),
            pos2(left + size.x, pointer.y + BELOW_POINTER),
        );
        let align = if above {
            RectAlign::TOP_START
        } else {
            RectAlign::BOTTOM_START
        };
        let frame = egui::Frame::NONE
            .fill(Color32::from_black_alpha(TIP_SHADE))
            .corner_radius(TIP_ROUNDING)
            .inner_margin(TIP_MARGIN);
        tooltip.popup = tooltip.popup.anchor(clear).align(align).frame(frame);
        tooltip.gap(0.).show(|ui| {
            ui.set_max_width(TIP_WIDTH);
            ui.label(egui::RichText::new(name).color(Color32::WHITE));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_goes_away_from_the_mesh_and_stays_in_the_view() {
        let view = Rect::from_min_size(pos2(200., 50.), vec2(1000., 800.));
        let size = vec2(300., 30.);
        let at = |x: f32, y: f32| place(pos2(x, y), view.center(), size, view);
        assert_eq!(at(750., 300.), (true, 750.));
        assert_eq!(at(650., 300.), (true, 350.));
        assert_eq!(at(750., 600.), (false, 750.));
        assert_eq!(at(650., 600.), (false, 350.));
        // No room outward: the other side up or down, slid along sideways.
        assert_eq!(at(750., 60.), (false, 750.));
        assert_eq!(at(750., 840.), (true, 750.));
        assert_eq!(at(1190., 300.), (true, 900.));
        assert_eq!(at(210., 300.), (true, 200.));
    }
}
