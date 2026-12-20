//! Sweep a shaded tube along a smooth path through the collision cells.
//! Measure distance along that path so the colour break follows every split.
use super::super::game::Worm;
use super::{C, Canvas, Pos2, Shape, vec2};
use eframe::egui::{Mesh, Vec2};

const SLICES: usize = 12;
const RADIUS: f32 = 11.;
const BANDS: usize = 8;
const IVORY: [[u8; 3]; 5] = [
    [178, 124, 80],
    [241, 208, 175],
    [255, 242, 220],
    [255, 255, 248],
    [226, 191, 158],
];
const AMBER: [[u8; 3]; 5] = [
    [162, 61, 2],
    [241, 118, 0],
    [255, 173, 5],
    [255, 215, 72],
    [255, 145, 8],
];

struct Ring {
    center: Pos2,
    side: Vec2,
    distance: f32,
}
impl Ring {
    fn at(&self, t: f32) -> Pos2 {
        self.center + self.side * t
    }
}

fn shade(t: f32, orange: f32) -> C {
    let value = (t + 1.) * 2.;
    let i = (value as usize).min(3);
    let channel = |k: usize| {
        let mix = |j: usize| IVORY[j][k] as f32 * (1. - orange) + AMBER[j][k] as f32 * orange;
        (mix(i) + (mix(i + 1) - mix(i)) * (value - i as f32)) as u8
    };
    C::from_rgb(channel(0), channel(1), channel(2))
}

impl Canvas {
    pub(super) fn worm(&self, w: &Worm, time: f32) {
        let mut points: Vec<_> = w.parts().map(|p| self.cell(p)).collect();
        let head = points[0];
        let along = points
            .get(1)
            .map_or(w.heading(), |p| (head - *p).normalized());
        if points.len() == 1 {
            points.push(head - along * 16. * self.s);
        }
        let mut spine = vec![head];
        for (i, &p) in points.iter().enumerate() {
            let a = if i == 0 {
                p
            } else {
                p.lerp(points[i - 1], 0.5)
            };
            let b = points.get(i + 1).map_or(p, |q| p.lerp(*q, 0.5));
            for j in 1..=SLICES {
                let t = j as f32 / SLICES as f32;
                let point = a.lerp(p, t).lerp(p.lerp(b, t), t);
                if point.distance(*spine.last().unwrap()) > 0.1 * self.s {
                    spine.push(point);
                }
            }
        }
        let rings = self.rings(&spine, time);
        if let Some(last) = rings.last() {
            let middle = last.distance * 0.5;
            self.skin(&rings, middle);
            self.wires(&rings, middle);
        }
        self.face(head, along);
    }

    fn rings(&self, spine: &[Pos2], time: f32) -> Vec<Ring> {
        let mut distance = 0.;
        let length = spine.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>() / self.s;
        let mut rings = Vec::new();
        // Round the nose with the same profile as the body to avoid a neck seam.
        let forward = (spine[0] - spine[1]).normalized();
        for i in (1..=SLICES).rev() {
            let angle = i as f32 * std::f32::consts::FRAC_PI_2 / SLICES as f32;
            rings.push(Ring {
                center: spine[0] + forward * 13. * angle.sin() * self.s,
                side: vec2(forward.y, -forward.x) * 13. * angle.cos() * self.s,
                distance: -13. * angle.sin(),
            });
        }
        for i in 0..spine.len() {
            let prev = spine[i.saturating_sub(1)];
            let next = spine[(i + 1).min(spine.len() - 1)];
            distance += prev.distance(spine[i]) / self.s;
            let d = (next - prev).normalized();
            let side = vec2(-d.y, d.x);
            let wave = (distance * 0.065 - time * 4.).sin() * 3.5 * (distance / 25.).min(1.);
            let taper = ((length - distance) / length.min(34.)).clamp(0., 1.).sqrt();
            let radius = RADIUS * (0.23 + 0.77 * taper) + 2. * (1. - distance / 18.).max(0.);
            rings.push(Ring {
                center: spine[i] + side * wave * self.s,
                side: side * radius * self.s,
                distance,
            });
        }
        rings
    }
    fn skin(&self, rings: &[Ring], middle: f32) {
        let mut mesh = Mesh::default();
        for (i, ring) in rings.iter().enumerate() {
            let orange = ((ring.distance - middle) / 9. + 0.5).clamp(0., 1.);
            let light = (1. - ring.side.normalized().y) * 0.5;
            for j in 0..=BANDS {
                let t = j as f32 * 2. / BANDS as f32 - 1.;
                let k = mesh.vertices.len() as u32;
                mesh.colored_vertex(
                    ring.at(t),
                    shade(-t, orange).lerp_to_gamma(shade(t, orange), light),
                );
                if i > 0 && j > 0 {
                    let a = k - BANDS as u32 - 1;
                    mesh.add_triangle(a - 1, a, k);
                    mesh.add_triangle(a - 1, k, k - 1);
                }
            }
        }
        self.pen.add(Shape::mesh(mesh));
    }
    fn wires(&self, rings: &[Ring], middle: f32) {
        let wire = C::from_black_alpha(90);
        let mut seam = middle + 4.;
        for pair in rings.windows(2) {
            let [a, b] = [&pair[0], &pair[1]];
            if a.distance < middle {
                continue;
            }
            for t in [-0.62, 0., 0.62] {
                self.line(a.at(t), b.at(t), 0.8, wire);
            }
            if a.distance >= seam {
                seam += 12.;
                let bend = (b.center - a.center).normalized() * 2. * self.s;
                self.line(a.at(-1.), a.center + bend, 0.9, wire);
                self.line(a.center + bend, a.at(1.), 0.9, wire);
            }
        }
    }
    fn face(&self, p: Pos2, along: Vec2) {
        let offset = |x, y| p + vec2(x, y) * self.s;
        let forward = along.x * 2.;
        for dx in [-5., 5.] {
            self.dot(
                offset(forward + dx * 1.45, 2.),
                2.,
                C::from_rgb(255, 187, 139),
            );
            let eye = offset(forward + dx, -2.);
            self.dot(eye, 2.7, C::from_rgb(58, 31, 15));
            self.dot(eye - vec2(0.7, 0.8) * self.s, 0.9, C::WHITE);
        }
        self.dot(offset(forward, 3.5), 2.1, C::from_rgb(104, 51, 18));
    }
}
