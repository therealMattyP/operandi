//! Where the handles in the 3D view are, by the names their tooltips show
//! (UIC-05), so a lesson or the MCP Bridge can point at one by name.
//!
//! Each kind of handle says where it can be grabbed; the name is what the
//! tooltip there says, so the two can't drift apart.
use super::*;
use crate::handle_tips::HandleTip;

/// Handles nearer than this on the screen are in one spot.
const SAME_SPOT: f32 = 3.;

impl Operandi {
    /// Every handle there is, seen from the view `r`: its name, and where to
    /// grab it. From the top of the view down.
    pub(crate) fn named_handles(&self, r: Rect) -> Vec<(String, Pos2)> {
        let on_screen = |at: DVec3| self.camera.project(at, r).map(|(p, _)| p);
        let mut named: Vec<(String, Pos2)> = self
            .handles(r)
            .into_iter()
            .map(|(id, _, end, label)| (self.handle_tooltip(id, &label).name, end))
            .collect();
        let precise = self.precision_points(r).into_iter();
        let precise = precise.map(|(_, at, tip)| (tip.name, at));
        for (name, at) in precise.chain(self.falloff_places(r)) {
            named.extend(on_screen(at).map(|at| (name, at)));
        }
        let mut spots = self.bend_places(r);
        spots.extend(self.bend_box_places(r));
        spots.extend(self.primitive_slice_places(r));
        let item = self.item_handles(r).map(|h| h.grabs).unwrap_or_default();
        spots.extend(item.into_iter().filter_map(|(_, at)| on_screen(at)));
        let name = |at: Pos2| Some((self.spot_tip(at, r)?.name, at));
        named.extend(spots.into_iter().filter_map(name));
        named.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
        // Two on one spot are one to the eye.
        let mut shown: Vec<(String, Pos2)> = Vec::new();
        for (name, at) in named {
            let same = |(n, p): &(String, Pos2)| *n == name && p.distance(at) < SAME_SPOT;
            if !shown.iter().any(same) {
                shown.push((name, at));
            }
        }
        shown
    }

    /// The tooltip of the handle at `at` that isn't one of the live tool's
    /// own, as `view_overlays.rs` asks for it.
    fn spot_tip(&self, at: Pos2, r: Rect) -> Option<HandleTip> {
        self.bend_tooltip(at, r)
            .or_else(|| self.bend_box_tooltip(at, r))
            .or_else(|| self.primitive_slice_tooltip(at, r))
            .or_else(|| self.other_handle_tip(at, r))
    }
}
