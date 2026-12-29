//! What the Create panel's measuring and aligning tools draw over a view
//! (create_utility.rs holds their settings and presses).
use crate::create_utility::{GRAB, Protractor, Ruler, UtilityDrag, label_in_units};
use crate::*;

impl Operandi {
    /// The Ruler: its line, end handles, ticks and length.
    pub(super) fn draw_ruler(&self, painter: &egui::Painter, r: Rect, ruler: Ruler) {
        let accent = theme::chrome::active();
        let text = theme::viewport::label();
        let font = FontId::proportional(12.);
        let project = |p: DVec3| self.camera.project(p, r).map(|(q, _)| q);
        let line = |a: DVec3, b: DVec3, width: f32| {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                painter.line_segment([a, b], Stroke::new(width, accent));
            }
        };
        line(ruler.start, ruler.end, 2.);
        let d = ruler.end - ruler.start;
        let length = label_in_units(d.length());
        if let Some(q) = project(ruler.end) {
            painter.text(
                q + vec2(10., -10.),
                Align2::LEFT_BOTTOM,
                length,
                font.clone(),
                text,
            );
        }
        for p in [ruler.start, ruler.end] {
            if let Some(q) = project(p) {
                painter.circle_stroke(q, 5., Stroke::new(1.5f32, accent));
            }
        }
        // Ticks: ten along the ruler, across it on screen.
        if let (Some(a), Some(b)) = (project(ruler.start), project(ruler.end)) {
            let along = b - a;
            if along.length() > 1. {
                let across = vec2(-along.y, along.x).normalized() * 4.;
                for k in 1..10 {
                    let p = a + along * (k as f32 / 10.);
                    let s = if k == 5 { 1.8 } else { 1. };
                    painter
                        .line_segment([p - across * s, p + across * s], Stroke::new(1f32, accent));
                }
            }
        }
    }

    /// The Protractor: its dial, arms, handles and angle.
    pub(super) fn draw_protractor(&self, painter: &egui::Painter, r: Rect, p: Protractor) {
        let accent = theme::chrome::active();
        let text = theme::viewport::label();
        let font = FontId::proportional(12.);
        let project = |p: DVec3| self.camera.project(p, r).map(|(q, _)| q);
        let line = |a: DVec3, b: DVec3, width: f32| {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                painter.line_segment([a, b], Stroke::new(width, accent));
            }
        };
        let n = p.normal();
        let radius = (p.start - p.center)
            .length()
            .max((p.end - p.center).length())
            .max(1e-6);
        let u = (p.start - p.center - n * (p.start - p.center).dot(n)).normalize_or(DVec3::X);
        let v = n.cross(u);
        // Dial, counter-clockwise seen from +axis, labels every 45°.
        let at = |deg: f64, scale: f64| {
            let a = deg.to_radians();
            p.center + (u * a.cos() - v * a.sin()) * radius * scale
        };
        let mut prev = at(0., 1.);
        for k in 1..=72 {
            let next = at(k as f64 * 5., 1.);
            if let (Some(a), Some(b)) = (project(prev), project(next)) {
                painter.line_segment([a, b], Stroke::new(1f32, accent.gamma_multiply(0.6)));
            }
            prev = next;
        }
        for k in 0..8 {
            let deg = k as f64 * 45.;
            line(at(deg, 0.92), at(deg, 1.), 1.);
            if let Some(q) = project(at(deg, 1.1)) {
                painter.text(
                    q,
                    Align2::CENTER_CENTER,
                    format!("{deg:.0}"),
                    FontId::proportional(10.),
                    text,
                );
            }
        }
        line(p.center, p.start, 2.);
        line(p.center, p.end, 2.);
        for q in [p.center, p.start, p.end] {
            if let Some(q) = project(q) {
                painter.circle_stroke(q, 5., Stroke::new(1.5f32, accent));
            }
        }
        if let Some(q) = project(p.center) {
            painter.text(
                q + vec2(10., -10.),
                Align2::LEFT_BOTTOM,
                format!("{:.2}°", p.angle()),
                font,
                text,
            );
        }
    }

    /// Dimensions, while it is on (DMN-02): one line along each axis of the
    /// selection's box, meeting at a corner, with its size. An axis the
    /// selection is flat along has neither.
    pub(super) fn draw_dimensions(&self, painter: &egui::Painter, r: Rect) {
        /// Below this, in metres, the selection counts as flat.
        const FLAT: f64 = 1e-9;
        let Some((size, centre, axes)) = self.dimension_box() else {
            return;
        };
        let project = |p: DVec3| self.camera.project(p, r).map(|(q, _)| q);
        let half = [0, 1, 2].map(|k| axes[k] * size[k] / 2.);
        let corner =
            |sx: f64, sy: f64, sz: f64| centre + half[0] * sx + half[1] * sy + half[2] * sz;
        for (axis, value, from, to) in [
            ("X", size.x, corner(-1., -1., 1.), corner(1., -1., 1.)),
            ("Y", size.y, corner(1., -1., 1.), corner(1., 1., 1.)),
            ("Z", size.z, corner(1., -1., -1.), corner(1., -1., 1.)),
        ] {
            if value <= FLAT {
                continue;
            }
            if let (Some(a), Some(b)) = (project(from), project(to)) {
                painter.line_segment([a, b], Stroke::new(1f32, theme::viewport::guide()));
            }
            if let Some(q) = project((from + to) / 2.) {
                painter.text(
                    q,
                    Align2::CENTER_CENTER,
                    format!("{axis} {}", label_in_units(value)),
                    FontId::proportional(12.),
                    theme::viewport::handle(),
                );
            }
        }
    }

    /// Quick Align's arrows while a press on a target is held.
    pub(super) fn draw_quick_align(&self, painter: &egui::Painter, r: Rect) {
        let accent = theme::chrome::active();
        if let Some(g) = &self.navigation
            && let input::GestureKind::Utility(UtilityDrag::QuickAlign {
                target,
                normal,
                orientation,
                ..
            }) = g.kind
        {
            let hover = g.last;
            for (id, base, tip) in self.quick_align_arrows(target, normal, orientation, r) {
                let colour = match id {
                    0 => Color32::from_rgb(220, 70, 70),
                    1 => Color32::from_rgb(90, 200, 90),
                    2 => Color32::from_rgb(80, 130, 230),
                    _ => accent,
                };
                let hot = input::segment_distance(hover, base, tip) <= GRAB * 1.5
                    && base.distance(hover) > GRAB;
                let width = if hot { 4f32 } else { 2. };
                painter.arrow(base, tip - base, Stroke::new(width, colour));
            }
        }
    }
}
