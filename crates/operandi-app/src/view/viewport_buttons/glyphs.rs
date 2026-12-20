//! 3D view header: button slots and the glyphs drawn on them.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Pan,
    Rotate,
    Zoom,
    Maximize,
    Restore,
    Gear,
    Transparency(TransparencyMode),
    Weights,
    Distortion,
    Locators,
    InactiveInvisible,
    SameAsActive,
}

/// One header button's slot at the cursor: the button centred in it.
pub(super) fn header_slot(ui: &mut Ui) -> Rect {
    let (slot, _) = ui.allocate_exact_size(vec2(BUTTON + GAP, BUTTON), Sense::hover());
    Rect::from_center_size(slot.center(), Vec2::splat(BUTTON))
}

/// A corner button: monochrome glyph in the header's icon colour,
/// brighter on hover, the accent colour when lit (maximised, dragging,
/// popover open). The glyphs are drawn shapes, provisional until icons
/// come from the generator (tools/operandi-icons).
/// `enabled` false: greyed (UIC-117), no hover brightening.
pub(super) fn paint_button(
    ui: &Ui,
    rect: Rect,
    glyph: Glyph,
    response: &Response,
    lit: bool,
    enabled: bool,
) {
    let painter = ui.painter();
    let backing = rect.expand(1.);
    let fill = if enabled && response.is_pointer_button_down_on() {
        theme::pressed()
    } else if enabled && response.hovered() {
        theme::hover()
    } else {
        theme::viewport::header_button()
    };
    painter.rect(
        backing,
        3.,
        fill,
        Stroke::new(1_f32, theme::viewport::header_border()),
        StrokeKind::Inside,
    );
    let color = if !enabled {
        theme::disabled_text()
    } else if lit {
        theme::viewport::header_on()
    } else if response.hovered() || response.dragged() {
        theme::text()
    } else {
        theme::viewport::header_text()
    };
    paint_glyph(painter, rect.center(), glyph, color);
}

/// A header glyph centred on `c` in `color` (also the Transparency list's
/// entries).
pub(crate) fn paint_glyph(painter: &Painter, c: Pos2, glyph: Glyph, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    match glyph {
        Glyph::Pan => {
            // Four arrows out from the centre.
            for dir in [vec2(1., 0.), vec2(-1., 0.), vec2(0., 1.), vec2(0., -1.)] {
                let tip = c + dir * 6.;
                let side = vec2(-dir.y, dir.x) * 2.;
                painter.line_segment([c, tip], stroke);
                painter.line_segment([tip, tip - dir * 2. + side], stroke);
                painter.line_segment([tip, tip - dir * 2. - side], stroke);
            }
        }
        Glyph::Rotate => {
            // A clockwise arrow round a ball: orbit the view. Open at the
            // top with the head pointing along the arc, so it can't read
            // as a letter G (the old drawing did). Open head like Pan's.
            let r = 5.6;
            let (t0, t1) = ((-55_f32).to_radians(), 230_f32.to_radians());
            let points: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let t = t0 + (t1 - t0) * i as f32 / 24.;
                    c + vec2(t.cos(), t.sin()) * r
                })
                .collect();
            painter.circle_filled(c, 2., color);
            let end = points[24];
            let dir = (end - points[22]).normalized();
            painter.add(egui::Shape::line(points, stroke));
            let tip = end + dir * 0.4;
            let side = vec2(-dir.y, dir.x) * 2.4;
            painter.line_segment([tip, tip - dir * 2.6 + side], stroke);
            painter.line_segment([tip, tip - dir * 2.6 - side], stroke);
        }
        Glyph::Zoom => {
            // A magnifier.
            let lens = c + vec2(-1.5, -1.5);
            painter.circle_stroke(lens, 4., stroke);
            painter.line_segment([lens + vec2(2.9, 2.9), c + vec2(5.5, 5.5)], stroke);
        }
        Glyph::Gear => {
            // Eight teeth round a ring.
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * 4., c + dir * 6.5], Stroke::new(2.2_f32, color));
            }
            painter.circle_stroke(c, 4., stroke);
            painter.circle_stroke(c, 1.5, stroke);
        }
        Glyph::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(10.)),
                1.,
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([c + vec2(-5., -3.5), c + vec2(5., -3.5)], stroke);
        }
        // XR-1, drawn shapes (provisional like the others): a ball seen
        // three ways. Normal: solid. Ghost: a faint fill you can half see
        // through. X-Ray: an empty outline with a small cube inside.
        Glyph::Transparency(TransparencyMode::Normal) => {
            painter.circle_filled(c, 5.5, color);
        }
        // Ghost and X-Ray's rings sit inside Normal's 5.5 disc, so all
        // three are the same size (Jason, 2026-11-16).
        Glyph::Transparency(TransparencyMode::Ghost) => {
            let ring = 5.5 - stroke.width / 2.;
            painter.circle_filled(c, ring, color.gamma_multiply(0.35));
            painter.circle_stroke(c, ring, stroke);
            painter.circle_filled(c + vec2(-2., -2.), 1.2, color);
        }
        Glyph::Transparency(TransparencyMode::XRay) => {
            painter.circle_stroke(c, 5.5 - stroke.width / 2., stroke);
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(4.)), 0.5, color);
        }
        // HT-5 Weightmaps: a small square with a soft gradient from its
        // top left to its bottom right.
        Glyph::Weights => {
            let r = Rect::from_center_size(c, Vec2::splat(10.));
            let mut mesh = egui::Mesh::default();
            let faint = color.gamma_multiply(0.15);
            for (p, col) in [
                (r.left_top(), color),
                (r.right_top(), color.gamma_multiply(0.55)),
                (r.right_bottom(), faint),
                (r.left_bottom(), color.gamma_multiply(0.55)),
            ] {
                mesh.colored_vertex(p, col);
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(mesh);
            painter.rect_stroke(r, 1., stroke, StrokeKind::Middle);
        }
        // HT-6 UV Distortion: three short wavy vertical strokes.
        Glyph::Distortion => {
            for dx in [-3.5, 0., 3.5] {
                let points: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let t = i as f32 / 8.;
                        c + vec2(dx + 1.2 * (t * std::f32::consts::TAU).sin(), -5. + 10. * t)
                    })
                    .collect();
                painter.add(egui::Shape::line(points, stroke));
            }
        }
        // HT-3, drawn shapes like the others. Locators: a small axis
        // tripod, three short strokes from one point.
        Glyph::Locators => {
            let o = c + vec2(0., 1.);
            painter.line_segment([o, o + vec2(0., -6.5)], stroke);
            painter.line_segment([o, o + vec2(-5.5, 3.5)], stroke);
            painter.line_segment([o, o + vec2(5.5, 3.5)], stroke);
        }
        // Make Inactive Invisible: one dashed-outline box.
        Glyph::InactiveInvisible => {
            let r = Rect::from_center_size(c, Vec2::splat(10.));
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            painter.extend(egui::Shape::dashed_line(&corners, stroke, 2., 1.6));
        }
        // Make Inactive Same As Active: two solid boxes side by side.
        Glyph::SameAsActive => {
            for dx in [-3.2, 3.2] {
                painter.rect_filled(
                    Rect::from_center_size(c + vec2(dx, 0.), vec2(5., 8.)),
                    0.8,
                    color,
                );
            }
        }
        Glyph::Restore => {
            let back = Rect::from_min_size(c + vec2(-3., -6.), Vec2::splat(8.));
            let front = Rect::from_min_size(c + vec2(-6., -2.), Vec2::splat(8.));
            painter.line_segment([back.left_top(), back.right_top()], stroke);
            painter.line_segment([back.right_top(), back.right_bottom()], stroke);
            painter.rect_stroke(front, 1., stroke, StrokeKind::Middle);
        }
    }
}
