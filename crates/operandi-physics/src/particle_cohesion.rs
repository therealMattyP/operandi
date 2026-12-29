//! Particles that stick: a particle's `cohesion` value (pascals, like
//! sand's) pulls it towards the particles and the bodies within reach of
//! it and holds it there against sliding, so foam stacks into a head, wet
//! crumbs clump and a wet ball clings under a ledge. It works with Keep
//! Apart, which keeps stuck particles from sinking into each other
//! (`particle_world.rs`). Two Particles items with Keep Apart meet where
//! a pair of them is sticky ([`between`]). How hard a particle was pulled
//! against its hold goes to `cohesionLoad`, so a rule can break it off
//! for good. Our own model, names and numbers, *provisional* (PHYS-Q72).

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::prelude::SharedShape;

use crate::particles::{ParticleFrame, ParticleSystemDesc};
use crate::setup::Vec3;
use crate::values::{COHESION, COHESION_LOAD, SLEEP, STUCK};

/// How far past touching the pull reaches, as a share of the two radii:
/// a pair closer than `(1 + REACH)` times their radii holds together (a
/// particle and a body: `(1 + REACH)` times its radius).
pub(crate) const REACH: f32 = 0.25;
/// Passes of the keep-apart push between two Particles items per frame,
/// and the share of the move that becomes velocity (as within one item).
const APART_PASSES: usize = 4;
const APART_SPEED: f32 = 0.2;

/// One particle as the pair passes see it.
struct Grain {
    x: Vec3,
    v: Vec3,
    radius: f32,
    /// 1 / mass, 0 when held (asleep, stuck).
    give: f32,
    cohesion: f32,
    friction: f32,
    /// Its Particles item, for [`between`].
    system: usize,
}

/// The particles of `p` as grains: `None` when no particle has
/// cohesion, so the item steps as before.
fn grains(s: &ParticleSystemDesc, p: &ParticleFrame, system: usize) -> Option<Vec<Grain>> {
    let cohesion = p.values.get(COHESION)?;
    if s.radius <= 0.0 || !cohesion.iter().any(|&c| c > 0.0 && c.is_finite()) {
        return None;
    }
    let grains = (0..p.len())
        .map(|i| {
            let held = p.values.value(SLEEP, i) > 0.5 || p.values.value(STUCK, i) > 0.0;
            let mass = s.mass * p.scales[i].powi(3);
            let c = cohesion[i];
            Grain {
                x: p.positions[i],
                v: p.velocities[i],
                radius: s.radius * p.scales[i],
                give: if held || !(mass > 0.0 && mass.is_finite()) {
                    0.0
                } else {
                    1.0 / mass
                },
                cohesion: if c > 0.0 && c.is_finite() { c } else { 0.0 },
                friction: s.friction,
                system,
            }
        })
        .collect();
    Some(grains)
}

/// Clears `cohesionLoad` at the start of a frame, where a particle has
/// it.
pub(crate) fn start_frame(p: &mut ParticleFrame) {
    if p.values.get(COHESION_LOAD).is_some() {
        let n = p.len();
        p.values.channel_mut(COHESION_LOAD, n).fill(0.0);
    }
}

/// Pulls the free particles of every pair of `p` within reach of each
/// other towards touching (see [`hold_pair`]). A particle takes the
/// mean of its pairs' pulls, like Keep Apart's pushes, so a crowd can't
/// squash itself into a lump, and the sum of their holds. The velocity
/// change also moves the particle this substep, since the move is done
/// already. Every pair reads the particles as they came in, so the
/// result is the same on every run.
pub(crate) fn cohere(s: &ParticleSystemDesc, p: &mut ParticleFrame, h: f32) {
    if p.len() < 2 || !(h > 0.0 && h.is_finite()) {
        return;
    }
    let Some(mut g) = grains(s, p, 0) else {
        return;
    };
    let load = pull_pairs(&mut g, h, |_, _| true);
    write_back(p, &g, &load);
}

/// Pulls and holds the pairs `meets` lets through. Returns each
/// particle's load.
fn pull_pairs(g: &mut [Grain], h: f32, meets: impl Fn(&Grain, &Grain) -> bool) -> Vec<f32> {
    let n = g.len();
    let mut load = vec![0.0f32; n];
    let Some(grid) = Grid::new(g, 1.0 + REACH) else {
        return load;
    };
    let mut change = vec![[0.0f32; 3]; n];
    let mut stops = vec![[0.0f32; 3]; n];
    let mut grip = vec![[0.0f32; 3]; n];
    let mut count = vec![0u32; n];
    grid.pairs(g, |i, j| {
        let (a, b) = (&g[i], &g[j]);
        if a.give + b.give == 0.0 || !meets(a, b) {
            return;
        }
        let c = 0.5 * (a.cohesion + b.cohesion);
        if c <= 0.0 {
            return;
        }
        let mu = 0.5 * (a.friction + b.friction);
        if let Some(held) = hold_pair((a, b), c, mu, h) {
            change[i] = add(change[i], scale(held.pull, a.give));
            change[j] = sub(change[j], scale(held.pull, b.give));
            stops[i] = add(stops[i], scale(held.stop, a.give));
            stops[j] = sub(stops[j], scale(held.stop, b.give));
            grip[i] = add(grip[i], scale(held.hold, a.give));
            grip[j] = sub(grip[j], scale(held.hold, b.give));
            count[i] += 1;
            count[j] += 1;
            load[i] = load[i].max(held.load);
            load[j] = load[j].max(held.load);
        }
    });
    for (i, grain) in g.iter_mut().enumerate() {
        if count[i] > 0 {
            // The move closes the gap; only the stop and the hold stay
            // as speed, so a hanging particle doesn't overshoot into
            // the one holding it and swing between gap and overlap.
            let share = 1.0 / count[i] as f32;
            let moved = add(scale(change[i], share), grip[i]);
            grain.v = add(grain.v, add(scale(stops[i], share), grip[i]));
            grain.x = add(grain.x, scale(moved, h));
        }
    }
    load
}

/// What one pair does: the velocity change `pull` along the line between
/// them and `hold` across it that the first takes from the second (times
/// its 1 / mass), and how hard it was loaded.
struct Held {
    pull: Vec3,
    /// The part of `pull` that takes out the parting speed; the rest
    /// only closes the gap, as a move.
    stop: Vec3,
    hold: Vec3,
    load: f32,
}

/// The pull and the hold of one pair with cohesion `c` and Friction
/// `mu`. Times the cross-section of the smaller particle `c` gives the
/// pull in newtons, so a particle hangs under another when `c · π r²`
/// beats its weight. On one spot Keep Apart parts them first.
fn hold_pair((a, b): (&Grain, &Grain), c: f32, mu: f32, h: f32) -> Option<Held> {
    let gap = sub(b.x, a.x);
    let d = length(gap);
    let touch = a.radius + b.radius;
    if d >= touch * (1.0 + REACH) || d <= f32::EPSILON {
        return None;
    }
    let normal = scale(gap, 1.0 / d);
    let pull = c * std::f32::consts::PI * a.radius.min(b.radius).powi(2) * h;
    let pair_mass = 1.0 / (a.give + b.give);
    let relative = sub(b.v, a.v);
    let (along, hold, load) = grip(relative, normal, (touch - d) / h, pair_mass, (pull, mu));
    let stop = (dot(relative, normal).max(0.0) * pair_mass).min(along);
    Some(Held {
        pull: scale(normal, along),
        stop: scale(normal, stop),
        hold,
        load,
    })
}

/// The impulse (per unit 1 / mass) that holds a contact whose other side
/// moves at `relative` to this one, `normal` pointing to it. Along the
/// normal, up to `pull`: the contact ends the substep closing no faster
/// than `closing` (the speed that brings it to touching; 0 once it
/// touches), so faster closing is taken out like a sticky contact that
/// doesn't bounce. Across it, up to `mu · pull` (Coulomb, with the pull
/// as the load). Returns the impulse along, the one across, and the
/// load: what parting or sliding asked of the hold over what it could
/// give, so above 1 the contact slips.
pub(crate) fn grip(
    relative: Vec3,
    normal: Vec3,
    closing: f32,
    pair_mass: f32,
    (pull, mu): (f32, f32),
) -> (f32, Vec3, f32) {
    let apart = dot(relative, normal);
    let need = (apart - closing.min(0.0)) * pair_mass;
    let along = need.min(pull);
    let sliding = sub(relative, scale(normal, apart));
    let slide = length(sliding);
    let need_across = slide * pair_mass;
    let across = need_across.min(mu * pull);
    let hold = if slide > f32::EPSILON {
        scale(sliding, across / slide)
    } else {
        [0.0; 3]
    };
    let mut load = need.max(0.0) / pull;
    if mu > 0.0 {
        load = load.max(need_across / (mu * pull));
    }
    (along, hold, load)
}

/// One body as [`cohere_bodies`] sees it this substep: its shape, pose,
/// and linear and angular velocity.
pub(crate) type Surface<'a> = (&'a SharedShape, RPose, Vector, Vector);

/// Holds the free sticky particles of `p` to the bodies within reach of
/// them: a particle closer to a surface than `(1 + REACH)` times its
/// radius is pulled onto it with `cohesion · π r²` and held there against
/// sliding with the system's Friction ([`grip`]), so it doesn't bounce
/// off and hangs under a ledge while its cohesion beats its weight. The
/// body isn't pushed back. Runs after the collisions.
pub(crate) fn cohere_bodies(
    s: &ParticleSystemDesc,
    p: &mut ParticleFrame,
    bodies: &[Surface],
    h: f32,
) {
    if bodies.is_empty() || p.is_empty() || !(h > 0.0 && h.is_finite()) {
        return;
    }
    let Some(mut g) = grains(s, p, 0) else {
        return;
    };
    let mut load = vec![0.0f32; g.len()];
    for (grain, load) in g.iter_mut().zip(&mut load) {
        if grain.give == 0.0 || grain.cohesion <= 0.0 {
            continue;
        }
        for body in bodies {
            *load = load.max(hold_on_body(grain, body, h));
        }
    }
    write_back(p, &g, &load);
}

/// Holds one particle to one body; returns its load (0 out of reach).
fn hold_on_body(g: &mut Grain, (shape, pose, lin, ang): &Surface, h: f32) -> f32 {
    let x = Vector::new(g.x[0], g.x[1], g.x[2]);
    let proj = shape.project_point(pose, x, false);
    let offset = proj.point - x;
    let d = offset.length();
    if proj.is_inside || d >= g.radius * (1.0 + REACH) || d <= f32::EPSILON {
        return 0.0;
    }
    let normal = [offset.x / d, offset.y / d, offset.z / d];
    let surface = *lin + ang.cross(proj.point - pose.translation);
    let relative = sub([surface.x, surface.y, surface.z], g.v);
    let pull = g.cohesion * std::f32::consts::PI * g.radius.powi(2) * h;
    let mass = 1.0 / g.give;
    let closing = (g.radius - d) / h;
    let (along, hold, load) = grip(relative, normal, closing, mass, (pull, g.friction));
    let v = scale(add(scale(normal, along), hold), g.give);
    g.v = add(g.v, v);
    g.x = add(g.x, scale(v, h));
    load
}

/// Two Particles items with Keep Apart meet where a pair of particles,
/// one of each, has cohesion: such a pair is kept apart to their radii
/// and sticks like a pair within one item. Once a frame, after every
/// item has stepped (`h` the frame's length); pairs within one item are
/// left to that item's own substeps.
pub(crate) fn between(systems: &[ParticleSystemDesc], state: &mut [ParticleFrame], h: f32) {
    if !(h > 0.0 && h.is_finite()) {
        return;
    }
    let mut g = Vec::new();
    let mut from = Vec::new();
    for (k, (s, p)) in systems.iter().zip(state.iter()).enumerate() {
        if !s.keep_apart {
            continue;
        }
        if let Some(mine) = grains(s, p, k) {
            from.push((k, g.len(), mine.len()));
            g.extend(mine);
        }
    }
    if from.len() < 2 {
        return;
    }
    let meets = |a: &Grain, b: &Grain| a.system != b.system && a.cohesion + b.cohesion > 0.0;
    keep_apart(&mut g, h, meets);
    let load = pull_pairs(&mut g, h, meets);
    for (k, at, len) in from {
        write_back(&mut state[k], &g[at..at + len], &load[at..at + len]);
    }
}

/// Keep Apart for the pairs `meets` lets through, as within one item:
/// each particle moves by the mean of its pushes, part of it kept as
/// velocity; held particles don't move.
fn keep_apart(g: &mut [Grain], h: f32, meets: impl Fn(&Grain, &Grain) -> bool) {
    for _ in 0..APART_PASSES {
        let Some(grid) = Grid::new(g, 1.0) else {
            return;
        };
        let mut moves = vec![[0.0f32; 3]; g.len()];
        let mut count = vec![0u32; g.len()];
        grid.pairs(g, |i, j| {
            let (a, b) = (&g[i], &g[j]);
            let free = [a.give, b.give].iter().filter(|&&k| k > 0.0).count() as f32;
            if free == 0.0 || !meets(a, b) {
                return;
            }
            let gap = sub(b.x, a.x);
            let d = length(gap);
            let want = a.radius + b.radius;
            if d >= want || d <= f32::EPSILON {
                return;
            }
            let push = scale(gap, (want - d) / (d * free));
            if a.give > 0.0 {
                moves[i] = sub(moves[i], push);
                count[i] += 1;
            }
            if b.give > 0.0 {
                moves[j] = add(moves[j], push);
                count[j] += 1;
            }
        });
        for (i, grain) in g.iter_mut().enumerate() {
            if count[i] > 0 {
                let m = scale(moves[i], 1.0 / count[i] as f32);
                grain.x = add(grain.x, m);
                grain.v = add(grain.v, scale(m, APART_SPEED / h));
            }
        }
    }
}

/// Puts the moved particles back, and raises `cohesionLoad` where a
/// particle was loaded.
fn write_back(p: &mut ParticleFrame, g: &[Grain], load: &[f32]) {
    for (i, grain) in g.iter().enumerate() {
        p.positions[i] = grain.x;
        p.velocities[i] = grain.v;
    }
    if load.iter().all(|&l| l == 0.0) {
        return;
    }
    let n = p.len();
    let kept = p.values.channel_mut(COHESION_LOAD, n);
    for (k, l) in kept.iter_mut().zip(load) {
        if l.is_finite() {
            *k = k.max(*l);
        }
    }
}

/// Neighbours through a grid of cells `reach` times the largest
/// diameter.
struct Grid {
    cell: f32,
    cells: std::collections::HashMap<[i64; 3], Vec<usize>>,
}

impl Grid {
    fn new(g: &[Grain], reach: f32) -> Option<Grid> {
        let cell = 2.0 * reach * g.iter().fold(0.0f32, |a, b| a.max(b.radius));
        if !(cell > 0.0 && cell.is_finite()) || g.len() < 2 {
            return None;
        }
        let mut grid = Grid {
            cell,
            cells: Default::default(),
        };
        for (i, grain) in g.iter().enumerate() {
            let key = grid.key(grain.x);
            grid.cells.entry(key).or_default().push(i);
        }
        Some(grid)
    }

    fn key(&self, q: Vec3) -> [i64; 3] {
        q.map(|v| (v / self.cell).floor() as i64)
    }

    /// Calls `f(i, j)` with `i < j` for every pair in neighbouring cells,
    /// in order of `i`.
    fn pairs(&self, g: &[Grain], mut f: impl FnMut(usize, usize)) {
        for (i, grain) in g.iter().enumerate() {
            let [cx, cy, cz] = self.key(grain.x);
            for d in 0..27i64 {
                let at = [cx + d % 3 - 1, cy + (d / 3) % 3 - 1, cz + d / 9 - 1];
                for &j in self.cells.get(&at).map_or(&[][..], |v| v.as_slice()) {
                    if j > i {
                        f(i, j);
                    }
                }
            }
        }
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
