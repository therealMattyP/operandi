//! Drag feel for every viewport drag that changes numbers (Jason,
//! 2026-12-14, approved departure DF-01..05 in
//! docs/SPECIFICATION_QUESTIONS.md; the shared maths is
//! `operandi_core::haul::Feel`):
//!
//! - DF-01 **Up/down boost**: moving the mouse forward and back is harder
//!   than left and right, so up/down travel counts `vertical_gain` times.
//! - DF-02 **Slip tolerance**: a drag off the handles drives both of a
//!   tool's values at once (DT-Q19). The first clear direction is the
//!   drag's main one; the other direction is ignored while the pointer
//!   stays inside a cone of `slip_deg` around the main direction (at least
//!   `slip_px` near the press), and counts from the cone's edge after
//!   that (no jump). The cone grows with the drag, so the drift of a long
//!   sweep doesn't add Inset or Mitering by accident (Jason 2026-12-14: a
//!   fixed 60 px still let long sideways drags miter at the end).
//!
//! All three are Preferences > Display > Tool Handles > Tool Drags
//! (`HandlePreferences`); defaults 1.75×, 40 px, 20° (Jason's picks after
//! tuning, 2026-12-14). Distances are egui points, so a Retina or 4K
//! screen feels the same as a standard one.
use eframe::egui::Vec2;
use glam::DVec3;
use operandi_core::Tool;
use operandi_core::haul::{Axis, Feel};

/// How a tool's drag off the handles takes the user's drag feel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FeelUse {
    /// Drives two values at once, one per direction (DT-Q19): boost,
    /// slip tolerance and the start hold.
    TwoValues,
    /// Drives one value (or reads one direction): boost and start hold.
    OneValue,
    /// Moves something with the pointer in the view (Edge Extend, Vertex
    /// Tear: DT-17 "both follow the pointer 1:1"): left as it is, since a
    /// boost or a hold would pull the geometry off the pointer.
    FollowsPointer,
}

/// Which `FeelUse` a tool's drag off the handles has. Every tool not
/// named here is `OneValue`, so a new tool gets the feel by default.
pub(crate) fn feel_use(tool: Tool) -> FeelUse {
    match tool {
        Tool::Bevel | Tool::EdgeBevel | Tool::EdgeExtrude | Tool::VertexExtrude => {
            FeelUse::TwoValues
        }
        Tool::EdgeExtend | Tool::VertexTear => FeelUse::FollowsPointer,
        _ => FeelUse::OneValue,
    }
}

/// `d` (screen travel from the press, y down) through `feel` for
/// `tool`, or `None` while no direction is picked yet (nothing moves).
/// `main` is the press's main direction as the per-press `haul_axis`
/// stores it (`DVec3::X` sideways, `DVec3::Y` up/down).
pub(crate) fn shape_with(
    tool: Tool,
    d: Vec2,
    main: &mut Option<DVec3>,
    feel: &Feel,
) -> Option<Vec2> {
    shape_for(feel_use(tool), d, main, feel)
}

/// `shape_with` for a drag whose `FeelUse` is known (numeric drags).
pub(crate) fn shape_for(
    feel_use: FeelUse,
    d: Vec2,
    main: &mut Option<DVec3>,
    feel: &Feel,
) -> Option<Vec2> {
    let two_values = match feel_use {
        FeelUse::FollowsPointer => return Some(d),
        FeelUse::TwoValues => true,
        FeelUse::OneValue => false,
    };
    let mut axis = main.map(|m| {
        if m == DVec3::X {
            Axis::Sideways
        } else {
            Axis::Up
        }
    });
    let out = feel.travel([d.x, d.y], two_values, &mut axis);
    *main = axis.map(|a| match a {
        Axis::Sideways => DVec3::X,
        Axis::Up => DVec3::Y,
    });
    out.map(|[x, y]| Vec2::new(x, y))
}

impl crate::Operandi {
    /// The user's drag feel (Preferences > Tool Handles > Tool Drags).
    pub(crate) fn drag_feel(&self) -> Feel {
        let h = &self.handle_preferences;
        Feel {
            vertical_gain: h.vertical_drag_gain,
            slip_px: h.drag_slip_px,
            slip_deg: h.drag_slip_deg,
        }
    }

    /// The press's drag off the handles (or a numeric drag), through the
    /// user's drag feel; `None` while no direction is picked yet. Reuses
    /// the per-press `haul_axis` for the main direction: these drags
    /// never take a Ctrl axis lock.
    pub(super) fn shaped_off_handle_travel(&mut self, tool: Tool, d: Vec2) -> Option<Vec2> {
        let feel = self.drag_feel();
        shape_with(tool, d, &mut self.haul_axis, &feel)
    }

    /// A one-value numeric drag (Spike, Bridge segments, Polygon
    /// Reduction) through the user's drag feel.
    pub(super) fn shaped_numeric_travel(&mut self, d: Vec2) -> Option<Vec2> {
        let feel = self.drag_feel();
        shape_for(FeelUse::OneValue, d, &mut self.haul_axis, &feel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    const FEEL: Feel = Feel {
        vertical_gain: 1.5,
        slip_px: 12.,
        slip_deg: 20.,
    };

    #[test]
    fn two_value_tools_take_the_slip_and_remember_the_direction() {
        let mut main = None;
        let d = shape_with(Tool::EdgeBevel, vec2(400., -100.), &mut main, &FEEL);
        assert_eq!(d, Some(vec2(400., 0.)));
        assert_eq!(main, Some(DVec3::X));
    }

    #[test]
    fn one_value_tools_boost_without_slip() {
        let mut main = None;
        let d = shape_with(Tool::Push, vec2(6., -10.), &mut main, &FEEL);
        assert_eq!(d, Some(vec2(6., -15.)));
    }

    #[test]
    fn pointer_following_tools_are_untouched() {
        let mut main = None;
        let d = shape_with(Tool::EdgeExtend, vec2(2., -3.), &mut main, &FEEL);
        assert_eq!(d, Some(vec2(2., -3.)));
    }

    #[test]
    fn nothing_moves_inside_the_click_zone() {
        let mut main = None;
        assert_eq!(
            shape_with(Tool::Bevel, vec2(2., -3.), &mut main, &FEEL),
            None
        );
        assert_eq!(
            shape_for(FeelUse::OneValue, vec2(3., 0.), &mut main, &FEEL),
            None
        );
    }

    /// The guard (Jason 2026-12-14: one feel for every haul, no
    /// whack-a-mole): every viewport path that turns pointer travel into
    /// numbers goes through `Feel`. Hauls and Channel Haul can't skip it
    /// (`Tracker::update` takes a `Feel`); these source checks cover the
    /// drags that read the raw pointer.
    #[test]
    fn every_numeric_drag_path_goes_through_the_drag_feel() {
        let body = |source: &str, f: &str| -> String {
            let start = source
                .find(&format!("fn {f}("))
                .unwrap_or_else(|| panic!("{f} not found"));
            source[start..]
                .split("\n    }\n")
                .next()
                .unwrap()
                .to_string()
        };
        let handle_drag = include_str!("handle_drag.rs");
        let numeric = include_str!("numeric_drag.rs");
        let haul = include_str!("../view/haul_view.rs");
        let channel = include_str!("../anim/channel_haul_view.rs");
        for (name, text, f, needle) in [
            (
                "handle_drag.rs",
                handle_drag,
                "update_off_handle",
                "shaped_off_handle_travel(",
            ),
            (
                "numeric_drag.rs",
                numeric,
                "numeric_drag",
                "shaped_numeric_travel(",
            ),
            ("haul_view.rs", haul, "haul_move", "drag_feel()"),
            (
                "channel_haul_view.rs",
                channel,
                "channel_haul_motion_view",
                "drag_feel()",
            ),
        ] {
            assert!(
                body(text, f).contains(needle),
                "{name} {f} must take its travel through the drag feel ({needle})"
            );
        }
    }
}
