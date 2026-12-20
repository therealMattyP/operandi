//! The board is measured in grid cells. Heads choose a new cell at each
//! crossing. Every other segment follows the path its neighbour just took.
use eframe::egui::{Pos2, pos2, vec2};

pub(super) const WIDTH: i32 = 21;
pub(super) const HEIGHT: i32 = 19;
const SHOT_SPEED: f32 = 22.;
const FIRE_INTERVAL: f32 = 0.16;
const MOVE_SPEED: f32 = 12.;
const STEP: f32 = 1. / 120.;
const START: Pos2 = pos2(10., 18.);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Phase {
    Splash,
    Playing,
    Paused,
    Over,
}

pub(super) struct Worm {
    // First point is the target. Last is the previous tail position.
    path: Vec<Pos2>,
    direction: f32,
    progress: f32,
    dive: bool,
}
impl Worm {
    pub fn parts(&self) -> impl DoubleEndedIterator<Item = Pos2> + '_ {
        self.path.windows(2).map(|p| p[1].lerp(p[0], self.progress))
    }
    pub fn heading(&self) -> eframe::egui::Vec2 {
        self.path[0] - self.path[1]
    }
    fn advance(&mut self, distance: f32, rocks: &[Pos2]) {
        self.progress += distance;
        if self.progress < 1. {
            return;
        }
        self.progress -= 1.;
        let head = self.path[0];
        let mut next = head + vec2(self.direction, 0.);
        if self.dive || !(0. ..WIDTH as f32).contains(&next.x) || rocks.contains(&next) {
            self.dive = false;
            self.direction = -self.direction;
            next = head + vec2(0., 1.);
        }
        self.path.rotate_right(1);
        self.path[0] = next;
    }
}

#[derive(Default)]
pub(super) struct Controls {
    pub movement: f32,
    pub target: Option<f32>,
    pub fire: bool,
}

pub(super) struct Game {
    pub phase: Phase,
    pub score: u32,
    pub wave: u32,
    pub lives: u8,
    pub ship: Pos2,
    pub worms: Vec<Worm>,
    pub rocks: Vec<Pos2>,
    pub shots: Vec<Pos2>,
    pub sparks: Vec<(Pos2, f32)>,
    cooldown: f32,
    elapsed: f32,
    pub delay: f32,
    pub time: f32,
}
impl Game {
    pub fn new() -> Self {
        Self {
            phase: Phase::Splash,
            score: 0,
            wave: 1,
            lives: 3,
            ship: START,
            worms: vec![],
            rocks: vec![],
            shots: vec![],
            sparks: vec![],
            cooldown: 0.,
            elapsed: 0.,
            delay: 0.,
            time: 0.,
        }
    }
    pub fn toggle(&mut self) {
        match self.phase {
            Phase::Splash | Phase::Over => {
                *self = Self::new();
                self.phase = Phase::Playing;
                self.reset_board();
            }
            Phase::Playing => self.phase = Phase::Paused,
            Phase::Paused => self.phase = Phase::Playing,
        }
    }
    fn reset_board(&mut self) {
        self.ship = START;
        self.shots.clear();
        self.sparks.clear();
        self.cooldown = 0.;
        let length = (10 + self.wave).min(19);
        self.worms = vec![Worm {
            path: (0..=length).rev().map(|i| pos2(i as f32, 0.)).collect(),
            direction: 1.,
            progress: 0.,
            dive: false,
        }];
        // One gem per seven columns with a clear launch lane down the middle.
        self.rocks.clear();
        for row in 2..HEIGHT - 2 {
            for band in 0..3 {
                let mut x =
                    band * 7 + (row * row + 3 * band * row + 5 * row + self.wave as i32 + band) % 7;
                if x == 10 {
                    x += 1;
                }
                self.rocks.push(pos2(x as f32, row as f32));
            }
        }
    }
    pub fn advance(&mut self, dt: f32, controls: &Controls) {
        if self.phase != Phase::Playing {
            return;
        }
        self.elapsed += dt.clamp(0., 0.1);
        while self.elapsed >= STEP && self.phase == Phase::Playing {
            self.elapsed -= STEP;
            self.tick(controls);
        }
    }
    fn tick(&mut self, c: &Controls) {
        self.sparks.retain_mut(|(_, life)| {
            *life -= STEP;
            *life > 0.
        });
        if self.delay > 0. {
            self.delay = (self.delay - STEP).max(0.);
            if self.delay == 0. {
                self.reset_board();
            }
            return;
        }
        self.time += STEP;
        let dx = c
            .target
            .map_or(c.movement * MOVE_SPEED * STEP, |x| x - self.ship.x);
        self.ship.x = (self.ship.x + dx.clamp(-MOVE_SPEED * STEP, MOVE_SPEED * STEP))
            .clamp(0., (WIDTH - 1) as f32);
        self.cooldown -= STEP;
        if c.fire && self.cooldown <= 0. {
            self.shots.push(self.ship - vec2(0., 0.6));
            self.cooldown = FIRE_INTERVAL;
        }
        let speed = (3.6 + self.wave as f32 * 0.45).min(11.);
        for worm in &mut self.worms {
            worm.advance(speed * STEP, &self.rocks);
            // A diving head eats a gem directly beneath it.
            if let Some(i) = self.rocks.iter().position(|p| *p == worm.path[0]) {
                self.rocks.swap_remove(i);
            }
        }
        for i in (0..self.shots.len()).rev() {
            self.shots[i].y -= SHOT_SPEED * STEP;
            let shot = self.shots[i];
            if shot.y < -0.5 || self.hit(shot) {
                self.shots.swap_remove(i);
            }
        }
        if self.worms.is_empty() {
            self.score += 500;
            self.wave += 1;
            self.delay = 1.;
        } else if self.worms.iter().any(|w| {
            w.parts()
                .any(|p| p.y >= self.ship.y || p.distance(self.ship) < 0.9)
        }) {
            self.lives -= 1;
            self.delay = 1.;
            if self.lives == 0 {
                self.phase = Phase::Over;
            }
        }
    }
    fn hit(&mut self, shot: Pos2) -> bool {
        if let Some(i) = self.rocks.iter().position(|p| p.distance(shot) < 0.5) {
            self.sparks.push((self.rocks.swap_remove(i), 0.32));
            self.score += 10;
            return true;
        }
        for i in 0..self.worms.len() {
            let worm = &mut self.worms[i];
            let hit = worm
                .parts()
                .enumerate()
                .find(|(_, p)| p.distance(shot) < 0.56);
            if let Some((index, p)) = hit {
                self.sparks.push((p, 0.32));
                self.score += if index == 0 { 150 } else { 100 };
                let tail = worm.path.split_off(index + 1);
                let direction = worm.direction;
                let progress = worm.progress;
                if index == 0 {
                    self.worms.swap_remove(i);
                }
                if tail.len() > 1 {
                    self.worms.push(Worm {
                        path: tail,
                        dive: true,
                        direction,
                        progress,
                    });
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start() -> Game {
        let mut g = Game::new();
        g.toggle();
        g
    }
    #[test]
    fn split_keeps_every_survivor_and_dives() {
        let mut g = start();
        let mut before = g.worms[0].parts().collect::<Vec<_>>();
        assert!(g.hit(before.remove(4)));
        assert_eq!(g.worms.len(), 2);
        assert_eq!(
            g.worms.iter().flat_map(Worm::parts).collect::<Vec<_>>(),
            before
        );
        g.worms[1].advance(1., &[]);
        assert_eq!(g.worms[1].path[0].y, 1.);
        assert_eq!(g.score, 100);
    }
    #[test]
    fn held_fire_breaks_gems_and_stops_on_pause() {
        let mut g = start();
        let c = Controls {
            fire: true,
            ..Default::default()
        };
        g.rocks = vec![pos2(10., 16.)];
        g.advance(0.1, &c);
        assert!(g.rocks.is_empty());
        assert_eq!(g.score, 10);
        g.toggle();
        g.advance(0.1, &c);
        assert!(g.shots.is_empty());
        g.toggle();
        g.advance(0.1, &c);
        assert_eq!(g.shots.len(), 1);
    }
    #[test]
    fn last_segment_awards_bonus_and_grows_next_wave() {
        let mut g = start();
        let length = g.worms[0].path.len();
        g.worms[0].path.truncate(2);
        g.shots.push(g.worms[0].path[1] + vec2(0., 0.2));
        for _ in 0..12 {
            g.advance(0.1, &Controls::default());
        }
        assert_eq!((g.score, g.wave, g.lives), (650, 2, 3));
        assert_eq!(g.worms[0].path.len(), length + 1);
    }
    #[test]
    fn three_breaches_end_the_round_and_restart_resets_score() {
        let mut g = start();
        g.score = 250;
        for _ in 0..3000 {
            g.advance(0.1, &Controls::default());
            if g.phase == Phase::Over {
                break;
            }
        }
        assert_eq!(g.phase, Phase::Over);
        g.toggle();
        assert_eq!((g.lives, g.score, g.wave), (3, 0, 1));
    }
    #[test]
    fn ship_stays_on_board() {
        let mut g = start();
        for _ in 0..12 {
            g.advance(
                0.1,
                &Controls {
                    movement: -1.,
                    ..Default::default()
                },
            );
        }
        assert_eq!(g.ship.x, 0.);
    }
}
