//! Vertex Block Descent for cloth (Chen, Macklin, Haas et al. 2024,
//! "Vertex Block Descent", ACM TOG 43(4)): each substep minimises the
//! implicit Euler energy, the inertia term plus the elastic energy of the
//! stretch and bend springs, by visiting one point at a time and taking a
//! Newton step on its 3x3 block with the others held fixed.
//!
//! Unlike XPBD's projections, the result converges to the implicit Euler
//! step as the passes go up, so stiff cloth stays stiff without more
//! substeps, and every step lowers the energy (the spring Hessians are
//! kept positive semi-definite), so it can't blow up. Points are visited
//! in index order, Gauss-Seidel, so a run is the same bit for bit every
//! time; the paper's graph colouring only matters for running in
//! parallel. Collisions, pins and the other constraints stay as with XPBD
//! (`cloth_world.rs`) and run after the descent each substep.
//!
//! Operandi's own code, written from the paper; the springs are the same
//! stretch and bend pairs XPBD uses, with stiffness 1 / compliance.

use parry3d::math::Matrix;
use rapier3d::math::Vector;

use crate::cloth_extension::Frames;

/// Below this compliance (m/N) a spring counts as this stiff: "doesn't
/// stretch" is a very stiff spring, not an infinite one. Stiffer than
/// 10⁴ N/m, the sweeps in f32 grew unstable on a cloth folding over a
/// box edge (energy gained from round-off), while at 10⁴ a draped cloth
/// stretched about 1 % (`cloth_vbd_tests.rs`). Provisional.
const MIN_COMPLIANCE: f32 = 1.0e-4;
/// A block whose Hessian's determinant is below this is skipped for the
/// pass (a free point with no springs and no mass).
const SINGULAR: f32 = 1.0e-12;
/// A Newton step moves a point at most this share of its shortest
/// spring. Stiff springs in compression store energy that a free step
/// would release all at once as a buckle (the springs' energy isn't
/// convex there); a bounded step lets it out over several sweeps, as the
/// paper bounds steps for contact. Provisional.
const REACH: f32 = 0.2;
/// Halvings of a Newton step before the point is left where it is.
const BACKTRACKS: usize = 6;
/// Shorter than this a spring has no direction, metres.
const TINY: f32 = 1.0e-9;

/// A body's surface near a point, as a plane the point keeps on the
/// outer side of (its thickness already taken off): VBD's contact
/// energy, a stiff penalty on the gap below zero.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub normal: Vector,
    pub offset: f32,
}

impl Plane {
    /// How far `p` is outside the plane (negative inside).
    pub(crate) fn gap(&self, p: Vector) -> f32 {
        self.normal.dot(p) - self.offset
    }
}

/// Contact stiffness as a multiple of a point's inertia (m/h²): the
/// contact wins over inertia and the springs pull it in by little.
/// Provisional.
pub(crate) const CONTACT: f32 = 1.0e3;

/// Two points and their rest length.
pub(crate) type Pair = (u32, u32, f32);

/// Each point's springs: the other point, the rest length and the
/// stiffness (N/m).
#[derive(Clone)]
pub(crate) struct Springs {
    around: Vec<Vec<(u32, f32, f32)>>,
    /// How far each point may move in one Newton step: a share of its
    /// shortest spring.
    reach: Vec<f32>,
}

impl Springs {
    /// The stretch and bend pairs of a cloth with `n` points: each group
    /// with its compliance and a scale of the stiffness per pair (1 when
    /// the list is empty; a pair at 0 is left out; see
    /// `cloth_drive::scaled_compliance`).
    pub(crate) fn new(n: usize, groups: &[(&[Pair], f32, &[f32])]) -> Springs {
        let mut around = vec![Vec::new(); n];
        for &(pairs, compliance, scale) in groups {
            for (p, &(i, j, rest)) in pairs.iter().enumerate() {
                let c = match scale.get(p) {
                    None => compliance,
                    Some(s) => match crate::cloth_drive::scaled_compliance(compliance, *s) {
                        Some(c) => c,
                        None => continue,
                    },
                };
                let k = 1.0 / c.max(MIN_COMPLIANCE);
                around[i as usize].push((j, rest, k));
                around[j as usize].push((i, rest, k));
            }
        }
        let reach = around
            .iter()
            .map(|a| {
                let shortest = a.iter().map(|s| s.1).fold(f32::INFINITY, f32::min);
                if shortest.is_finite() {
                    REACH * shortest
                } else {
                    f32::INFINITY
                }
            })
            .collect();
        Springs { around, reach }
    }
}

impl Springs {
    /// Point `i`'s springs: the other point, rest length and stiffness.
    #[cfg(feature = "gpu")]
    pub(crate) fn of(&self, i: usize) -> &[(u32, f32, f32)] {
        &self.around[i]
    }

    /// How far point `i` may move in one Newton step.
    #[cfg(feature = "gpu")]
    pub(crate) fn reach(&self, i: usize) -> f32 {
        self.reach[i]
    }
}

/// One substep's inputs to [`descend`].
pub(crate) struct Step<'a> {
    /// Each point's inverse mass as the springs see it: a point attached
    /// to a dynamic body weighs as much as point and body together
    /// (`cloth_attach::weigh`), so its inertia comes from this.
    pub inv_mass: &'a [f32],
    /// Where inertia, gravity and the forces alone take each point.
    pub predicted: &'a [Vector],
    /// The body surface near each point, if any.
    pub planes: &'a [Option<Plane>],
    pub h: f32,
    pub passes: usize,
    /// The spectral radius for Chebyshev acceleration of the sweeps;
    /// `None` sweeps plainly.
    pub chebyshev: Option<f32>,
}

/// `passes` sweeps over the points, moving each `x` toward the minimum of
/// `m/(2h²)|x - y|²` plus its springs, contacts and the extensions'
/// energies (`more`), `y` being the predicted place. Points with no
/// inverse mass (pinned) stay put.
pub(crate) fn descend(springs: &Springs, step: &Step, more: &mut Frames, x: &mut [Vector]) {
    let Step {
        inv_mass,
        predicted: y,
        planes,
        h,
        passes,
        chebyshev,
    } = *step;
    let over_h2 = 1.0 / (h * h);

    let n = x.len();
    let mut speedup = chebyshev.map(|rho| Chebyshev::new(rho, x));
    for pass in 0..passes {
        // Every other sweep runs backwards (symmetric Gauss-Seidel), so
        // the visiting order doesn't push the cloth one way.
        for k in 0..n {
            let i = if pass % 2 == 0 { k } else { n - 1 - k };
            if inv_mass[i] <= 0.0 {
                continue;
            }
            let inertia = over_h2 / inv_mass[i];
            let contact = planes
                .get(i)
                .copied()
                .flatten()
                .map(|p| (p, inertia * CONTACT));
            let around = &springs.around[i];
            let (mut force, mut hessian, mut before) = block(around, x, i, inertia, y[i], contact);
            for f in more.iter_mut() {
                if let Some((df, dh, de)) = f.vbd_point(i, x[i], x) {
                    (force, hessian, before) = (force + df, hessian + dh, before + de);
                }
            }
            if hessian.determinant().abs() <= SINGULAR {
                continue;
            }
            let reach = (more.iter().filter_map(|f| f.reach(i))).fold(springs.reach[i], f32::min);
            let newton = clamp(hessian.inverse() * force, reach);
            // Backtracking: the projected Hessian is a model, and on a
            // strongly compressed spring a full Newton step can climb.
            let mut scale = 1.0;
            for _ in 0..BACKTRACKS {
                let tried = x[i] + newton * scale;
                let mut e = energy(around, x, tried, inertia, y[i], contact);
                for f in more.iter_mut() {
                    e += f.vbd_point(i, tried, x).map_or(0.0, |r| r.2);
                }
                if e <= before {
                    x[i] = tried;
                    for f in more.iter_mut() {
                        f.moved(i, x);
                    }
                    break;
                }
                scale *= 0.5;
            }
        }
        if let Some(speedup) = &mut speedup {
            speedup.after_pass(pass, inv_mass, more, x);
        }
    }
}

/// Chebyshev semi-iterative acceleration of the sweeps (Wang 2015,
/// "A Chebyshev Semi-Iterative Approach for Accelerating Projective and
/// Position-based Dynamics"; used with VBD in Chen et al. 2024): from the
/// second pass on, each pass's result is pushed further along from two
/// passes back, by a weight that grows toward its limit.
struct Chebyshev {
    rho2: f32,
    omega: f32,
    /// The points after the pass before the last, and after the last.
    older: Vec<Vector>,
    last: Vec<Vector>,
}

impl Chebyshev {
    fn new(rho: f32, x: &[Vector]) -> Chebyshev {
        Chebyshev {
            rho2: rho * rho,
            omega: 1.0,
            older: x.to_vec(),
            last: x.to_vec(),
        }
    }

    fn after_pass(&mut self, pass: usize, inv_mass: &[f32], more: &mut Frames, x: &mut [Vector]) {
        self.omega = match pass {
            0 => 1.0,
            1 => 2.0 / (2.0 - self.rho2),
            _ => 4.0 / (4.0 - self.rho2 * self.omega),
        };
        if pass > 0 {
            for i in 0..x.len() {
                if inv_mass[i] > 0.0 {
                    x[i] = self.older[i] + (x[i] - self.older[i]) * self.omega;
                }
            }
            for i in (0..x.len()).filter(|&i| inv_mass[i] > 0.0) {
                for f in more.iter_mut() {
                    f.moved(i, x);
                }
            }
        }
        std::mem::swap(&mut self.older, &mut self.last);
        self.last.copy_from_slice(x);
    }
}

/// Point `i`'s force (minus the energy's gradient), its 3x3 Hessian and
/// its share of the energy where it is (as [`energy`] works it out, term
/// for term, so a step is weighed against the same number).
fn block(
    around: &[(u32, f32, f32)],
    x: &[Vector],
    i: usize,
    inertia: f32,
    y: Vector,
    contact: Option<(Plane, f32)>,
) -> (Vector, Matrix, f32) {
    let mut force = (y - x[i]) * inertia;
    let mut hessian = Matrix::IDENTITY * inertia;
    let mut e = 0.5 * inertia * (x[i] - y).length_squared();
    if let Some((plane, k)) = contact {
        let gap = plane.gap(x[i]);
        if gap < 0.0 {
            force -= plane.normal * (k * gap);
            hessian += outer(plane.normal) * k;
        }
        let gap = gap.min(0.0);
        e += 0.5 * k * gap * gap;
    }
    for &(j, rest, k) in around {
        let d = x[i] - x[j as usize];
        let length = d.length();
        let stretch = length - rest;
        e += 0.5 * k * stretch * stretch;
        if length <= TINY {
            continue;
        }
        let u = d / length;
        force -= u * (k * (length - rest));
        let along = outer(u);
        // The full spring Hessian has (1 - rest/length) across the spring,
        // negative when compressed: dropping that part keeps the block
        // positive (the paper's PSD projection for springs).
        let across = (1.0 - rest / length).max(0.0);
        hessian += (along + (Matrix::IDENTITY - along) * across) * k;
    }
    (force, hessian, e)
}

/// Point `i`'s share of the energy with it at `at`: inertia plus its
/// springs.
fn energy(
    around: &[(u32, f32, f32)],
    x: &[Vector],
    at: Vector,
    inertia: f32,
    y: Vector,
    contact: Option<(Plane, f32)>,
) -> f32 {
    let mut e = 0.5 * inertia * (at - y).length_squared();
    if let Some((plane, k)) = contact {
        let gap = plane.gap(at).min(0.0);
        e += 0.5 * k * gap * gap;
    }
    for &(j, rest, k) in around {
        let stretch = (at - x[j as usize]).length() - rest;
        e += 0.5 * k * stretch * stretch;
    }
    e
}

/// `step`, shortened to at most `reach` long.
fn clamp(step: Vector, reach: f32) -> Vector {
    let length = step.length();
    if length > reach {
        step * (reach / length)
    } else {
        step
    }
}

fn outer(u: Vector) -> Matrix {
    Matrix::from_cols(u * u.x, u * u.y, u * u.z)
}
