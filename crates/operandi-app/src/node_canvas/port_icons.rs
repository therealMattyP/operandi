//! Port type icons (node graph spec NG-110, NG-111; Sylvain's icon sheet,
//! 2026-12-21): each type has its own small drawing on a dark disc
//! (`number`, `integer`, `boolean`) or rounded square (every other type),
//! values in one orange and meshes and selections in blue. They're drawn
//! by the canvas, as the dot shapes were, so they stay sharp at every zoom
//! and fade with an unwired port; whether to keep them as canvas drawing
//! or make them PNG app icons is issue #1804.
//!
//! Every drawing is laid out on a 16-unit square, as on the sheet and in
//! `docs/design/node-graph/mockup/mesh-stack-mockup.html` (`PORT_ICONS`).
use eframe::egui::epaint::PathStroke;
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use operandi_core::nodes::graph_model::PortType;

/// The card look's value orange and mesh blue (NG-110).
pub(crate) const ORANGE: Color32 = Color32::from_rgb(0xf2, 0xa3, 0x3a);
pub(crate) const BLUE: Color32 = Color32::from_rgb(0x5a, 0xa8, 0xe0);
/// Every icon's background.
const BACK: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x1f);
/// The colour dots of `color3` / `color4`.
const RED: Color32 = Color32::from_rgb(0xe0, 0x48, 0x3a);
const GREEN: Color32 = Color32::from_rgb(0x4c, 0xb0, 0x50);
const DARK_BLUE: Color32 = Color32::from_rgb(0x3a, 0x62, 0xd0);
const WHITE: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
/// The shader sphere's dark edge and rim.
const SHADE: Color32 = Color32::from_rgb(0x2a, 0x26, 0x20);
const RIM: Color32 = Color32::from_rgb(0xb9, 0xa3, 0x7a);
/// An unwired port's drawing strength over its background (NG-111).
pub(crate) const FADED: f32 = 0.4;
/// The icon's side, in page units at 100% (NG-110).
pub(crate) const ICON_SIDE: f32 = 14.;
/// The grid the drawings are laid out on.
const GRID: f32 = 16.;

/// Which drawing a port shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortGlyph {
    Number,
    /// `integer` and `boolean`: one icon (Sylvain's sheet).
    IntBool,
    /// `vector2` .. `vector4`: the number of dots.
    Vector(u8),
    /// `color3`, or `color4` with its alpha dot.
    Color {
        alpha: bool,
    },
    Matrix,
    Text,
    Shader,
    Mesh,
    Selection,
    Falloff,
    Curve,
    Tool,
    /// A type a kit adds (NG-21b), until kits bring their own icons.
    Kit,
}

/// Port type `ty`'s icon.
pub(crate) fn glyph_for(ty: &PortType) -> PortGlyph {
    match ty {
        PortType::Number => PortGlyph::Number,
        PortType::Integer | PortType::Boolean => PortGlyph::IntBool,
        PortType::Vector2 => PortGlyph::Vector(2),
        PortType::Vector3 => PortGlyph::Vector(3),
        PortType::Vector4 => PortGlyph::Vector(4),
        PortType::Color3 => PortGlyph::Color { alpha: false },
        PortType::Color4 => PortGlyph::Color { alpha: true },
        PortType::Matrix => PortGlyph::Matrix,
        PortType::Text => PortGlyph::Text,
        PortType::Shader => PortGlyph::Shader,
        PortType::Mesh => PortGlyph::Mesh,
        PortType::Selection => PortGlyph::Selection,
        PortType::Falloff => PortGlyph::Falloff,
        PortType::Curve => PortGlyph::Curve,
        PortType::Tool => PortGlyph::Tool,
        PortType::Kit(_) => PortGlyph::Kit,
    }
}

/// Port type `ty`'s colour in the card look: blue for meshes, selections
/// and curves, orange for every value (NG-110). Its wires take it too.
pub(crate) fn card_colour(ty: &PortType) -> Color32 {
    match ty {
        PortType::Mesh | PortType::Selection | PortType::Curve => BLUE,
        _ => ORANGE,
    }
}

/// Port type `ty`'s colour and icon in the card look.
pub(crate) fn card_look(ty: &PortType) -> (Color32, super::model::DotShape) {
    (card_colour(ty), super::model::DotShape::Icon(glyph_for(ty)))
}

/// Whether `g` sits on a disc rather than a rounded square.
fn on_disc(g: PortGlyph) -> bool {
    matches!(g, PortGlyph::Number | PortGlyph::IntBool)
}

/// Draws icon `g` centred on `at`, `side` points square; `faded` draws an
/// unwired port's drawing at `FADED` over its opaque background.
pub(crate) fn paint_port_icon(painter: &Painter, at: Pos2, side: f32, g: PortGlyph, faded: bool) {
    let box_ = Rect::from_center_size(at, vec2(side, side));
    let d = Draw {
        painter,
        origin: box_.min,
        unit: side / GRID,
        strength: if faded { FADED } else { 1. },
    };
    if on_disc(g) {
        painter.circle_filled(at, side / 2., BACK);
    } else {
        painter.add(unsnapped(box_, 3. * d.unit, BACK));
    }
    match g {
        PortGlyph::Number => d.disc(8., 8., 4., ORANGE),
        PortGlyph::IntBool => d.square(8., 8., 6.8, ORANGE),
        PortGlyph::Vector(n) => {
            d.braces();
            d.dots(&vec![ORANGE; usize::from(n)]);
        }
        PortGlyph::Color { alpha } => {
            d.braces();
            let mut colours = vec![RED, GREEN, DARK_BLUE];
            if alpha {
                colours.push(WHITE);
            }
            d.dots(&colours);
        }
        PortGlyph::Matrix => d.matrix(),
        PortGlyph::Text => d.text("str", 7.2),
        PortGlyph::Shader => d.shader(),
        PortGlyph::Mesh => d.cube(false),
        PortGlyph::Selection => d.cube(true),
        PortGlyph::Falloff => d.falloff(),
        PortGlyph::Curve => d.curve(),
        PortGlyph::Tool => d.gear(false),
        PortGlyph::Kit => d.gear(true),
    }
}

/// Draws on an icon's 16-unit grid.
struct Draw<'a> {
    painter: &'a Painter,
    origin: Pos2,
    unit: f32,
    strength: f32,
}

impl Draw<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.unit
    }

    fn colour(&self, c: Color32) -> Color32 {
        c.gamma_multiply(self.strength)
    }

    fn disc(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.painter
            .circle_filled(self.at(x, y), r * self.unit, self.colour(c));
    }

    fn square(&self, x: f32, y: f32, side: f32, c: Color32) {
        let r = Rect::from_center_size(self.at(x, y), vec2(side, side) * self.unit);
        self.painter
            .add(unsnapped(r, 0.6 * self.unit, self.colour(c)));
    }

    fn line(&self, points: &[[f32; 2]], width: f32, c: Color32) {
        let pts: Vec<Pos2> = points.iter().map(|p| self.at(p[0], p[1])).collect();
        self.painter.add(Shape::line(
            pts,
            PathStroke::new(width * self.unit, self.colour(c)),
        ));
    }

    /// Both halves of `points` (drawn on the left), the right one
    /// mirrored across the middle.
    fn mirrored(&self, points: &[[f32; 2]], width: f32, c: Color32) {
        self.line(points, width, c);
        let right: Vec<[f32; 2]> = points.iter().map(|p| [GRID - p[0], p[1]]).collect();
        self.line(&right, width, c);
    }

    /// `{ }` round a vector's or colour's dots.
    fn braces(&self) {
        const LEFT: [[f32; 2]; 9] = [
            [5.2, 2.5],
            [4.2, 2.6],
            [3.5, 3.4],
            [3.4, 6.6],
            [2.4, 8.],
            [3.4, 9.4],
            [3.5, 12.6],
            [4.2, 13.4],
            [5.2, 13.5],
        ];
        self.mirrored(&LEFT, 1.3, ORANGE);
    }

    /// A column of small square dots, one per colour, centred.
    fn dots(&self, colours: &[Color32]) {
        let top = 8. - colours.len() as f32 * 1.3 + 0.9;
        for (i, c) in colours.iter().enumerate() {
            self.square(8., top + i as f32 * 2.6, 1.6, *c);
        }
    }

    /// `[ ]` round a 3 × 3 grid of dots.
    fn matrix(&self) {
        self.mirrored(
            &[[4.6, 2.6], [2.8, 2.6], [2.8, 13.4], [4.6, 13.4]],
            1.3,
            ORANGE,
        );
        for x in [5.75, 7.95, 10.15] {
            for y in [5.75, 7.95, 10.15] {
                self.square(x, y, 1.5, ORANGE);
            }
        }
    }

    fn text(&self, s: &str, size: f32) {
        // No bold face on the canvas: drawn twice, a little apart.
        for dx in [0., 0.35] {
            self.painter.text(
                self.at(8. + dx, 8.2),
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size * self.unit),
                self.colour(ORANGE),
            );
        }
    }

    /// A sphere lit orange from the upper right, fading to dark at its
    /// edge, with a thin light rim (the sheet's radial gradient, in rings).
    fn shader(&self) {
        const RINGS: usize = 7;
        let (centre, light) = ([8., 8.], [8.8, 6.4]);
        for k in 0..RINGS {
            let t = k as f32 / (RINGS - 1) as f32;
            let r = 5.6 * (1. - t * 0.85);
            let x = centre[0] + (light[0] - centre[0]) * t;
            let y = centre[1] + (light[1] - centre[1]) * t;
            self.disc(x, y, r, lerp(SHADE, ORANGE, t));
        }
        self.painter.circle_stroke(
            self.at(8., 8.),
            5.6 * self.unit,
            Stroke::new(0.6 * self.unit, self.colour(RIM)),
        );
    }

    /// A cube in outline: blue, with its front edges orange for a
    /// selection.
    fn cube(&self, selection: bool) {
        let edge = if selection { ORANGE } else { BLUE };
        let w = 1.4;
        self.line(
            &[
                [8., 2.2],
                [13., 5.],
                [13., 11.],
                [8., 13.8],
                [3., 11.],
                [3., 5.],
                [8., 2.2],
            ],
            w,
            BLUE,
        );
        self.line(&[[3., 5.], [8., 7.8], [13., 5.]], w, BLUE);
        self.line(&[[8., 7.8], [8., 13.8]], w, edge);
        if selection {
            self.line(&[[13., 5.], [13., 11.]], w, ORANGE);
        }
    }

    /// `<` fading toward its open side: each arm in pieces, strongest at
    /// the point.
    fn falloff(&self) {
        const PIECES: usize = 4;
        let tip = [3.6, 8.];
        for end in [[12.8, 3.6], [12.8, 12.4]] {
            for k in 0..PIECES {
                let (a, b) = (k as f32 / PIECES as f32, (k + 1) as f32 / PIECES as f32);
                let p = |t: f32| {
                    [
                        tip[0] + (end[0] - tip[0]) * t,
                        tip[1] + (end[1] - tip[1]) * t,
                    ]
                };
                let strength = 1. - 0.85 * a;
                self.line(&[p(a), p(b)], 2., ORANGE.gamma_multiply(strength));
            }
        }
    }

    /// A blue curve between two orange square handles.
    fn curve(&self) {
        self.line(
            &[
                [2.2, 10.8],
                [3.6, 11.5],
                [5., 11.],
                [6.8, 8.4],
                [8.6, 5.8],
                [10.8, 4.9],
                [13.8, 6.],
            ],
            1.3,
            BLUE,
        );
        self.square(5., 11., 2.4, ORANGE);
        self.square(10.6, 5.2, 2.4, ORANGE);
    }

    /// An orange gear, with a K in its hole for a kit's type.
    fn gear(&self, kit: bool) {
        const TEETH: usize = 8;
        let c = self.at(8., 8.);
        for k in 0..TEETH {
            let a = k as f32 * std::f32::consts::TAU / TEETH as f32;
            let (dir, across) = (vec2(a.sin(), -a.cos()), vec2(a.cos(), a.sin()));
            let (near, far, half) = (3.8 * self.unit, 6.4 * self.unit, 1.2 * self.unit);
            let pts = vec![
                c + dir * near - across * half,
                c + dir * far - across * half,
                c + dir * far + across * half,
                c + dir * near + across * half,
            ];
            self.painter.add(Shape::convex_polygon(
                pts,
                self.colour(ORANGE),
                Stroke::NONE,
            ));
        }
        self.disc(8., 8., 4.4, ORANGE);
        self.painter
            .circle_filled(c, if kit { 3.2 } else { 2. } * self.unit, BACK);
        if kit {
            self.text("K", 5.6);
        }
    }
}

/// `a` to `b` by `t`.
fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

#[cfg(test)]
#[path = "port_icons_tests.rs"]
mod tests;

/// A filled rounded rect that egui doesn't snap to pixels on its own: an
/// icon's parts (its discs and strokes aren't snapped either) then keep
/// their places on each other while the page zooms.
fn unsnapped(r: Rect, corner: f32, colour: Color32) -> eframe::egui::epaint::RectShape {
    eframe::egui::epaint::RectShape::filled(r, corner, colour).with_round_to_pixels(false)
}
