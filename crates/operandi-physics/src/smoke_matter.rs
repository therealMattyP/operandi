//! Cloth, particles, material points and liquid move the smoke's air
//! (stage 9), as the rigid bodies do (`smoke_world.rs` `mark_solid_shells`):
//! a sheet swept through smoke pushes it aside and leaves a wake, a ball of
//! particles thrown through it trails a swirl, a sand slide or a splash
//! shoves it out of the way.
//!
//! The smoke steps after every other solver in a frame, so it reads where
//! they ended up and how fast they moved, and puts each one back along its
//! own velocity to where it was at the moment of the step (`now - (1 - t)
//! frame v`). Each step, before the bodies' solid voxels are used:
//!
//! - cloth and rope: every voxel whose centre is within the cloth's half
//!   thickness and half a voxel of a triangle or segment turns solid, with
//!   the cloth's velocity there (as a thin body's shell does);
//! - particles a voxel or more across: the voxels whose centres they hold
//!   turn solid, with the particle's velocity;
//! - smaller particles, material points and liquid particles: each gives
//!   its voxel its volume. A voxel at least half full turns solid with the
//!   points' mean velocity, so packed sand or water walls off the smoke and
//!   pushes it; a voxel with less in it stays air, and its faces are drawn
//!   towards the points' velocity by twice the share it is full ([`Stir`]),
//!   so a spray stirs the smoke without walling it off.
//!
//! What one of the domain's own sources follows (`SmokeFrom`) is left
//! out: the smoke comes from it, and the source's `inherit` says how much
//! of its motion the air takes. What a Smoke Flow force reading the
//! domain pushes (`ForceKind::Flow`, PHYS-Q50) moves the air like the
//! rest, and reads the air past itself (`smoke_free_air.rs`).
//!
//! The smoke doesn't push back on any of them (smoke is far lighter than
//! what it meets). Own design. One thread, points in order: the same input gives the
//! same bits.

use crate::cloth::{ClothFrame, ClothId};
use crate::cloth_tear::on_torn;
use crate::flip::FlipId;
use crate::mpm::MpmId;
use crate::particles::ParticleSystemId;
use crate::results::FrameState;
use crate::setup::{SimSetup, Vec3};
use crate::smoke::{SmokeDesc, SmokeFrom};
use crate::smoke_advect::Dims;
use crate::smoke_world::{Solids, cell_range, for_cells};

/// A voxel at least this full of points turns solid.
const FULL: f32 = 0.5;
/// Voxels: a particle at least this wide is stamped as a ball.
const BALL: f32 = 1.0;
/// Voxels added round a sheet or rope: half a voxel and a little, so a
/// surface on a voxel face still leaves a wall (as `smoke_world::SHELL`).
const SHELL: f32 = 0.51;
/// 1/s: how fast the air of a voxel half full of points takes on their
/// velocity (it's there to within a third in 1/200 s).
const STIR_RATE: f32 = 200.0;
/// Shorter than this a length counts as none.
const TINY: f32 = 1.0e-12;

/// A cloth's triangles and segments as the smoke sees them.
struct Sheet {
    cloth: ClothId,
    triangles: Vec<[u32; 3]>,
    lines: Vec<[u32; 2]>,
    /// Half the cloth's thickness, metres.
    half: f32,
}

/// What of the setup other than its bodies moves a domain's air.
#[derive(Default)]
pub(crate) struct Matter {
    sheets: Vec<Sheet>,
    /// Each colliding particle system's radius, metres.
    particles: Vec<(ParticleSystemId, f32)>,
    /// m³ each material point stands for.
    mpms: Vec<(MpmId, f32)>,
    /// The liquids (each frame says its own particle volume).
    flips: Vec<FlipId>,
}

/// A voxel of air with points in it that don't fill it: its faces are
/// drawn towards `velocity`, at `share` (0–1, how full it is against
/// [`FULL`]) of [`STIR_RATE`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stir {
    pub cell: usize,
    pub share: f32,
    pub velocity: [f32; 3],
}

/// Where a point was `back` seconds before its frame.
fn back_at(p: Vec3, v: Vec3, back: f32) -> [f32; 3] {
    [0, 1, 2].map(|a| p[a] - v[a] * back)
}

impl Matter {
    /// What of `setup` moves the air of domain `domain`: cloth, particles
    /// and material points that collide, and the liquids, less what the
    /// domain's sources follow.
    pub fn new(setup: &SimSetup, domain: &SmokeDesc) -> Matter {
        let followed = |is: &dyn Fn(&SmokeFrom) -> bool| {
            (domain.sources.iter()).any(|s| s.from.as_ref().is_some_and(is))
        };
        let sheets = (setup.cloths.iter())
            .filter(|c| c.collide)
            .filter(|c| {
                !followed(&|f| matches!(f, SmokeFrom::Cloth { cloth, .. } if *cloth == c.id))
            })
            .map(|c| Sheet {
                cloth: c.id,
                triangles: c.triangles.clone(),
                lines: c.lines.clone(),
                half: 0.5 * c.thickness.max(0.0),
            })
            .collect();
        let particles = (setup.particles.iter())
            .filter(|s| s.collide)
            .filter(|s| {
                !followed(&|f| matches!(f, SmokeFrom::Particles { system, .. } if *system == s.id))
            })
            .map(|s| (s.id, s.radius.max(0.0)))
            .collect();
        let mpms = (setup.mpms.iter())
            .filter(|m| m.collide)
            .filter(|m| {
                !followed(&|f| matches!(f, SmokeFrom::Material { mpm, .. } if *mpm == m.id))
            })
            .map(|m| (m.id, m.spacing.powi(3)))
            .collect();
        let flips = (setup.flips.iter())
            .map(|f| f.id)
            .filter(|&id| {
                !followed(&|f| matches!(f, SmokeFrom::Liquid { flip, .. } if *flip == id))
            })
            .collect();
        Matter {
            sheets,
            particles,
            mpms,
            flips,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
            && self.particles.is_empty()
            && self.mpms.is_empty()
            && self.flips.is_empty()
    }

    /// Marks the voxels of grid `d` that the matter of `now` fills at
    /// `back` seconds before that frame as solid with its velocity, and
    /// gives the voxels it only stirs. Voxels a body already holds stay
    /// the body's.
    pub fn mark(&self, d: &Dims, now: &FrameState, back: f32, out: &mut Solids) -> Vec<Stir> {
        let held = out.solid.clone();
        let mut mark = |c: usize, v: [f32; 3]| {
            if !held[c] {
                out.solid[c] = true;
                out.velocity[c] = v;
            }
        };
        for sheet in &self.sheets {
            if let Some(frame) = now.cloths.iter().find(|f| f.cloth == sheet.cloth) {
                mark_sheet(d, sheet, frame, back, &mut mark);
            }
        }
        let mut fill = Fill::new(d);
        for &(id, radius) in &self.particles {
            let Some(p) = now.particles.iter().find(|p| p.system == id) else {
                continue;
            };
            for i in 0..p.len() {
                let r = radius * p.scales[i];
                if r <= 0.0 {
                    continue;
                }
                let at = back_at(p.positions[i], p.velocities[i], back);
                if 2.0 * r >= BALL * d.dx {
                    mark_ball(d, at, r, p.velocities[i], &mut mark);
                } else {
                    let volume = 4.0 / 3.0 * std::f32::consts::PI * r * r * r;
                    fill.add(at, volume, p.velocities[i]);
                }
            }
        }
        for &(id, volume) in &self.mpms {
            let Some(m) = now.mpms.iter().find(|m| m.mpm == id) else {
                continue;
            };
            for (p, v) in m.positions.iter().zip(&m.velocities) {
                fill.add(back_at(*p, *v, back), volume, *v);
            }
        }
        for f in now.flips.iter().filter(|f| self.flips.contains(&f.flip)) {
            for (p, v) in f.positions.iter().zip(&f.velocities) {
                fill.add(back_at(*p, *v, back), f.particle_volume, *v);
            }
        }
        fill.finish(&mut mark)
    }
}

/// Marks the voxels within the sheet's half thickness and [`SHELL`] of
/// its triangles and segments, with its velocity there.
fn mark_sheet(
    d: &Dims,
    sheet: &Sheet,
    frame: &ClothFrame,
    back: f32,
    mark: &mut impl FnMut(usize, [f32; 3]),
) {
    let n = frame.positions.len();
    let removed = frame.removed();
    let gone = |points: &[u32]| {
        points.iter().any(|&i| {
            let i = i as usize;
            i >= n || removed.get(i).copied().unwrap_or(false)
        }) || on_torn(points, &frame.torn)
    };
    let reach = sheet.half + SHELL * d.dx;
    let at = |i: u32| {
        let i = i as usize;
        back_at(frame.positions[i], frame.velocities[i], back)
    };
    let speed = |i: u32| frame.velocities[i as usize];
    for tri in sheet.triangles.iter().filter(|t| !gone(&t[..])) {
        let corners = tri.map(at);
        let speeds = tri.map(speed);
        let Some(range) = around(d, &corners, reach) else {
            continue;
        };
        for_cells(d, range, |cell, p| {
            let (q, w) = closest_on_triangle(p, corners);
            if dist(p, q) <= reach {
                mark(cell, mix3(speeds, w));
            }
        });
    }
    for line in sheet.lines.iter().filter(|l| !gone(&l[..])) {
        let ends = line.map(at);
        let speeds = line.map(speed);
        let Some(range) = around(d, &ends, reach) else {
            continue;
        };
        for_cells(d, range, |cell, p| {
            let s = closest_on_segment(p, ends[0], ends[1]);
            let q = lerp(ends[0], ends[1], s);
            if dist(p, q) <= reach {
                mark(cell, lerp(speeds[0], speeds[1], s));
            }
        });
    }
}

/// Marks the voxels whose centres a ball holds, with its velocity.
fn mark_ball(
    d: &Dims,
    centre: [f32; 3],
    radius: f32,
    velocity: Vec3,
    mark: &mut impl FnMut(usize, [f32; 3]),
) {
    let Some(range) = around(d, &[centre], radius) else {
        return;
    };
    for_cells(d, range, |cell, p| {
        if dist(p, centre) <= radius {
            mark(cell, velocity);
        }
    });
}

/// The voxels whose centres lie within `reach` of the box round `points`.
fn around(d: &Dims, points: &[[f32; 3]], reach: f32) -> Option<[(usize, usize); 3]> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in points {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a] - reach);
            hi[a] = hi[a].max(p[a] + reach);
        }
    }
    cell_range(d, lo, hi)
}

/// Points' volume and momentum per voxel.
struct Fill<'a> {
    d: &'a Dims,
    /// Per voxel touched: its volume, and volume times velocity.
    cells: Vec<(usize, f32, [f32; 3])>,
    /// Voxel to its place in `cells` (`usize::MAX`: none yet).
    slot: Vec<usize>,
}

impl<'a> Fill<'a> {
    fn new(d: &'a Dims) -> Fill<'a> {
        Fill {
            d,
            cells: Vec::new(),
            slot: Vec::new(),
        }
    }

    /// A point of `volume` m³ moving at `velocity` at `at`.
    fn add(&mut self, at: [f32; 3], volume: f32, velocity: Vec3) {
        // Also refuses NaN.
        if volume.is_nan() || volume <= 0.0 {
            return;
        }
        let d = self.d;
        let mut ijk = [0usize; 3];
        for a in 0..3 {
            let f = ((at[a] - d.origin[a]) / d.dx).floor();
            if !(f >= 0.0 && f < d.n[a] as f32) {
                return;
            }
            ijk[a] = f as usize;
        }
        if self.slot.is_empty() {
            self.slot = vec![usize::MAX; d.cells()];
        }
        let c = d.cell(ijk[0], ijk[1], ijk[2]);
        if self.slot[c] == usize::MAX {
            self.slot[c] = self.cells.len();
            self.cells.push((c, 0.0, [0.0; 3]));
        }
        let entry = &mut self.cells[self.slot[c]];
        entry.1 += volume;
        for (sum, v) in entry.2.iter_mut().zip(velocity) {
            *sum += volume * v;
        }
    }

    /// Marks the voxels at least [`FULL`] and gives the rest as stirs, in
    /// voxel order.
    fn finish(mut self, mark: &mut impl FnMut(usize, [f32; 3])) -> Vec<Stir> {
        let voxel = self.d.dx * self.d.dx * self.d.dx;
        self.cells.sort_unstable_by_key(|c| c.0);
        let mut stirs = Vec::new();
        for (cell, volume, momentum) in self.cells {
            let velocity = momentum.map(|m| m / volume);
            let full = volume / voxel;
            if full >= FULL {
                mark(cell, velocity);
            } else {
                stirs.push(Stir {
                    cell,
                    share: full / FULL,
                    velocity,
                });
            }
        }
        stirs
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let s = sub(a, b);
    dot(s, s).sqrt()
}

fn lerp(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * s)
}

fn mix3(v: [[f32; 3]; 3], w: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| v[0][k] * w[0] + v[1][k] * w[1] + v[2][k] * w[2])
}

/// How far along `a` to `b` (0–1) the point closest to `p` is.
fn closest_on_segment(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = sub(b, a);
    let len = dot(ab, ab);
    if len <= TINY {
        return 0.0;
    }
    (dot(sub(p, a), ab) / len).clamp(0.0, 1.0)
}

/// The point of triangle `t` closest to `p`, and its barycentric weights
/// (Ericson, Real-Time Collision Detection, 5.1.5).
pub(crate) fn closest_on_triangle(p: [f32; 3], t: [[f32; 3]; 3]) -> ([f32; 3], [f32; 3]) {
    let [a, b, c] = t;
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (lerp(a, b, v), [1.0 - v, v, 0.0]);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (lerp(a, c, w), [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (lerp(b, c, w), [0.0, 1.0 - w, w]);
    }
    let sum = va + vb + vc;
    if sum.abs() <= TINY {
        // A degenerate triangle: its first corner.
        return (a, [1.0, 0.0, 0.0]);
    }
    let v = vb / sum;
    let w = vc / sum;
    let q = [0, 1, 2].map(|k| a[k] + ab[k] * v + ac[k] * w);
    (q, [1.0 - v - w, v, w])
}

/// Draws the faces of each stirred voxel towards its points' velocity
/// for `h` seconds. Solid voxels are left to the projection.
pub(crate) fn stir(d: &Dims, stirs: &[Stir], solid: &[bool], h: f32, faces: [&mut Vec<f32>; 3]) {
    let n = d.n;
    let [u, v, w] = faces;
    for s in stirs.iter().filter(|s| !solid[s.cell]) {
        let c = s.cell;
        let pull = 1.0 - (-s.share * STIR_RATE * h).exp();
        let [i, j, k] = d.ijk(c);
        let fu = i + (n[0] + 1) * (j + n[1] * k);
        let fv = i + n[0] * (j + (n[1] + 1) * k);
        let pairs = [
            (&mut *u, [fu, fu + 1]),
            (&mut *v, [fv, fv + n[0]]),
            (&mut *w, [c, c + n[0] * n[1]]),
        ];
        for (a, (field, at)) in pairs.into_iter().enumerate() {
            for f in at {
                field[f] += (s.velocity[a] - field[f]) * pull;
            }
        }
    }
}
