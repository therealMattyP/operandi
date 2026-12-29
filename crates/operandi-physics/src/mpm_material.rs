//! The material laws of the material point solver (stage 8): how a
//! point's deformation turns into stress, and how plasticity takes back
//! what it can't hold. Written from the papers' equations (see
//! `src/mpm.rs`), with a small 3×3 SVD of our own.
//!
//! Everything works with the Kirchhoff stress τ = P Fᵀ (J times the Cauchy
//! stress), which is what MLS-MPM's momentum transfer takes.

use parry3d::math::{Matrix, Vector};

use crate::mpm::{MpmDesc, MpmMaterial};
use crate::mpm_melt::Melt;

/// Snow's plastic volume ratio stays in here, so its hardening factor
/// stays finite (provisional).
const SNOW_JP_RANGE: (f32, f32) = (0.6, 20.0);
/// A liquid's volume ratio stays in here (a point can't vanish or swell
/// without bound, whatever a bad step does).
const LIQUID_J_RANGE: (f32, f32) = (0.2, 5.0);
/// Smallest principal stretch taken into a logarithm.
const MIN_STRETCH: f32 = 1.0e-4;

/// A material's law with its numbers ready.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Law {
    /// Fixed corotated elasticity with Stomakhin et al.'s plasticity.
    Snow {
        mu: f32,
        lambda: f32,
        compression: f32,
        stretch: f32,
        hardening: f32,
    },
    /// Hencky (log strain) elasticity with Klár et al.'s Drucker-Prager
    /// return mapping; `alpha` from the friction angle, `cohesion` as a
    /// strain the cone is shifted by into tension (0 for sand).
    DruckerPrager {
        mu: f32,
        lambda: f32,
        alpha: f32,
        cohesion: f32,
    },
    /// Pressure from the volume ratio, no tension, Newtonian viscosity.
    Liquid { bulk: f32, viscosity: f32 },
    /// Fixed corotated elasticity without plasticity (Stomakhin et al.'s
    /// law with nothing given up).
    Elastic { mu: f32, lambda: f32 },
}

impl Law {
    pub fn new(d: &MpmDesc) -> Law {
        let e = d.youngs_modulus;
        let nu = d.poisson_ratio;
        let mu = e / (2.0 * (1.0 + nu));
        let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let alpha = |angle: f32| {
            let s = angle.to_radians().sin();
            (2.0f32 / 3.0).sqrt() * 2.0 * s / (3.0 - s)
        };
        match d.material {
            MpmMaterial::Snow {
                critical_compression,
                critical_stretch,
                hardening,
            } => Law::Snow {
                mu,
                lambda,
                compression: critical_compression,
                stretch: critical_stretch,
                hardening,
            },
            MpmMaterial::Sand { friction_angle } => Law::DruckerPrager {
                mu,
                lambda,
                alpha: alpha(friction_angle),
                cohesion: 0.0,
            },
            MpmMaterial::Soil {
                friction_angle,
                cohesion,
            } => Law::DruckerPrager {
                mu,
                lambda,
                alpha: alpha(friction_angle),
                // A stress turned into the equal strain on every axis.
                cohesion: cohesion / (3.0 * lambda + 2.0 * mu),
            },
            MpmMaterial::Liquid {
                bulk_modulus,
                viscosity,
            } => Law::Liquid {
                bulk: bulk_modulus,
                viscosity,
            },
            MpmMaterial::Elastic => Law::Elastic { mu, lambda },
        }
    }

    /// This law for a point `wet` through (0 to 1, values.rs `WET`):
    /// sand and soil hold together by the water between their grains, and
    /// once the gaps are full of it that hold is gone, so a wet point
    /// loses that share of its cohesion.
    pub fn wetted(self, wet: f32) -> Law {
        match self {
            Law::DruckerPrager {
                mu,
                lambda,
                alpha,
                cohesion,
            } if wet > 0.0 => Law::DruckerPrager {
                mu,
                lambda,
                alpha,
                cohesion: cohesion * (1.0 - wet.min(1.0)),
            },
            other => other,
        }
    }

    /// This law with `pa` pascals more cohesion, for a point whose
    /// `cohesion` value says so; only sand and soil have cohesion.
    pub fn with_cohesion(self, pa: f32) -> Law {
        match self {
            Law::DruckerPrager {
                mu,
                lambda,
                alpha,
                cohesion,
            } if pa.is_finite() && pa != 0.0 => Law::DruckerPrager {
                mu,
                lambda,
                alpha,
                cohesion: (cohesion + pa / (3.0 * lambda + 2.0 * mu)).max(0.0),
            },
            other => other,
        }
    }

    /// Whether points keep a deformation gradient (liquids keep only a
    /// volume ratio).
    pub fn keeps_deformation(&self) -> bool {
        !matches!(self, Law::Liquid { .. })
    }

    /// The square of the fastest pressure wave's speed, m²/s², with
    /// `plastic` the smallest plastic ratio of any point (snow hardens).
    pub fn wave_speed_sq(&self, density: f32, plastic_min: f32) -> f32 {
        match *self {
            Law::Snow {
                mu,
                lambda,
                hardening,
                ..
            } => {
                let jp = plastic_min.clamp(SNOW_JP_RANGE.0, SNOW_JP_RANGE.1);
                (lambda + 2.0 * mu) * (hardening * (1.0 - jp)).exp() / density
            }
            Law::DruckerPrager { mu, lambda, .. } | Law::Elastic { mu, lambda } => {
                (lambda + 2.0 * mu) / density
            }
            Law::Liquid { bulk, .. } => bulk / density,
        }
    }

    /// The viscosity, Pa·s (0 for solids).
    pub fn viscosity(&self) -> f32 {
        match *self {
            Law::Liquid { viscosity, .. } => viscosity,
            _ => 0.0,
        }
    }

    /// The shear modulus μ, Pa (0 for liquids).
    fn shear_modulus(&self) -> f32 {
        match *self {
            Law::Snow { mu, .. } | Law::DruckerPrager { mu, .. } | Law::Elastic { mu, .. } => mu,
            Law::Liquid { .. } => 0.0,
        }
    }

    /// The Kirchhoff stress of a point as it is, `melt` its melt.
    pub fn stress(&self, f: Matrix, plastic: f32, c: Matrix, melt: Melt) -> Matrix {
        match *self {
            Law::Liquid { bulk, viscosity } => liquid_stress(bulk, viscosity, plastic, c),
            _ => {
                let (u, s, _) = svd3(f);
                self.solid_stress(u, s, plastic) + melt.viscous(c, s.x * s.y * s.z)
            }
        }
    }

    /// Moves a point's deformation on by one substep of velocity gradient
    /// `c`, applies plasticity and the melt (`mpm_melt.rs`), and returns
    /// the new deformation, plastic number and stress.
    pub fn advance(
        &self,
        (f, plastic): (Matrix, f32),
        c: Matrix,
        dt: f32,
        melt: Melt,
    ) -> (Matrix, f32, Matrix) {
        if let Law::Liquid { bulk, viscosity } = *self {
            let j = (plastic * (1.0 + dt * trace(c))).clamp(LIQUID_J_RANGE.0, LIQUID_J_RANGE.1);
            return (Matrix::IDENTITY, j, liquid_stress(bulk, viscosity, j, c));
        }
        let trial = (Matrix::IDENTITY + c * dt) * f;
        let (u, s, v) = svd3(trial);
        let (s, plastic) = match *self {
            Law::Snow {
                compression,
                stretch,
                hardening,
                ..
            } => snow_yield(
                s,
                plastic,
                SnowYield {
                    compression,
                    stretch,
                    hardening,
                },
            ),
            Law::DruckerPrager {
                mu,
                lambda,
                alpha,
                cohesion,
            } => (return_map(s, mu, lambda, alpha, cohesion), plastic),
            Law::Elastic { .. } => (s, plastic),
            Law::Liquid { .. } => unreachable!("handled above"),
        };
        let s = melt.relax(s, self.shear_modulus(), dt);
        let f = u * Matrix::from_diagonal(s) * v.transpose();
        let tau = self.solid_stress(u, s, plastic) + melt.viscous(c, s.x * s.y * s.z);
        (f, plastic, tau)
    }

    /// τ = U diag(..) Uᵀ from the deformation's SVD.
    fn solid_stress(&self, u: Matrix, s: Vector, plastic: f32) -> Matrix {
        let principal = match *self {
            Law::Snow {
                mu,
                lambda,
                hardening,
                ..
            } => {
                // Fixed corotated: τ = 2μ(F − R)Fᵀ + λJ(J − 1)I.
                let h = snow_hardening(hardening, plastic);
                let j = s.x * s.y * s.z;
                let volume = lambda * h * j * (j - 1.0);
                (s - Vector::ONE) * s * (2.0 * mu * h) + Vector::splat(volume)
            }
            Law::DruckerPrager { mu, lambda, .. } => {
                // Hencky: τ = U (2μ ln Σ + λ tr(ln Σ) I) Uᵀ.
                let e = log_stretch(s);
                e * (2.0 * mu) + Vector::splat(lambda * (e.x + e.y + e.z))
            }
            Law::Elastic { mu, lambda } => {
                let j = s.x * s.y * s.z;
                (s - Vector::ONE) * s * (2.0 * mu) + Vector::splat(lambda * j * (j - 1.0))
            }
            Law::Liquid { .. } => Vector::ZERO,
        };
        u * Matrix::from_diagonal(principal) * u.transpose()
    }
}

/// Snow's yield numbers: its critical compression and stretch and its
/// hardening.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SnowYield {
    pub compression: f32,
    pub stretch: f32,
    pub hardening: f32,
}

/// How many times stiffer snow is at plastic volume ratio `plastic`
/// (Stomakhin et al.'s exp(ξ(1 − Jp))).
pub(crate) fn snow_hardening(hardening: f32, plastic: f32) -> f32 {
    (hardening * (1.0 - plastic.clamp(SNOW_JP_RANGE.0, SNOW_JP_RANGE.1))).exp()
}

/// Stomakhin et al.'s snow plasticity on the principal stretches `s`:
/// what lies past the critical compression and stretch becomes plastic
/// and moves the plastic volume ratio. Once that ratio reaches the end of
/// `SNOW_JP_RANGE` the snow can't pack (or loosen) further, so the rest
/// of the volume change stays elastic and pushes back. Clamping the ratio
/// alone would let packed snow lose volume without resisting at all, so a
/// ball hitting a wall compacted into a puck instead of spreading.
///
/// Packed snow grows stiffer, but how far it may be pulled before it gives
/// way shrinks by the same factor, so its strength in tension stays that
/// of the snow as made: snow packed by an impact still breaks off rather
/// than springing back whole like rubber. Loosened snow keeps the
/// critical stretch.
pub(crate) fn snow_yield(s: Vector, plastic: f32, law: SnowYield) -> (Vector, f32) {
    let stretch = law.stretch / snow_hardening(law.hardening, plastic).max(1.0);
    let clamped = s.clamp(
        Vector::splat(1.0 - law.compression),
        Vector::splat(1.0 + stretch),
    );
    let ratio = (s.x * s.y * s.z) / (clamped.x * clamped.y * clamped.z);
    let jp = plastic * ratio;
    let limit = jp.clamp(SNOW_JP_RANGE.0, SNOW_JP_RANGE.1);
    if jp == limit || !jp.is_finite() {
        return (clamped, limit);
    }
    // det(clamped · keep) · limit = det(s) · plastic: F = Fe Fp holds.
    let keep = (jp / limit).cbrt();
    (clamped * keep, limit)
}

fn liquid_stress(bulk: f32, viscosity: f32, j: f32, c: Matrix) -> Matrix {
    // Pressure p = K(1 − J), pushing only (no tension): τ = −J p I.
    let pressure = (bulk * (1.0 - j)).max(0.0);
    let mut tau = Matrix::from_diagonal(Vector::splat(-j * pressure));
    if viscosity > 0.0 {
        tau += (c + c.transpose()) * (viscosity * j);
    }
    tau
}

fn log_stretch(s: Vector) -> Vector {
    Vector::new(
        s.x.max(MIN_STRETCH).ln(),
        s.y.max(MIN_STRETCH).ln(),
        s.z.max(MIN_STRETCH).ln(),
    )
}

/// Klár et al.'s Drucker-Prager return mapping on the principal stretches,
/// with the cone moved by `cohesion` (a strain) into tension.
fn return_map(s: Vector, mu: f32, lambda: f32, alpha: f32, cohesion: f32) -> Vector {
    let e = log_stretch(s) - Vector::splat(cohesion);
    let tr = e.x + e.y + e.z;
    let projected = if tr >= 0.0 {
        // Pulled apart: no strength left, back to the cone's tip.
        Vector::ZERO
    } else {
        let dev = e - Vector::splat(tr / 3.0);
        let dev_len = dev.length();
        let dgamma = dev_len + (3.0 * lambda + 2.0 * mu) / (2.0 * mu) * tr * alpha;
        if dgamma <= 0.0 || dev_len <= 0.0 {
            e // inside the cone: elastic
        } else {
            e - dev * (dgamma / dev_len)
        }
    };
    let e = projected + Vector::splat(cohesion);
    Vector::new(e.x.exp(), e.y.exp(), e.z.exp())
}

pub(crate) fn trace(m: Matrix) -> f32 {
    m.x_axis.x + m.y_axis.y + m.z_axis.z
}

/// F = U diag(σ) Vᵀ with U and V rotations (determinant +1), σ sorted
/// largest first and only the last allowed below zero (an inverted
/// point). Jacobi eigenvectors of FᵀF in f64, a fixed number of sweeps at
/// most, so the result is the same bit for bit every time.
pub(crate) fn svd3(f: Matrix) -> (Matrix, Vector, Matrix) {
    let m: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| f64::from(f.col(c)[r])));
    let mut a = [[0.0f64; 3]; 3];
    for (r, row) in a.iter_mut().enumerate() {
        for (c, value) in row.iter_mut().enumerate() {
            *value = (0..3).map(|k| m[k][r] * m[k][c]).sum();
        }
    }
    let (values, mut v) = jacobi_eigen(a);
    // Largest first.
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| values[j].total_cmp(&values[i]));
    let mut vs: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|r| v[r][order[i]]));
    if det(vs) < 0.0 {
        vs[2] = vs[2].map(|x| -x);
    }
    v = vs;
    let fv: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|r| (0..3).map(|k| m[r][k] * v[i][k]).sum()));
    let u0 = normalized(fv[0]).unwrap_or([1.0, 0.0, 0.0]);
    let along = dot(u0, fv[1]);
    let u1 = normalized(std::array::from_fn(|r| fv[1][r] - along * u0[r]))
        .unwrap_or_else(|| any_square_to(u0));
    let u2 = cross(u0, u1);
    let us = [u0, u1, u2];
    let sigma = Vector::new(
        dot(u0, fv[0]) as f32,
        dot(u1, fv[1]) as f32,
        dot(u2, fv[2]) as f32,
    );
    let to_matrix = |cols: [[f64; 3]; 3]| {
        Matrix::from_cols(
            Vector::new(cols[0][0] as f32, cols[0][1] as f32, cols[0][2] as f32),
            Vector::new(cols[1][0] as f32, cols[1][1] as f32, cols[1][2] as f32),
            Vector::new(cols[2][0] as f32, cols[2][1] as f32, cols[2][2] as f32),
        )
    };
    (to_matrix(us), sigma, to_matrix(v))
}

/// Eigenvalues and eigenvectors (columns, `v[row][column]`) of a
/// symmetric 3×3 matrix by cyclic Jacobi rotations.
fn jacobi_eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let scale: f64 = (0..3).map(|i| a[i][i].abs()).sum::<f64>().max(1.0e-300);
    for _ in 0..12 {
        let off = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        if off <= 1.0e-18 * scale * scale {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (kp, kq) = (row[p], row[q]);
                row[p] = c * kp - s * kq;
                row[q] = s * kp + c * kq;
            }
            let (row_p, row_q) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * row_p[k] - s * row_q[k]);
            a[q] = std::array::from_fn(|k| s * row_p[k] + c * row_q[k]);
            for row in v.iter_mut() {
                let (kp, kq) = (row[p], row[q]);
                row[p] = c * kp - s * kq;
                row[q] = s * kp + c * kq;
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Determinant of three columns.
fn det(cols: [[f64; 3]; 3]) -> f64 {
    dot(cols[0], cross(cols[1], cols[2]))
}

fn normalized(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1.0e-12).then(|| a.map(|x| x / l))
}

/// A unit vector square to unit vector `a`.
fn any_square_to(a: [f64; 3]) -> [f64; 3] {
    let other = if a[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalized(cross(a, other)).unwrap_or([0.0, 0.0, 1.0])
}
