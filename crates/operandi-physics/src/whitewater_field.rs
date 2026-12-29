//! The liquid of one frame on a grid, as whitewater reads it
//! (whitewater.rs): how much liquid each voxel holds and how it moves,
//! how many voxels it is to the surface, and the three values that say
//! where whitewater is made.
//!
//! The grid is built from the frame alone (its particles and, under a
//! narrow band, its deep voxels), over the box the liquid is in. So
//! whitewater needs nothing of the liquid's own solver, and a cached
//! frame is enough. Bodies are asked about per voxel: a voxel whose
//! centre is in one is a wall, like the voxels outside the domain.

use rayon::prelude::*;

use crate::flip::FlipFrame;
use crate::setup::Vec3;

/// Voxels of air kept around the liquid's box.
const PAD: i64 = 3;
/// How far from the surface voxels are counted, in voxels; past it a
/// voxel is `REACH + 1` in or out.
pub(crate) const REACH: i8 = 3;
/// A voxel with this share of a full voxel's particles is liquid.
const LIQUID: f32 = 0.25;
/// No grid past this many voxels (4 GB of fields): the frame then gives
/// no field, and no whitewater is made or carried by the liquid.
const MAX_VOXELS: usize = 1 << 28;
/// The level of a voxel outside the liquid's domain or inside a body.
/// It is neither liquid nor air: liquid at the floor of a tank or
/// against a body is not at a surface.
const WALL: i8 = i8::MIN;

/// True for a world point inside a body.
pub(crate) type Inside<'a> = dyn Fn(Vec3) -> bool + Sync + 'a;
/// A liquid voxel's value counts for a wave crest only when it moves
/// this much along its surface normal (Ihmsen et al. 2012).
const ALONG_NORMAL: f32 = 0.6;

/// What a liquid voxel adds to whitewater.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Potentials {
    /// m/s: how hard the liquid around it runs into it (it traps air).
    pub trapped_air: f32,
    /// How sharply the surface bends outward there while moving outward
    /// (a wave crest); 0 inside the liquid.
    pub wave_crest: f32,
    /// m/s: the liquid's speed there.
    pub speed: f32,
}

pub(crate) struct LiquidField {
    /// World place of the lattice's point (0, 0, 0); the voxels are the
    /// lattice's cells.
    anchor: Vec3,
    /// The lattice cell that is voxel (0, 0, 0).
    base: [i64; 3],
    dx: f32,
    n: [usize; 3],
    /// Liquid in each voxel, 0 to 1, x fastest.
    fill: Vec<f32>,
    /// m/s: the liquid's mean velocity in each voxel.
    velocity: Vec<Vec3>,
    /// Where the liquid in each voxel is on average: on its side of a
    /// thin wall through the voxel.
    centre: Vec<Vec3>,
    /// Voxels to the surface: 1 for liquid that touches air, 2 behind
    /// it and so on; -1 for air that touches liquid, -2 behind it;
    /// `WALL` outside the domain and inside a body.
    level: Vec<i8>,
    /// The surface's outward unit normal in the liquid voxels that touch
    /// air; zero elsewhere.
    normal: Vec<Vec3>,
}

/// The 26 voxels around one, as offsets.
fn around() -> impl Iterator<Item = [i64; 3]> {
    (-1..=1i64)
        .flat_map(|z| (-1..=1i64).flat_map(move |y| (-1..=1i64).map(move |x| [x, y, z])))
        .filter(|o| *o != [0; 3])
}

fn length(v: Vec3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl LiquidField {
    /// The field of `frame` in a domain from `bounds[0]` to `bounds[1]`,
    /// around the bodies `bodies` tells of; `None` without liquid, or
    /// when its box is too big for a grid.
    pub fn new(
        frame: &FlipFrame,
        bounds: [Vec3; 2],
        bodies: Option<&Inside<'_>>,
    ) -> Option<LiquidField> {
        let dx = frame.voxel_size;
        if dx.is_nan() || dx <= 0.0 {
            return None;
        }
        // The liquid's own grid, where the frame names it: a deep voxel
        // then is exactly one voxel here.
        let gridded = frame.grid_size.iter().all(|&n| n > 0);
        let anchor = if gridded { frame.grid_origin } else { [0.0; 3] };
        let cell = |p: Vec3| [0, 1, 2].map(|a| ((p[a] - anchor[a]) / dx).floor() as i64);
        let finite = |p: &Vec3| p.iter().all(|c| c.is_finite());
        let deep = frame.interior.iter().map(|c| frame.interior_centre(c));
        let points = frame.positions.iter().copied().chain(deep);
        let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
        for p in points.filter(finite) {
            let c = cell(p);
            for a in 0..3 {
                lo[a] = lo[a].min(c[a]);
                hi[a] = hi[a].max(c[a]);
            }
        }
        if lo[0] > hi[0] {
            return None;
        }
        let base = lo.map(|l| l - PAD);
        let mut n = [0usize; 3];
        for a in 0..3 {
            n[a] = usize::try_from(hi[a] - lo[a] + 1 + 2 * PAD).ok()?;
        }
        let voxels = n[0].checked_mul(n[1])?.checked_mul(n[2])?;
        if voxels > MAX_VOXELS {
            return None;
        }
        let mut field = LiquidField {
            anchor,
            base,
            dx,
            n,
            fill: vec![0.0; voxels],
            velocity: vec![[0.0; 3]; voxels],
            centre: vec![[0.0; 3]; voxels],
            level: Vec::new(),
            normal: Vec::new(),
        };
        field.gather(frame, finite);
        let wall = field.walls(bounds, bodies);
        field.level = field.levels(&wall);
        field.normal = field.normals();
        Some(field)
    }

    /// Fills `fill` and `velocity` from the frame's particles and deep
    /// voxels.
    fn gather(&mut self, frame: &FlipFrame, finite: impl Fn(&Vec3) -> bool) {
        let full = if frame.particle_volume > 0.0 {
            (self.dx.powi(3) / frame.particle_volume).max(1.0)
        } else {
            8.0
        };
        for (p, v) in frame.positions.iter().zip(&frame.velocities) {
            if !finite(p) || !finite(v) {
                continue;
            }
            let Some(i) = self.voxel_of(*p) else {
                continue;
            };
            self.fill[i] += 1.0;
            for (sum, x) in self.velocity[i].iter_mut().zip(v) {
                *sum += x;
            }
            for (sum, x) in self.centre[i].iter_mut().zip(p) {
                *sum += x;
            }
        }
        let sums = self
            .fill
            .iter_mut()
            .zip(&mut self.velocity)
            .zip(&mut self.centre);
        for ((count, v), at) in sums {
            if *count > 0.0 {
                *v = v.map(|c| c / *count);
                *at = at.map(|c| c / *count);
                *count = (*count / full).min(1.0);
            }
        }
        for c in &frame.interior {
            let at = frame.interior_centre(c);
            let Some(i) = self.voxel_of(at) else {
                continue;
            };
            if self.fill[i] == 0.0 {
                self.velocity[i] = c.velocity;
                self.centre[i] = at;
            }
            self.fill[i] = 1.0;
        }
    }

    fn index(&self, c: [usize; 3]) -> usize {
        c[0] + self.n[0] * (c[1] + self.n[1] * c[2])
    }

    /// The voxel `p` is in, when the grid has it.
    pub(crate) fn voxel_of(&self, p: Vec3) -> Option<usize> {
        let mut c = [0usize; 3];
        for a in 0..3 {
            let at = ((p[a] - self.anchor[a]) / self.dx).floor() as i64 - self.base[a];
            c[a] = usize::try_from(at).ok().filter(|&i| i < self.n[a])?;
        }
        Some(self.index(c))
    }

    /// The voxel `offset` away from `c`, when the grid has it.
    fn beside(&self, c: [usize; 3], offset: [i64; 3]) -> Option<usize> {
        let mut to = [0usize; 3];
        for a in 0..3 {
            let at = c[a] as i64 + offset[a];
            to[a] = usize::try_from(at).ok().filter(|&i| i < self.n[a])?;
        }
        Some(self.index(to))
    }

    fn is_liquid(&self, i: usize) -> bool {
        self.fill[i] >= LIQUID
    }

    /// Where voxel `i` is in the grid.
    fn place(&self, i: usize) -> [usize; 3] {
        let slab = self.n[0] * self.n[1];
        [i % self.n[0], (i % slab) / self.n[0], i / slab]
    }

    /// The voxels whose centre is outside `bounds` or inside a body. A
    /// voxel in a body holds no liquid: what the frame has there is the
    /// rest of a voxel the body's side runs through.
    fn walls(&mut self, bounds: [Vec3; 2], bodies: Option<&Inside<'_>>) -> Vec<bool> {
        let centre = |i: usize| self.corner(self.place(i)).map(|low| low + 0.5 * self.dx);
        let wall: Vec<bool> = (0..self.fill.len())
            .into_par_iter()
            .map(|i| {
                let c = centre(i);
                let outside = (0..3).any(|a| c[a] < bounds[0][a] || c[a] > bounds[1][a]);
                outside || bodies.is_some_and(|inside| inside(c))
            })
            .collect();
        if bodies.is_some() {
            for (i, _) in wall.iter().enumerate().filter(|w| *w.1) {
                self.fill[i] = 0.0;
                self.velocity[i] = [0.0; 3];
            }
        }
        wall
    }

    /// Each voxel's distance to the surface in voxels, counted through
    /// the six voxels that share a face with it; `WALL` for the voxels
    /// `wall` names.
    fn levels(&self, wall: &[bool]) -> Vec<i8> {
        const FACES: [[i64; 3]; 6] = [
            [-1, 0, 0],
            [1, 0, 0],
            [0, -1, 0],
            [0, 1, 0],
            [0, 0, -1],
            [0, 0, 1],
        ];
        let place = |i: usize| self.place(i);
        let mut level: Vec<i8> = wall.iter().map(|&w| if w { WALL } else { 0 }).collect();
        for step in 1..=REACH {
            let before = level.clone();
            level.par_iter_mut().enumerate().for_each(|(i, value)| {
                if before[i] != 0 {
                    return;
                }
                let liquid = self.is_liquid(i);
                let sign: i8 = if liquid { 1 } else { -1 };
                // The first step looks for the other side, the later
                // ones for the step before. Past the grid is air.
                let reached = FACES.iter().any(|&f| match self.beside(place(i), f) {
                    Some(j) if before[j] == WALL => false,
                    Some(j) if step == 1 => self.is_liquid(j) != liquid,
                    Some(j) => before[j] == sign * (step - 1),
                    None => step == 1 && liquid,
                });
                if reached {
                    *value = sign * step;
                }
            });
        }
        for (i, value) in level.iter_mut().enumerate() {
            if *value == 0 {
                *value = if self.is_liquid(i) {
                    REACH + 1
                } else {
                    -REACH - 1
                };
            }
        }
        level
    }

    /// The outward normal of each liquid voxel at the surface: away from
    /// where the 26 voxels around it hold more liquid.
    fn normals(&self) -> Vec<Vec3> {
        let slab = self.n[0] * self.n[1];
        let mut normal = vec![[0.0f32; 3]; self.fill.len()];
        normal
            .par_chunks_mut(slab)
            .enumerate()
            .for_each(|(z, out)| {
                for (at, value) in out.iter_mut().enumerate() {
                    if self.level[z * slab + at] != 1 {
                        continue;
                    }
                    let c = [at % self.n[0], at / self.n[0], z];
                    let mut inward = [0.0f32; 3];
                    for o in around() {
                        let Some(j) = self.beside(c, o) else {
                            continue;
                        };
                        let far = o.map(|x| x as f32);
                        let weight = self.fill[j] / dot(far, far);
                        for a in 0..3 {
                            inward[a] += weight * far[a];
                        }
                    }
                    let size = length(inward);
                    if size > 1.0e-6 {
                        *value = inward.map(|x| -x / size);
                    }
                }
            });
        normal
    }

    pub fn voxel_size(&self) -> f32 {
        self.dx
    }

    /// The liquid voxels in order, each with where it is in the grid.
    pub fn liquid_voxels(&self) -> impl ParallelIterator<Item = (usize, [usize; 3])> + '_ {
        let slab = self.n[0] * self.n[1];
        (0..self.fill.len()).into_par_iter().filter_map(move |i| {
            let at = i % slab;
            (self.is_liquid(i)).then_some((i, [at % self.n[0], at / self.n[0], i / slab]))
        })
    }

    /// A number for voxel `c` that stays the same while the liquid's box
    /// grows or moves: its place on the lattice.
    pub fn lattice_key(&self, c: [usize; 3]) -> [u64; 3] {
        [0, 1, 2].map(|a| (self.base[a] + c[a] as i64) as u64)
    }

    /// The low corner of voxel `c` in the world.
    pub fn corner(&self, c: [usize; 3]) -> Vec3 {
        [0, 1, 2].map(|a| self.anchor[a] + (self.base[a] + c[a] as i64) as f32 * self.dx)
    }

    /// Where the liquid in voxel `i` is on average.
    pub fn centre(&self, i: usize) -> Vec3 {
        self.centre[i]
    }

    pub fn velocity(&self, i: usize) -> Vec3 {
        self.velocity[i]
    }

    pub fn fill(&self, i: usize) -> f32 {
        self.fill[i]
    }

    /// What liquid voxel `i` at `c` adds to whitewater (Ihmsen et al.
    /// 2012, section 3, with the voxels around it as its neighbours).
    pub fn potentials(&self, i: usize, c: [usize; 3]) -> Potentials {
        let v = self.velocity[i];
        let speed = length(v);
        let n = self.normal[i];
        let (mut trapped_air, mut bend) = (0.0f32, 0.0f32);
        for o in around() {
            let Some(j) = self.beside(c, o).filter(|&j| self.is_liquid(j)) else {
                continue;
            };
            let far = o.map(|x| x as f32);
            let distance = length(far);
            // From 1 at the voxel itself to 0 two voxels away.
            let weight = 1.0 - 0.5 * distance;
            // Velocity and place of this voxel as seen from the other.
            let towards = far.map(|x| -x / distance);
            let relative = [0, 1, 2].map(|a| v[a] - self.velocity[j][a]);
            let closing = length(relative);
            if closing > 1.0e-6 {
                let along = dot(relative, towards) / closing;
                trapped_air += closing * (1.0 - along) * weight;
            }
            // A crest: the other surface voxel lies behind this one's
            // normal, and its normal points elsewhere.
            if self.level[j] == 1 && dot(towards, n) > 0.0 {
                bend += (1.0 - dot(n, self.normal[j])) * weight;
            }
        }
        let outward = speed > 1.0e-6 && dot(v, n) / speed >= ALONG_NORMAL;
        Potentials {
            trapped_air,
            wave_crest: if outward { bend } else { 0.0 },
            speed,
        }
    }

    /// The eight voxels around `p` whose centres it lies between, each
    /// with its share; `None` for a voxel the grid doesn't have.
    fn corners(&self, p: Vec3) -> [(Option<usize>, f32); 8] {
        let mut low = [0i64; 3];
        let mut t = [0.0f32; 3];
        for a in 0..3 {
            let g = (p[a] - self.anchor[a]) / self.dx - self.base[a] as f32 - 0.5;
            let floor = g.floor();
            low[a] = floor as i64;
            t[a] = g - floor;
        }
        let mut out = [(None, 0.0); 8];
        for (k, slot) in out.iter_mut().enumerate() {
            let o = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
            let mut c = [0usize; 3];
            let mut weight = 1.0;
            let mut inside = true;
            for a in 0..3 {
                weight *= if o[a] == 1 { t[a] } else { 1.0 - t[a] };
                match usize::try_from(low[a] + o[a] as i64) {
                    Ok(i) if i < self.n[a] => c[a] = i,
                    _ => inside = false,
                }
            }
            *slot = (inside.then(|| self.index(c)), weight);
        }
        out
    }

    /// How deep `p` is in the liquid, in voxels: 0 at the surface, less
    /// than 0 in the air. Smooth between the voxels' centres, and no
    /// further than `REACH` either way. The voxels outside the domain
    /// and inside bodies are left out of it.
    pub fn depth_at(&self, p: Vec3) -> f32 {
        let far = -f32::from(REACH) - 0.5;
        let (mut depth, mut total) = (0.0f32, 0.0f32);
        for (i, weight) in self.corners(p) {
            let level = match i.map(|i| self.level[i]) {
                Some(WALL) => continue,
                Some(level) => f32::from(level) - 0.5 * f32::from(level.signum()),
                None => far,
            };
            depth += weight * level;
            total += weight;
        }
        if total > 1.0e-6 { depth / total } else { far }
    }

    /// The liquid's velocity at `p`: the mean of the liquid voxels
    /// around it, `None` when none of them holds liquid.
    pub fn velocity_at(&self, p: Vec3) -> Option<Vec3> {
        let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
        for (i, weight) in self.corners(p) {
            let Some(i) = i.filter(|&i| self.is_liquid(i)) else {
                continue;
            };
            total += weight;
            for (sum, x) in sum.iter_mut().zip(self.velocity[i]) {
                *sum += weight * x;
            }
        }
        (total > 1.0e-6).then(|| sum.map(|x| x / total))
    }
}
