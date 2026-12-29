//! The Pen tool's draft drawn over a 3D view: its points and path, and a
//! preview of the polygons, wall or quad strip Drop will build. Was a
//! section of `view_ui` (untangle batch 7).
use super::*;

impl Operandi {
    /// The Pen draft, if one is open and every point of it is in view.
    pub(super) fn draw_pen_draft(&self, painter: &Painter, r: Rect) {
        let project = |p| self.camera.project(p, r).map(|p| p.0);
        if let Some(draft) = &self.editor.session.pen_draft {
            let projected: Vec<_> = draft.points().iter().filter_map(|&p| project(p)).collect();
            if projected.len() == draft.points().len() {
                let output = draft.options().output;
                let wall = draft.options().wall != WallMode::Off;
                let strip = draft.options().strip();
                if strip {
                    // Make Quads previews the strip Drop will build: its
                    // polygons filled and outlined; no path line.
                    for polygon in operandi_core::pen_strip(draft.points(), false) {
                        let ring: Vec<_> = polygon.iter().map(|&i| projected[i as usize]).collect();
                        for k in 1..ring.len() - 1 {
                            painter.add(Shape::convex_polygon(
                                vec![ring[0], ring[k], ring[k + 1]],
                                Color32::from_rgba_unmultiplied(225, 164, 54, 55),
                                Stroke::NONE,
                            ));
                        }
                        let mut closed = ring.clone();
                        closed.push(ring[0]);
                        painter.add(Shape::line(
                            closed,
                            Stroke::new(1.5_f32, palette::selection()),
                        ));
                    }
                    if let [a, b] = projected[..] {
                        // The starting edge before the first quad.
                        painter.line_segment([a, b], Stroke::new(1.5_f32, palette::selection()));
                    }
                } else if wall {
                    // Pen walls preview the strip Drop will build.
                    let (points, quads) = operandi_core::pen_wall(draft.points(), &draft.options())
                        .unwrap_or_default();
                    let screen: Vec<_> = points.iter().filter_map(|&p| project(p)).collect();
                    if screen.len() == points.len() {
                        for q in quads {
                            let quad: Vec<_> = q.iter().map(|&i| screen[i as usize]).collect();
                            for k in 1..quad.len() - 1 {
                                painter.add(Shape::convex_polygon(
                                    vec![quad[0], quad[k], quad[k + 1]],
                                    Color32::from_rgba_unmultiplied(225, 164, 54, 55),
                                    Stroke::NONE,
                                ));
                            }
                            let mut ring = quad.clone();
                            ring.push(quad[0]);
                            painter
                                .add(Shape::line(ring, Stroke::new(1_f32, palette::selection())));
                        }
                    }
                }
                if output.surface() && !wall && !strip && draft.points().len() >= 3 {
                    let mesh = operandi_core::Mesh {
                        vertices: draft.points().to_vec(),
                        faces: (vec![Face {
                            vertices: (0..draft.points().len() as u32).collect(),
                            uv: None,
                            material: Default::default(),
                            smooth: false,
                            part: None,
                            material_label: None,
                        }])
                        .into(),
                        ..Default::default()
                    };
                    if let Ok(tris) = mesh.surface_triangles(0) {
                        for [a, b, c] in tris {
                            painter.add(Shape::convex_polygon(
                                vec![projected[a], projected[b], projected[c]],
                                Color32::from_rgba_unmultiplied(225, 164, 54, 55),
                                Stroke::NONE,
                            ));
                        }
                    }
                }
                // Vertices draws points only; an open Polyline leaves
                // its ends apart.
                if output != PenType::Vertices && !strip {
                    for pair in projected.windows(2) {
                        painter.line_segment(
                            [pair[0], pair[1]],
                            Stroke::new(1.5_f32, palette::selection()),
                        );
                    }
                }
                let closed = match output {
                    PenType::Vertices => false,
                    PenType::Polyline | PenType::BSpline => draft.options().close,
                    _ => !wall && !strip,
                };
                if closed && projected.len() >= 3 {
                    painter.line_segment(
                        [*projected.last().unwrap(), projected[0]],
                        Stroke::new(1.5_f32, palette::selection()),
                    );
                }
                for point in projected {
                    painter.circle_filled(point, 4., palette::selection());
                }
            }
        }
    }
}
