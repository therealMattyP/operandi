//! The elasticity of a solid soft body's tetrahedra (`solid.rs`), for both
//! cloth solvers: as an energy in Vertex Block Descent's point sweeps
//! (`solid_extension.rs`'s `vbd_point`) and as XPBD constraints.
//!
//! The material is fixed corotated elasticity (Stomakhin, Howes, Schroeder
//! and Teran 2012): per unit of rest volume
//! `Ψ(F) = μ‖F − R‖² + λ/2 (J − 1)²`, with `F` a tetrahedron's
//! deformation gradient, `R` its rotation (polar decomposition) and `J`
//! its determinant. It is the Jelly material's model (`mpm_material.rs`),
//! has no rest-state or inversion trouble at the strains a soft body sees,
//! and is free of the patent on "stable Neo-Hookean" energies.
//!
//! VBD (Chen et al. 2024) needs each point's force and 3x3 Hessian. A
//! tetrahedron's `J` is linear in any one corner (the matrix determinant
//! lemma), so the volume term's Hessian for a corner is exactly
//! `λ V c cᵀ`, `c = cof(F) g`; the shape term's is taken as `2 μ V |g|² I`
//! (the rotation held fixed, as in as-rigid-as-possible solvers), which is
//! never less than the true one. Both are positive, so the block needs no
//! projection, and the sweep's line search keeps every step downhill.
//!
//! XPBD uses the two constraints of Macklin and Müller 2021 ("A
//! Constraint-based Formulation of Stable Neo-Hookean Materials") with
//! this energy's terms: `C_D = ‖F − R‖` with compliance `1 / (2 μ V)` and
//! `C_H = J − 1` with compliance `1 / (λ V)`.
//!
//! Rotations are found with Müller, Bender, Chentanez and Macklin 2016 ("A
//! Robust Method to Extract the Rotational Part of Deformations"), warm
//! started within a frame and from no turn at each frame's start, so a
//! resumed frame gives the same result. Operandi's own code.

use parry3d::math::{Matrix, Rotation};
use rapier3d::math::Vector;

use crate::solid::SolidDesc;

/// Rotation passes for a tetrahedron at a frame's start, from no turn:
/// enough for a body turned half over within a frame.
const COLD_PASSES: usize = 24;
/// Passes to follow a tetrahedron's rotation after a point moved.
const WARM_PASSES: usize = 2;
/// A VBD Newton step moves a point at most this share of its shortest
/// tetrahedron edge (as `cloth_vbd`'s springs bound theirs).
const REACH: f32 = 0.2;
/// Chebyshev acceleration's spectral radius for VBD's sweeps. On a 1 m
/// bar held at one end (`solid_tests.rs`) 0.9 brought the droop at 8
/// passes from 0.39 m (creeping back far too slowly) to within a factor
/// of two of beam theory; 0.95 overshot to half of it. Provisional.
pub(crate) const CHEBYSHEV_RHO: f32 = 0.9;
/// XPBD passes over the tetrahedra per substep, forward and back.
const XPBD_PASSES: usize = 2;
/// Below this a constraint has no direction.
const TINY: f32 = 1.0e-12;

/// A solid's tetrahedra with what is worked out once from the rest shape.
#[derive(Clone)]
pub(crate) struct SolidTets {
    tets: Vec<[u32; 4]>,
    /// Per tetrahedron and corner, `g`: the deformation gradient is
    /// `Σ x_corner g_cornerᵀ`.
    grads: Vec<[Vector; 4]>,
    /// Rest volumes, m³.
    volume: Vec<f32>,
    mu: f32,
    lambda: f32,
    /// Per tetrahedron, its share of the stiffness (the mean of its
    /// corners' `stiffness` value); empty when all are 1.
    scale: Vec<f32>,
    /// Per point, the tetrahedra it is a corner of (and which corner).
    around: Vec<Vec<(u32, u8)>>,
    /// Per point, how far one Newton step may take it.
    reach: Vec<f32>,
    /// Points in no tetrahedron (the surface sticks out where a
    /// tetrahedron across a concave part was dropped): each rides in the
    /// tetrahedron nearest at rest, with its barycentric weights there.
    followers: Vec<(u32, u32, [f32; 4])>,
    /// Built as a cage (`SolidDesc::cage`): its own points reach past the
    /// mesh.
    cage: bool,
    /// Per point, the volume of the body it stands for (a quarter of each
    /// of its tetrahedra; a cage's scaled down to the mesh's volume): the
    /// liquid it displaces (`cloth_liquid.rs`).
    displaced: Vec<f32>,
}

impl SolidTets {
    /// The tetrahedra `desc.tets` over `points` (the rest shape) of the
    /// mesh `triangles`. Flat ones are left out and inside-out ones turned
    /// round.
    pub(crate) fn new(points: &[Vector], triangles: &[[u32; 3]], desc: &SolidDesc) -> SolidTets {
        let (mu, lambda) = desc.lame();
        let mut tets = Vec::new();
        let mut grads = Vec::new();
        let mut volume = Vec::new();
        for t in &desc.tets {
            let mut t = *t;
            let [a, b, c, d] = t.map(|v| points[v as usize]);
            let mut dm = Matrix::from_cols(b - a, c - a, d - a);
            if dm.determinant() < 0.0 {
                t.swap(1, 2);
                dm = Matrix::from_cols(c - a, b - a, d - a);
            }
            let det = dm.determinant();
            if det <= TINY {
                continue;
            }
            let inv = dm.inverse();
            let (g1, g2, g3) = (inv.row(0), inv.row(1), inv.row(2));
            grads.push([-(g1 + g2 + g3), g1, g2, g3]);
            volume.push(det / 6.0);
            tets.push(t);
        }
        let n = points.len();
        let mut around = vec![Vec::new(); n];
        let mut reach = vec![f32::INFINITY; n];
        for (k, t) in tets.iter().enumerate() {
            for (corner, &v) in t.iter().enumerate() {
                around[v as usize].push((k as u32, corner as u8));
                for &w in t {
                    let length = (points[v as usize] - points[w as usize]).length();
                    if w != v {
                        reach[v as usize] = reach[v as usize].min(REACH * length);
                    }
                }
            }
        }
        let mut solid = SolidTets {
            tets,
            grads,
            volume,
            mu,
            lambda,
            scale: Vec::new(),
            around,
            reach,
            followers: Vec::new(),
            cage: desc.cage,
            displaced: Vec::new(),
        };
        solid.followers = solid.find_followers(points);
        solid.displaced = solid.displaced_volumes(points, triangles);
        solid
    }

    /// Each point's share of the body's volume (`displaced`).
    fn displaced_volumes(&self, points: &[Vector], triangles: &[[u32; 3]]) -> Vec<f32> {
        let mut out = vec![0.0; points.len()];
        for (t, v) in self.tets.iter().zip(&self.volume) {
            for &c in t {
                out[c as usize] += v / 4.0;
            }
        }
        if self.cage {
            let body: f32 = (triangles.iter())
                .map(|t| {
                    let [a, b, c] = t.map(|v| points[v as usize]);
                    a.dot(b.cross(c)) / 6.0
                })
                .sum();
            let cage: f32 = self.volume.iter().sum();
            let share = if cage > 0.0 {
                (body.abs() / cage).min(1.0)
            } else {
                0.0
            };
            out.iter_mut().for_each(|v| *v *= share);
        }
        out
    }

    /// Per point, the volume of the body it stands for (`displaced`).
    pub(crate) fn displaced(&self) -> &[f32] {
        &self.displaced
    }

    /// This solid for one frame of its points' values: each tetrahedron
    /// as stiff as the mean of its corners' `stiffness` (1 as set, 0 lets
    /// go) and as big as the mean of their `restScale`.
    pub(crate) fn driven(&self, stiffness: Option<&[f32]>, rest: Option<&[f32]>) -> SolidTets {
        let mut out = self.clone();
        let mean = |values: &[f32], t: &[u32; 4]| {
            t.iter()
                .map(|&v| values.get(v as usize).copied().unwrap_or(1.0))
                .sum::<f32>()
                / 4.0
        };
        if let Some(stiffness) = stiffness {
            out.scale = self.tets.iter().map(|t| mean(stiffness, t)).collect();
        }
        if let Some(rest) = rest {
            for (k, t) in self.tets.iter().enumerate() {
                let r = mean(rest, t).max(1.0e-3);
                out.grads[k] = self.grads[k].map(|g| g / r);
                out.volume[k] = self.volume[k] * r * r * r;
            }
        }
        out
    }

    /// Tetrahedron `t`'s Lamé parameters.
    fn lame(&self, t: usize) -> (f32, f32) {
        let s = self.scale.get(t).copied().unwrap_or(1.0);
        (self.mu * s, self.lambda * s)
    }

    /// Points that ride in a tetrahedron instead of being simulated.
    #[cfg(test)]
    pub(crate) fn follower_points(&self) -> impl Iterator<Item = u32> + '_ {
        self.followers.iter().map(|f| f.0)
    }

    /// Each tetrahedron's rotation where the points are now, from no turn.
    pub(crate) fn rotations(&self, x: &[Vector]) -> Vec<Rotation> {
        (0..self.tets.len())
            .map(|t| {
                polar(
                    self.deformation(t, x, None),
                    Rotation::IDENTITY,
                    COLD_PASSES,
                )
            })
            .collect()
    }

    /// Whether point `i` is a corner of a tetrahedron.
    pub(crate) fn has_point(&self, i: usize) -> bool {
        self.around.get(i).is_some_and(|a| !a.is_empty())
    }

    /// How far one VBD Newton step may move point `i`.
    pub(crate) fn reach_of(&self, i: usize) -> f32 {
        self.reach[i]
    }

    /// Point `i`'s elastic force (minus the gradient), 3x3 Hessian
    /// (positive semi-definite) and energy share with it at `at`, the
    /// others at `x`, the tetrahedra turned about as `rot`.
    pub(crate) fn block(
        &self,
        rot: &[Rotation],
        i: usize,
        x: &[Vector],
        at: Vector,
    ) -> (Vector, Matrix, f32) {
        let mut force = Vector::ZERO;
        let mut hessian = Matrix::ZERO;
        let mut e = 0.0;
        for &(t, corner) in &self.around[i] {
            let t = t as usize;
            let g = self.grads[t][corner as usize];
            let v = self.volume[t];
            let f = self.deformation(t, x, Some((i, at)));
            let r = Matrix::from_quat(polar(f, rot[t], WARM_PASSES));
            let (energy, p, cof) = self.stress(t, f, r);
            let (mu, lambda) = self.lame(t);
            e += v * energy;
            force -= (p * g) * v;
            let c = cof * g;
            hessian += Matrix::IDENTITY * (2.0 * mu * v * g.length_squared());
            hessian += outer(c, c) * (lambda * v);
        }
        (force, hessian, e)
    }

    /// Follows the rotations of point `i`'s tetrahedra after it moved.
    pub(crate) fn turned(&self, rot: &mut [Rotation], i: usize, x: &[Vector]) {
        for &(t, _) in &self.around[i] {
            let t = t as usize;
            let f = self.deformation(t, x, None);
            rot[t] = polar(f, rot[t], WARM_PASSES);
        }
    }

    /// Each point's share of its tetrahedra's rest volume (a quarter of
    /// each), m³, for `n` points.
    pub(crate) fn point_volumes(&self, n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n];
        for (t, v) in self.tets.iter().zip(&self.volume) {
            for &c in t {
                if let Some(o) = out.get_mut(c as usize) {
                    *o += v / 4.0;
                }
            }
        }
        out
    }

    /// Every tetrahedron edge once, lower point first.
    pub(crate) fn edge_pairs(&self) -> impl Iterator<Item = (u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for t in &self.tets {
            for a in 0..4 {
                for b in a + 1..4 {
                    out.push((t[a].min(t[b]), t[a].max(t[b])));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter()
    }

    /// Whether a point `gone` is true for is a corner of a tetrahedron.
    pub(crate) fn touches(&self, gone: &dyn Fn(u32) -> bool) -> bool {
        self.tets.iter().flatten().any(|&v| gone(v))
    }

    /// These tetrahedra without those that have a corner `gone` is true
    /// for (burnt away). Riders and displaced volumes stay as they were.
    pub(crate) fn without(&self, gone: &dyn Fn(u32) -> bool) -> SolidTets {
        let mut out = self.clone();
        let keep: Vec<bool> = self
            .tets
            .iter()
            .map(|t| !t.iter().any(|&v| gone(v)))
            .collect();
        out.tets = kept(&self.tets, &keep);
        out.grads = kept(&self.grads, &keep);
        out.volume = kept(&self.volume, &keep);
        if !self.scale.is_empty() {
            out.scale = kept(&self.scale, &keep);
        }
        out.around = vec![Vec::new(); self.around.len()];
        for (k, t) in out.tets.iter().enumerate() {
            for (corner, &v) in t.iter().enumerate() {
                out.around[v as usize].push((k as u32, corner as u8));
            }
        }
        out
    }

    /// Whether point `i` is one of a cage's own points (a corner of its
    /// cubes, not a point of the mesh).
    pub(crate) fn cage_point(&self, i: usize) -> bool {
        self.cage && self.around.get(i).is_some_and(|a| !a.is_empty())
    }

    /// Each follower: its point, the four points of its tetrahedron and
    /// its weights there.
    pub(crate) fn riders(&self) -> impl Iterator<Item = (usize, [usize; 4], [f32; 4])> + '_ {
        (self.followers.iter())
            .map(|&(p, t, w)| (p as usize, self.tets[t as usize].map(|v| v as usize), w))
    }

    /// Tetrahedron `t`'s deformation gradient, with point `moved.0` at
    /// `moved.1` if given.
    fn deformation(&self, t: usize, x: &[Vector], moved: Option<(usize, Vector)>) -> Matrix {
        let at = |v: u32| match moved {
            Some((i, p)) if i == v as usize => p,
            _ => x[v as usize],
        };
        let mut f = Matrix::ZERO;
        for (k, &v) in self.tets[t].iter().enumerate() {
            f += outer(at(v), self.grads[t][k]);
        }
        f
    }

    /// Tetrahedron `t`'s energy density, first Piola-Kirchhoff stress and
    /// the cofactor of `F`.
    fn stress(&self, t: usize, f: Matrix, r: Matrix) -> (f32, Matrix, Matrix) {
        let (mu, lambda) = self.lame(t);
        let cof = cofactor(f);
        let j = f.determinant();
        let shape = f - r;
        let e = mu * frobenius2(shape) + 0.5 * lambda * (j - 1.0) * (j - 1.0);
        let p = shape * (2.0 * mu) + cof * (lambda * (j - 1.0));
        (e, p, cof)
    }

    /// For each point in no tetrahedron, the tetrahedron that comes
    /// nearest to holding it at rest and its weights there.
    fn find_followers(&self, points: &[Vector]) -> Vec<(u32, u32, [f32; 4])> {
        let free: Vec<usize> = (0..self.around.len())
            .filter(|&p| self.around[p].is_empty())
            .collect();
        if self.tets.is_empty() || free.is_empty() {
            return Vec::new();
        }
        let weights = |t: usize, q: Vector| {
            let a = points[self.tets[t][0] as usize];
            let [w1, w2, w3] = [1, 2, 3].map(|k| self.grads[t][k].dot(q - a));
            [1.0 - w1 - w2 - w3, w1, w2, w3]
        };
        let worst = |w: &[f32; 4]| w.iter().copied().fold(f32::INFINITY, f32::min);
        let pick = |q: Vector, tets: &mut dyn Iterator<Item = usize>| {
            tets.map(|t| (t, weights(t, q)))
                .max_by(|a, b| worst(&a.1).total_cmp(&worst(&b.1)))
        };
        let grid = TetGrid::new(&self.tets, points);
        let mut out = Vec::new();
        for p in free {
            let q = points[p];
            // The tetrahedra round the point first; all of them when none
            // there holds it (a point outside every one).
            let near = pick(q, &mut grid.near(q).iter().map(|&t| t as usize));
            let best = match near {
                Some(b) if worst(&b.1) >= -HOLDS => Some(b),
                _ => pick(q, &mut (0..self.tets.len())),
            };
            if let Some((t, w)) = best {
                out.push((p as u32, t as u32, w));
            }
        }
        out
    }

    /// XPBD: `XPBD_PASSES` passes over the tetrahedra, forward and back,
    /// each tetrahedron's shape constraint and then its volume constraint,
    /// over a substep of `h` seconds.
    pub(crate) fn project(&self, rot: &mut [Rotation], w: &[f32], h: f32, x: &mut [Vector]) {
        let count = self.tets.len();
        let mut multipliers = vec![[0.0f32; 2]; count];
        for pass in 0..XPBD_PASSES {
            for k in 0..count {
                let t = if pass % 2 == 0 { k } else { count - 1 - k };
                self.project_one(t, rot, (w, h), &mut multipliers[t], x);
            }
        }
    }

    fn project_one(
        &self,
        t: usize,
        rot: &mut [Rotation],
        (w, h): (&[f32], f32),
        multipliers: &mut [f32; 2],
        x: &mut [Vector],
    ) {
        let corners = self.tets[t];
        let v = self.volume[t];
        let g = self.grads[t];
        let (mu, lambda) = self.lame(t);
        for (c, stiffness) in [(0, 2.0 * mu), (1, lambda)] {
            if stiffness <= 0.0 {
                continue;
            }
            let f = self.deformation(t, x, None);
            rot[t] = polar(f, rot[t], WARM_PASSES);
            // The constraint's value and its gradient matrix: ∂C/∂x_k = G g_k.
            let (value, gradient) = if c == 0 {
                let shape = f - Matrix::from_quat(rot[t]);
                let norm = frobenius2(shape).sqrt();
                if norm <= TINY {
                    continue;
                }
                (norm, shape * (1.0 / norm))
            } else {
                (f.determinant() - 1.0, cofactor(f))
            };
            let grads = g.map(|gk| gradient * gk);
            let weight: f32 = (0..4)
                .map(|k| w[corners[k] as usize] * grads[k].length_squared())
                .sum();
            let alpha = 1.0 / (stiffness * v * h * h);
            if weight + alpha <= TINY {
                continue;
            }
            let delta = (-value - alpha * multipliers[c]) / (weight + alpha);
            multipliers[c] += delta;
            for k in 0..4 {
                let p = corners[k] as usize;
                x[p] += grads[k] * (w[p] * delta);
            }
        }
    }
}

/// How far outside a tetrahedron (in barycentric weight) a point may be
/// and still count as held by it, for round-off.
const HOLDS: f32 = 1.0e-4;

/// Tetrahedra in cells about one tetrahedron edge across, by their boxes,
/// to find the one holding a point quickly.
struct TetGrid {
    cell: f32,
    cells: std::collections::HashMap<[i32; 3], Vec<u32>>,
}

impl TetGrid {
    fn new(tets: &[[u32; 4]], points: &[Vector]) -> TetGrid {
        let edge = |t: &[u32; 4]| (points[t[0] as usize] - points[t[1] as usize]).length();
        let mean = tets.iter().map(edge).sum::<f32>() / tets.len() as f32;
        let mut grid = TetGrid {
            cell: mean.max(1.0e-6),
            cells: Default::default(),
        };
        for (k, t) in tets.iter().enumerate() {
            let corners = t.map(|v| points[v as usize]);
            let lo = corners
                .iter()
                .fold(Vector::splat(f32::INFINITY), |a, b| a.min(*b));
            let hi = corners
                .iter()
                .fold(Vector::splat(f32::NEG_INFINITY), |a, b| a.max(*b));
            let (lo, hi) = (grid.key(lo), grid.key(hi));
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        grid.cells.entry([x, y, z]).or_default().push(k as u32);
                    }
                }
            }
        }
        grid
    }

    fn key(&self, q: Vector) -> [i32; 3] {
        (q / self.cell).floor().to_array().map(|v| v as i32)
    }

    fn near(&self, q: Vector) -> &[u32] {
        self.cells.get(&self.key(q)).map_or(&[], Vec::as_slice)
    }
}

/// The entries of `all` where `keep` is true.
fn kept<T: Copy>(all: &[T], keep: &[bool]) -> Vec<T> {
    all.iter()
        .zip(keep)
        .filter(|k| *k.1)
        .map(|k| *k.0)
        .collect()
}

/// The rotation nearest `a`, from `q` (Müller et al. 2016).
fn polar(a: Matrix, mut q: Rotation, passes: usize) -> Rotation {
    for _ in 0..passes {
        let r = Matrix::from_quat(q);
        let omega = (r.x_axis.cross(a.x_axis)
            + r.y_axis.cross(a.y_axis)
            + r.z_axis.cross(a.z_axis))
            / ((r.x_axis.dot(a.x_axis) + r.y_axis.dot(a.y_axis) + r.z_axis.dot(a.z_axis)).abs()
                + 1.0e-9);
        let w = omega.length();
        if w < 1.0e-9 {
            break;
        }
        q = (Rotation::from_axis_angle(omega / w, w) * q).normalize();
    }
    q
}

/// `∂ det F / ∂F`: columns `f1 × f2`, `f2 × f0`, `f0 × f1`.
fn cofactor(f: Matrix) -> Matrix {
    Matrix::from_cols(
        f.y_axis.cross(f.z_axis),
        f.z_axis.cross(f.x_axis),
        f.x_axis.cross(f.y_axis),
    )
}

fn frobenius2(m: Matrix) -> f32 {
    m.x_axis.length_squared() + m.y_axis.length_squared() + m.z_axis.length_squared()
}

/// `u vᵀ`.
fn outer(u: Vector, v: Vector) -> Matrix {
    Matrix::from_cols(u * v.x, u * v.y, u * v.z)
}
