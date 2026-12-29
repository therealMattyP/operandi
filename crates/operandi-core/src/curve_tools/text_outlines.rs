//! Text Output Type Bezier (leftovers-parity LO-04): every glyph contour
//! becomes one closed Bezier curve in the same mesh, instead of filled
//! polygons. "ab c" gives five curves: a and b an outside and an inside
//! each, c one; spaces give nothing.
//!
//! The font's own pieces are kept as exact cubic spans: a straight piece
//! gets handles at a third and two thirds of its length, a quadratic piece
//! is raised to the cubic with the same shape, and a cubic piece is copied.
//! Provisional: the reference's exact curve points aren't measured (the
//! spec measured the curve count only).
use crate::curves::{CurveKind, bezier_points};
use crate::text::{TextParameters, for_each_glyph};
use crate::{Face, Mesh, PolygonRepresentation, Result};
use glam::{DVec2, DVec3};

/// Two outline points closer than this (squared, in metres²) are the same
/// point: a contour's closing copy of its start, or a zero-length piece.
const SAME_POINT_SQUARED: f64 = 1e-18;

/// One closed contour: its cubic spans, each from the previous span's end.
#[derive(Default)]
struct Contour {
    start: DVec2,
    /// (out handle of the span's start, in handle of its end, its end).
    spans: Vec<[DVec2; 3]>,
}

#[derive(Default)]
struct Builder {
    contours: Vec<Contour>,
    current: Option<Contour>,
    offset: DVec2,
    scale: f64,
}
impl Builder {
    fn at(&self, x: f32, y: f32) -> DVec2 {
        self.offset + DVec2::new(f64::from(x), f64::from(y)) * self.scale
    }
    fn last(&self) -> DVec2 {
        self.current
            .as_ref()
            .map(|c| c.spans.last().map_or(c.start, |s| s[2]))
            .unwrap_or(self.offset)
    }
    fn push(&mut self, span: [DVec2; 3]) {
        let from = self.last();
        if span[2].distance_squared(from) < SAME_POINT_SQUARED
            && span[0].distance_squared(from) < SAME_POINT_SQUARED
            && span[1].distance_squared(from) < SAME_POINT_SQUARED
        {
            return;
        }
        if let Some(c) = &mut self.current {
            c.spans.push(span);
        }
    }
}
impl ttf_parser::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.current = Some(Contour {
            start: self.at(x, y),
            spans: Vec::new(),
        });
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (a, b) = (self.last(), self.at(x, y));
        self.push([a + (b - a) / 3., a + (b - a) * 2. / 3., b]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // Degree elevation: the cubic with the same shape.
        let (a, c, b) = (self.last(), self.at(x1, y1), self.at(x, y));
        self.push([a + (c - a) * 2. / 3., b + (c - b) * 2. / 3., b]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let span = [self.at(x1, y1), self.at(x2, y2), self.at(x, y)];
        self.push(span);
    }
    fn close(&mut self) {
        let Some(mut c) = self.current.take() else {
            return;
        };
        // A contour whose last piece doesn't come back to the start is
        // closed with a straight piece, so the last span always ends there.
        let end = c.spans.last().map_or(c.start, |s| s[2]);
        if end.distance_squared(c.start) >= SAME_POINT_SQUARED {
            c.spans.push([
                end + (c.start - end) / 3.,
                end + (c.start - end) * 2. / 3.,
                c.start,
            ]);
        }
        // Two spans at least: one span back to its own start is no outline.
        if c.spans.len() >= 2 {
            self.contours.push(c);
        }
    }
}

/// A contour as Bezier anchors (in handle, anchor, out handle), in 2D.
/// The last span ends back at the start, so its in handle is the start's.
fn anchors(c: &Contour) -> Vec<[DVec2; 3]> {
    let n = c.spans.len();
    let mut out = Vec::with_capacity(n);
    // Anchor k is where span k − 1 ends (anchor 0 is the start, where the
    // closing span ends).
    for k in 0..n {
        let point = if k == 0 { c.start } else { c.spans[k - 1][2] };
        let inn = c.spans[(k + n - 1) % n][1];
        let out_handle = c.spans[k][0];
        out.push([inn, point, out_handle]);
    }
    out
}

/// The text's glyph outlines as closed Bezier curves, in the frame given by
/// Axis, Position and Flip (Flip runs each curve the other way round).
pub(crate) fn outline_curves(p: &TextParameters) -> Result<Mesh> {
    let mut contours = Vec::new();
    for_each_glyph(p, |face, g, offset, scale| {
        let mut b = Builder {
            offset,
            scale,
            ..Default::default()
        };
        if face.outline_glyph(g, &mut b).is_some() {
            ttf_parser::OutlineBuilder::close(&mut b);
            contours.append(&mut b.contours);
        }
    })?;
    let (along, up) = p.frame();
    let to_3d = |q: DVec2| p.position + along * q.x + up * q.y;
    let mut mesh = Mesh::default();
    for c in &contours {
        let mut a: Vec<[DVec3; 3]> = anchors(c).iter().map(|k| k.map(to_3d)).collect();
        if p.flip {
            a.reverse();
            for k in &mut a {
                k.swap(0, 2);
            }
        }
        let points = bezier_points(&a, true);
        let start = mesh.vertices.len() as u32;
        mesh.vertices.extend(points);
        mesh.faces.push(Face {
            vertices: (start..mesh.vertices.len() as u32).collect(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        mesh.attributes
            .representations
            .push(PolygonRepresentation::Polyline {
                closed: true,
                curve: CurveKind::Bezier,
            });
    }
    mesh.validate()?;
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{TextOutput, text_geometry};

    fn text(s: &str, output: TextOutput) -> TextParameters {
        TextParameters {
            text: s.into(),
            output,
            ..Default::default()
        }
    }

    #[test]
    fn bezier_output_is_one_closed_curve_per_contour() {
        // LO-04: "ab c" gives 5 curves (a and b two contours each, c one).
        let m = text_geometry(&text("ab c", TextOutput::Bezier)).unwrap();
        assert_eq!(m.faces.len(), 5);
        for (f, kind) in m.attributes.representations.iter().enumerate() {
            assert_eq!(
                *kind,
                PolygonRepresentation::Polyline {
                    closed: true,
                    curve: CurveKind::Bezier
                },
                "curve {f}"
            );
            // Closed Bezier storage: three points per anchor.
            assert_eq!(m.faces[f].vertices.len() % 3, 0, "curve {f}");
        }
        assert!(m.uv_maps.is_empty());
    }

    #[test]
    fn the_curves_trace_the_polygon_outline() {
        // The outline curves cover the same extent as the filled letters.
        let extent = |m: &Mesh, curves: bool| {
            let points: Vec<DVec3> = if curves {
                (0..m.faces.len())
                    .flat_map(|f| {
                        let pts: Vec<DVec3> = m.faces[f]
                            .vertices
                            .iter()
                            .map(|&v| m.vertices[v as usize])
                            .collect();
                        crate::curves::sample(&pts, CurveKind::Bezier, true, 16)
                    })
                    .collect()
            } else {
                m.vertices.clone()
            };
            points.iter().fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), p| (lo.min(*p), hi.max(*p)),
            )
        };
        let polygons = text_geometry(&text("OS", TextOutput::Polygon)).unwrap();
        let curves = text_geometry(&text("OS", TextOutput::Bezier)).unwrap();
        let (a, b) = (extent(&polygons, false), extent(&curves, true));
        // The polygons flatten curves into a few steps, so they sit a
        // little inside the true outline.
        assert!(
            a.0.distance(b.0) < 0.01 && a.1.distance(b.1) < 0.01,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn flip_runs_each_curve_the_other_way() {
        let plain = text_geometry(&text("L", TextOutput::Bezier)).unwrap();
        let flipped = text_geometry(&TextParameters {
            flip: true,
            ..text("L", TextOutput::Bezier)
        })
        .unwrap();
        assert_eq!(plain.faces.len(), flipped.faces.len());
        let area = |m: &Mesh| {
            let v: Vec<DVec2> = m.faces[0]
                .vertices
                .iter()
                .map(|&k| m.vertices[k as usize].truncate())
                .collect();
            (0..v.len())
                .map(|i| v[i].perp_dot(v[(i + 1) % v.len()]))
                .sum::<f64>()
        };
        assert!(area(&plain) * area(&flipped) < 0.);
    }

    #[test]
    fn spaces_and_empty_text_make_no_curves() {
        assert!(
            text_geometry(&text(" ", TextOutput::Bezier))
                .unwrap()
                .faces
                .is_empty()
        );
        assert!(
            text_geometry(&text("", TextOutput::Bezier))
                .unwrap()
                .faces
                .is_empty()
        );
    }
}
