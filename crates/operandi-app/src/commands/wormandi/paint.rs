mod body;
use super::game::{Game, HEIGHT, Phase, WIDTH};
use eframe::egui::{
    Align2, Color32 as C, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle,
    pos2, vec2,
};

const GOLD: C = C::from_rgb(255, 175, 24);
const CREAM: C = C::from_rgb(255, 242, 214);
const MINT: C = C::from_rgb(82, 250, 215);
const DIM: C = C::from_rgb(143, 161, 195);
const INK: C = C::from_rgb(9, 12, 27);
const CELL: f32 = 26.;
const ORIGIN: Pos2 = pos2(40., 112.);

pub(super) struct Canvas {
    pen: Painter,
    origin: Pos2,
    s: f32,
}
impl Canvas {
    pub fn new(pen: Painter, origin: Pos2, s: f32) -> Self {
        Self { pen, origin, s }
    }
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.s
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w, h) * self.s)
    }
    pub fn column(&self, p: Pos2) -> f32 {
        ((p.x - self.origin.x) / self.s - ORIGIN.x) / CELL
    }
    pub fn close_rect(&self) -> Rect {
        self.rect(544., 14., 42., 40.)
    }
    fn line(&self, a: Pos2, b: Pos2, w: f32, c: C) {
        self.pen.line_segment([a, b], Stroke::new(w * self.s, c));
    }
    fn dot(&self, p: Pos2, r: f32, c: C) {
        self.pen.circle_filled(p, r * self.s, c);
    }
    fn label(&self, x: f32, y: f32, size: f32, text: &str, c: C) {
        self.pen.text(
            self.at(x, y),
            Align2::CENTER_CENTER,
            text,
            FontId::monospace(size * self.s),
            c,
        );
    }
    fn polygon(&self, p: Pos2, points: &[(f32, f32)], color: C) {
        self.pen.add(Shape::convex_polygon(
            points
                .iter()
                .map(|&(x, y)| p + vec2(x, y) * self.s)
                .collect(),
            color,
            Stroke::NONE,
        ));
    }
    pub fn draw(&self, g: &Game, best: u32, logo: Option<&TextureHandle>, hover: bool) {
        let frame = self.rect(0., 0., 600., 720.);
        self.pen.rect_filled(
            frame,
            12.,
            if g.phase == Phase::Splash {
                C::BLACK
            } else {
                INK
            },
        );
        self.pen.rect_stroke(
            frame,
            12.,
            Stroke::new(2. * self.s, C::from_rgb(74, 84, 117)),
            StrokeKind::Inside,
        );
        if g.phase == Phase::Splash {
            self.splash(logo);
        } else {
            self.board(g, best);
        }
        self.label(565., 34., 23., "×", if hover { GOLD } else { DIM });
    }
    fn sparkle(&self, x: f32, y: f32, r: f32, color: C) {
        let p = self.at(x, y);
        for (a, b) in [(r, 1.), (1., r)] {
            let v = vec2(a, b) * self.s;
            self.pen
                .rect_filled(Rect::from_center_size(p, v * 2.), 0., color);
        }
        self.dot(p, r * 0.32, color);
    }
    fn splash(&self, logo: Option<&TextureHandle>) {
        if let Some(logo) = logo {
            self.pen.image(
                logo.id(),
                self.rect(32., 64., 536., 536.),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                C::WHITE,
            );
        }
        for i in 1..130 {
            let x = 12. + (i * 179 % 575) as f32;
            let y = 14. + (i * i * 37 % 687) as f32;
            if pos2(x, y).distance(pos2(300., 332.)) < 181. || (y < 160. && x > 58. && x < 542.) {
                continue;
            }
            self.dot(
                self.at(x, y),
                if i % 3 == 0 { 1.4 } else { 0.9 },
                C::from_rgb(59, 76, 109),
            );
        }
        for (x, y, r, c) in [
            (64., 209., 7., MINT),
            (476., 184., 5., GOLD),
            (529., 326., 8., CREAM),
            (96., 430., 5., GOLD),
            (488., 486., 6., MINT),
            (166., 176., 4., CREAM),
        ] {
            self.sparkle(x, y, r, c);
        }
        self.label(300., 44., 14., "W O R M A N D I   /   A R C A D E", MINT);
        self.wordmark();
        self.label(300., 554., 25., "The Worm Will Have It's Day", CREAM);
        self.pen
            .rect_filled(self.rect(153., 600., 294., 48.), 6., GOLD);
        self.label(300., 624., 19., "PRESS SPACE TO PLAY", INK);
        self.label(300., 681., 15., "CLICK TO PLAY    /    ESC TO EXIT", DIM);
    }
    // Original lowercase arcade lettering, with a stepped amber shadow.
    fn wordmark(&self) {
        let letters = [
            [0, 0, 14, 17, 17, 17, 14, 0, 0],
            [0, 0, 30, 17, 17, 17, 30, 16, 16],
            [0, 0, 14, 17, 31, 16, 15, 0, 0],
            [0, 0, 23, 24, 16, 16, 16, 0, 0],
            [0, 0, 14, 1, 15, 17, 15, 0, 0],
            [0, 0, 30, 17, 17, 17, 17, 0, 0],
            [1, 1, 15, 17, 17, 17, 15, 0, 0],
            [4, 0, 12, 4, 4, 4, 14, 0, 0],
        ];
        for (shift, color) in [(6., C::from_rgb(199, 77, 12)), (3., GOLD), (0., CREAM)] {
            for (k, rows) in letters.iter().enumerate() {
                for (y, row) in rows.iter().enumerate() {
                    for x in 0..5 {
                        if row & (16 >> x) != 0 {
                            self.pen.rect_filled(
                                self.rect(
                                    69. + (k * 6 + x) as f32 * 10.,
                                    68. + y as f32 * 10. + shift,
                                    10.5,
                                    10.5,
                                ),
                                0.,
                                color,
                            );
                        }
                    }
                }
            }
        }
    }
    fn cell(&self, p: Pos2) -> Pos2 {
        self.at(ORIGIN.x + p.x * CELL, ORIGIN.y + p.y * CELL)
    }
    fn board(&self, g: &Game, best: u32) {
        for (x, title, value) in [
            (88., "SCORE", format!("{:06}", g.score)),
            (226., "BEST", format!("{best:06}")),
            (362., "WAVE", format!("{:02}", g.wave)),
            (479., "LIVES", g.lives.to_string()),
        ] {
            self.label(x, 28., 14., title, DIM);
            self.label(
                x,
                56.,
                24.,
                &value,
                if title == "SCORE" { GOLD } else { CREAM },
            );
        }
        let grid = C::from_rgb(28, 36, 60);
        for x in 0..=WIDTH {
            let x = 27. + x as f32 * CELL;
            self.line(self.at(x, 99.), self.at(x, 593.), 1., grid);
        }
        for y in 0..=HEIGHT {
            let y = 99. + y as f32 * CELL;
            self.line(self.at(27., y), self.at(573., y), 1., grid);
        }
        for &rock in &g.rocks {
            let p = self.cell(rock);
            self.polygon(
                p,
                &[(0., -10.), (9., -4.), (0., 1.), (-9., -4.)],
                C::from_rgb(194, 175, 255),
            );
            self.polygon(
                p,
                &[(-9., -4.), (0., 1.), (0., 11.), (-9., 5.)],
                C::from_rgb(131, 94, 239),
            );
            self.polygon(
                p,
                &[(0., 1.), (9., -4.), (9., 5.), (0., 11.)],
                C::from_rgb(76, 54, 169),
            );
        }
        for w in &g.worms {
            self.worm(w, g.time);
        }
        for &(point, life) in &g.sparks {
            for n in 0..8 {
                let v = eframe::egui::Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4);
                self.dot(
                    self.cell(point) + v * (0.32 - life) * 110. * self.s,
                    life * 9.,
                    GOLD,
                );
            }
        }
        for &shot in &g.shots {
            let p = self.cell(shot);
            self.line(p, p + vec2(0., 12.) * self.s, 3., MINT);
            self.dot(p, 3., CREAM);
        }
        let p = self.cell(g.ship);
        self.polygon(p, &[(-16., 11.), (0., -14.), (16., 11.), (0., 6.)], MINT);
        self.polygon(
            p,
            &[(0., -14.), (16., 11.), (0., 6.)],
            C::from_rgb(20, 158, 167),
        );
        self.dot(p, 3., INK);
        self.label(
            300.,
            630.,
            16.,
            "MOVE  A / D  OR  MOUSE     FIRE  SPACE / CLICK",
            CREAM,
        );
        self.label(300., 672., 15., "P  PAUSE        ESC  EXIT", DIM);
        let banner = match g.phase {
            Phase::Paused => Some(("PAUSED", "SPACE TO RESUME")),
            Phase::Over => Some(("GAME OVER", "SPACE TO RETRY")),
            _ if g.delay > 0. && g.worms.is_empty() => Some(("WAVE CLEAR", "+500")),
            _ if g.delay > 0. => Some(("BREACH", "LIFE LOST")),
            _ => None,
        };
        if let Some((message, hint)) = banner {
            self.pen
                .rect_filled(self.rect(96., 279., 408., 128.), 8., INK);
            self.label(300., 324., 36., message, GOLD);
            self.label(300., 369., 17., hint, CREAM);
        }
    }
}
