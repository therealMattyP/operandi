//! Pan and zoom: one `CanvasView` per canvas (per page for the Schematic,
//! for the session, SC-68), owned by the level, and the page-to-screen
//! transform it gives in a panel.
use super::style::{FitMargin, FitStyle, PanAnchor, ZoomLimits};
use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// Pan (points) and zoom of one canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CanvasView {
    pub pan: Vec2,
    pub zoom: f32,
    /// Has the view been framed yet? A level that fits on first show
    /// (the Node View) fits while this is false.
    pub fitted: bool,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.,
            fitted: false,
        }
    }
}

/// Page to screen for one frame: `screen = origin + pan + page * zoom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transform {
    pub origin: Vec2,
    pub pan: Vec2,
    pub zoom: f32,
}

impl Transform {
    /// This transform with a whole-point offset, for drawing: while the
    /// page scrolls every shape then moves in whole pixels together. egui
    /// snaps boxes and text to pixels but not the icons, dots and wires on
    /// them, and with a fractional offset those slid against each other by
    /// up to half a pixel, a shimmer (Sylvain's QA, 2026-12-21).
    pub(crate) fn snapped(self) -> Self {
        Self {
            origin: self.origin.round(),
            pan: self.pan.round(),
            zoom: self.zoom,
        }
    }

    pub(crate) fn to_screen(self, page: Pos2) -> Pos2 {
        (self.origin + self.pan + page.to_vec2() * self.zoom).to_pos2()
    }

    pub(crate) fn to_page(self, screen: Pos2) -> Pos2 {
        ((screen.to_vec2() - self.origin - self.pan) / self.zoom).to_pos2()
    }

    pub(crate) fn rect_to_screen(self, page: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(page.min), self.to_screen(page.max))
    }
}

/// Where the page's origin sits before panning, for a panel at `panel`.
fn origin(panel: Rect, anchor: PanAnchor) -> Vec2 {
    match anchor {
        PanAnchor::Panel { inset } => panel.min.to_vec2() + vec2(inset[0], inset[1]),
        PanAnchor::Screen => Vec2::ZERO,
    }
}

impl CanvasView {
    pub(crate) fn transform(&self, panel: Rect, anchor: PanAnchor) -> Transform {
        Transform {
            origin: origin(panel, anchor),
            pan: self.pan,
            zoom: self.zoom,
        }
    }

    /// Zooms by `factor` about the screen point `at`, which keeps showing
    /// the same page point (SC-65). The zoom stays inside `limits`.
    pub(crate) fn zoom_about(
        &mut self,
        panel: Rect,
        anchor: PanAnchor,
        at: Pos2,
        factor: f32,
        limits: ZoomLimits,
    ) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let page = self.transform(panel, anchor).to_page(at);
        let zoom = limits.clamp(self.zoom * factor);
        self.pan = at.to_vec2() - origin(panel, anchor) - page.to_vec2() * zoom;
        self.zoom = zoom;
    }

    /// Frames `bounds` (page units) in the panel (SC-66) and marks the
    /// view fitted. Returns false, leaving the view as it was, when there
    /// is nothing sensible to frame: no bounds, non-finite numbers, or
    /// (for `ShrinkPanel`) bounds with no area, or a pan too large
    /// to hold.
    pub(crate) fn fit(
        &mut self,
        panel: Rect,
        anchor: PanAnchor,
        bounds: Rect,
        style: FitStyle,
    ) -> bool {
        let finite = |r: Rect| r.min.is_finite() && r.max.is_finite();
        if !finite(panel) || !finite(bounds) || bounds.is_negative() {
            return false;
        }
        let (room, span) = match style.margin {
            FitMargin::ShrinkPanel(margin) => {
                if !bounds.is_positive() {
                    return false;
                }
                (panel.shrink(margin).size(), bounds.size())
            }
            FitMargin::PadBounds(pad) => (
                panel.size(),
                bounds.size().max(vec2(1., 1.)) + vec2(pad, pad),
            ),
        };
        let zoom = (room.x / span.x).min(room.y / span.y);
        if !zoom.is_finite() {
            return false;
        }
        let zoom = style.zoom.clamp(zoom);
        // Bounds near the float limit can have finite corners but a centre
        // or pan that overflows; such a view couldn't be pointed at.
        let centre = bounds.center();
        let pan = panel.center().to_vec2() - origin(panel, anchor) - centre.to_vec2() * zoom;
        if !(pan.x.is_finite() && pan.y.is_finite()) {
            return false;
        }
        self.pan = pan;
        self.zoom = zoom;
        self.fitted = true;
        true
    }
}
