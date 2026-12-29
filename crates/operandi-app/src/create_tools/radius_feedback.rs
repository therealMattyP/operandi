//! The shaded circle shown while a radius is dragged out (GitHub #42).
//!
//! Drawing a Sphere, Cylinder, Cone, Ellipsoid, Torus or Capsule on the
//! construction plane drags out its radii from the press. The mesh preview
//! alone gave no sign of that, so while the drag lasts the footprint it
//! sets is drawn on the plane as a shaded circle (an ellipse when the two
//! in-plane radii differ) in the colour of a dragged handle
//! (Preferences > Colors, viewport "Active"). Provisional: the colour and
//! opacity are Operandi's own choice; no spec covers this overlay.
use crate::*;

/// Points around the drawn outline.
const SEGMENTS: usize = 64;
/// Fill opacity (0-255) of the shaded inside.
const FILL_ALPHA: u8 = 48;

/// The footprint a radius drag sets, in the shapes' axes
/// (`shape_plane.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RadiusFeedback {
    /// The press point the drag started from (ties it to its gesture).
    pub anchor: DVec3,
    /// The footprint's centre on the construction plane.
    pub center: DVec3,
    /// Half-extents along X, Y and Z; zero along the plane's normal.
    pub radius: DVec3,
}

impl RadiusFeedback {
    /// A round footprint of `radius` around the press.
    pub(crate) fn round(anchor: DVec3, radius: f64, normal: usize) -> Self {
        let mut r = DVec3::splat(radius);
        r[normal] = 0.;
        Self {
            anchor,
            center: anchor,
            radius: r,
        }
    }

    /// The outline's points, on the plane whose normal is the axis
    /// with zero radius.
    pub(crate) fn outline(&self) -> Vec<DVec3> {
        let normal = (0..3)
            .min_by(|&a, &b| self.radius[a].total_cmp(&self.radius[b]))
            .unwrap_or(1);
        let (u, v) = ((normal + 1) % 3, (normal + 2) % 3);
        (0..SEGMENTS)
            .map(|i| {
                let t = i as f64 / SEGMENTS as f64 * std::f64::consts::TAU;
                let mut p = self.center;
                p[u] += self.radius[u] * t.cos();
                p[v] += self.radius[v] * t.sin();
                p
            })
            .collect()
    }
}

impl Operandi {
    /// Records the footprint the radius drag now sets (each draw gesture
    /// calls this on every move).
    pub(crate) fn note_radius_drag(&mut self, feedback: RadiusFeedback) {
        self.radius_feedback = Some(feedback);
    }

    /// The footprint to show: only while a radius-drawing gesture runs, and
    /// only the one that gesture recorded.
    pub(crate) fn radius_drag_shown(&self) -> Option<RadiusFeedback> {
        let anchor = match &self.navigation.as_ref()?.kind {
            input::GestureKind::Primitive(crate::primitive_input::Gesture::RadialDraw(
                _,
                _,
                anchor,
            )) => *anchor,
            input::GestureKind::SolidDraw { anchor, .. } => *anchor,
            input::GestureKind::Numeric(input::NumericDrag::Shape { anchor, .. }) => *anchor,
            _ => return None,
        };
        self.radius_feedback.filter(|f| f.anchor == anchor)
    }

    /// Paints the shaded footprint of a radius drag, if one runs.
    pub(crate) fn draw_radius_feedback(&self, painter: &egui::Painter, r: Rect) {
        let Some(feedback) = self.radius_drag_shown() else {
            return;
        };
        let Some(points) = feedback
            .outline()
            .into_iter()
            .map(|p| self.project_shape(p, r))
            .collect::<Option<Vec<Pos2>>>()
        else {
            return;
        };
        let colour = crate::theme::viewport::handle_active();
        let fill = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), FILL_ALPHA);
        // The projected ellipse is convex, so one convex fill covers it.
        painter.add(egui::Shape::convex_polygon(
            points,
            fill,
            egui::Stroke::new(1.5_f32, colour),
        ));
    }
}
