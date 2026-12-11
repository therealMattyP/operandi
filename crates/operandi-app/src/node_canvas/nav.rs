//! How a canvas navigates. The level passes its navigation in, so the
//! canvas doesn't depend on the input preferences: the Schematic's follows
//! the user's navigation preset, as the flat 3D views do (SC-65); the Node
//! View's is `SimpleNav`. One way for the single window is question Q2 in
//! docs/ONE_SCHEMATIC_HANDOFF.md.
use eframe::egui::{Modifiers, PointerButton, Vec2};

/// What a navigation drag does on a flat page. (A 3D view's orbit and look
/// map to `Pan` here, since a page can't turn.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavKind {
    Pan,
    PanVertical,
    /// Drag zoom about where the drag started.
    Zoom,
    /// Drag a rectangle that then fills the view (NAV-07).
    BoxZoom,
    /// Takes the drag and does nothing with it, so it neither moves a box
    /// nor pans (the rig Schematic's Roll binding; step 4, G2).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the rig Schematic uses it from step 4")
    )]
    Claim,
}

pub(crate) trait CanvasNav {
    /// The navigation a drag with this button and these modifiers starts,
    /// or `None` to leave the drag to the canvas (wiring, moving, panning
    /// on empty space).
    fn drag_kind(&self, button: PointerButton, mods: Modifiers) -> Option<NavKind>;

    /// The zoom multiplier for one frame's wheel scroll (points) and pinch
    /// (a ratio; 1 is none). 1 means no zoom.
    fn wheel_factor(&self, scroll_y: f32, pinch: f32) -> f32;

    /// The zoom multiplier for one frame of a `NavKind::Zoom` drag.
    fn drag_zoom_factor(&self, delta: Vec2) -> f32;
}

/// The Node View's navigation today: no navigation drags (dragging empty
/// space pans, which is the canvas's own fallback), and an exponential
/// wheel zoom.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SimpleNav;

/// Zoom per point of wheel scroll: `exp(scroll * rate)`. The Node View
/// board's and graph's value (`update_board_view`, `update_graph_view`).
const WHEEL_ZOOM_RATE: f32 = 0.002;

impl CanvasNav for SimpleNav {
    fn drag_kind(&self, _button: PointerButton, _mods: Modifiers) -> Option<NavKind> {
        None
    }

    fn wheel_factor(&self, scroll_y: f32, pinch: f32) -> f32 {
        pinch * (scroll_y * WHEEL_ZOOM_RATE).exp()
    }

    fn drag_zoom_factor(&self, _delta: Vec2) -> f32 {
        1.
    }
}
