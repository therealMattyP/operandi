//! The sea at one moment: every tile's fields on its grid, and the sea
//! read at any point by summing the tiles.

use super::OceanDesc;
use super::OceanFoam;
use super::fft::{Complex, Fft};
use crate::setup::Vec3;
use crate::water_surface::WaterSample;
use rayon::prelude::*;

/// How many times [`OceanTile::water_at`] steps back along the chop to
/// find which point of the calm sea lies under a world point.
const INVERT_STEPS: usize = 4;

/// One tile's fields, each `n` × `n` (`x + z * n`), periodic.
#[derive(Clone, Debug)]
pub(super) struct Layer {
    n: usize,
    size: f32,
    /// Height above the calm sea, and its rate, m and m/s.
    h: Vec<f32>,
    ht: Vec<f32>,
    /// Horizontal displacement and its rate.
    dx: Vec<f32>,
    dz: Vec<f32>,
    dxt: Vec<f32>,
    dzt: Vec<f32>,
    /// ∂h/∂x, ∂h/∂z.
    hx: Vec<f32>,
    hz: Vec<f32>,
    /// ∂dx/∂x, ∂dz/∂z, ∂dx/∂z.
    dxx: Vec<f32>,
    dzz: Vec<f32>,
    dxz: Vec<f32>,
}

/// The sea at a point of the calm sea, after summing every tile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OceanPoint {
    /// Where that bit of water is moved to, from its calm place, m.
    pub offset: Vec3,
    /// How fast it moves, m/s.
    pub velocity: Vec3,
    /// Unit, out of the water.
    pub normal: Vec3,
    /// How much the surface is stretched (above 1) or squeezed (below
    /// 1) there; below 0 it has folded over.
    pub jacobian: f32,
}

/// The sea at one moment (an [`super::Ocean`] at one time).
#[derive(Clone, Debug)]
pub struct OceanTile {
    level: f32,
    depth: Option<f32>,
    layers: Vec<Layer>,
    foam: OceanFoam,
    /// Lasting foam to show on top (foam.rs), on the largest tile's grid.
    memory: Option<std::sync::Arc<crate::foam_field::FoamField>>,
}

impl OceanTile {
    pub(super) fn new(
        level: f32,
        depth: Option<f32>,
        layers: Vec<Layer>,
        foam: OceanFoam,
    ) -> OceanTile {
        OceanTile {
            level,
            depth,
            layers,
            foam,
            memory: None,
        }
    }

    /// World Y of the calm sea.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Side of the largest tile, m, and its grid points per side.
    pub fn grid(&self) -> (f32, usize) {
        (self.layers[0].size, self.layers[0].n)
    }

    /// Shows lasting foam (from [`super::OceanFoamFrame`]) with the foam
    /// the waves make now.
    pub fn with_memory(
        mut self,
        memory: std::sync::Arc<crate::foam_field::FoamField>,
    ) -> OceanTile {
        self.memory = Some(memory);
        self
    }

    /// The sea at calm point `(x, z)`.
    pub fn at_rest(&self, x: f32, z: f32) -> OceanPoint {
        let mut s = Sum::default();
        for l in &self.layers {
            l.add_at(x, z, &mut s);
        }
        s.point()
    }

    /// Foam at calm point `(x, z)`, 0 to 1: what the waves make now
    /// and, when the tile has it, what lasts from before.
    pub fn foam_at_rest(&self, x: f32, z: f32, jacobian: f32) -> f32 {
        let now = self.foam.source(jacobian);
        let lasting = self.memory.as_ref().map_or(0.0, |m| m.sample(x, z, true));
        now.max(lasting)
    }

    /// The water under world point `(x, z)`.
    pub fn water_at(&self, x: f32, z: f32) -> WaterSample {
        let (mut px, mut pz) = (x, z);
        let mut p = self.at_rest(px, pz);
        for _ in 0..INVERT_STEPS {
            px = x - p.offset[0];
            pz = z - p.offset[2];
            p = self.at_rest(px, pz);
        }
        let height = self.level + p.offset[1];
        WaterSample {
            height,
            depth: self
                .depth
                .map_or(f32::INFINITY, |d| (d + p.offset[1]).max(0.0)),
            normal: p.normal,
            velocity: p.velocity,
            foam: self.foam_at_rest(px, pz, p.jacobian),
        }
    }
}

#[derive(Default)]
struct Sum {
    h: f32,
    ht: f32,
    dx: f32,
    dz: f32,
    dxt: f32,
    dzt: f32,
    hx: f32,
    hz: f32,
    dxx: f32,
    dzz: f32,
    dxz: f32,
}

impl Sum {
    fn point(&self) -> OceanPoint {
        // Tangents of the moved surface along calm X and Z; the normal is
        // their cross product (Z × X points up).
        let tx = [1.0 + self.dxx, self.hx, self.dxz];
        let tz = [self.dxz, self.hz, 1.0 + self.dzz];
        let n = [
            tz[1] * tx[2] - tz[2] * tx[1],
            tz[2] * tx[0] - tz[0] * tx[2],
            tz[0] * tx[1] - tz[1] * tx[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let normal = if len > 1e-9 && n[1] > 0.0 {
            [n[0] / len, n[1] / len, n[2] / len]
        } else {
            [0.0, 1.0, 0.0]
        };
        OceanPoint {
            offset: [self.dx, self.h, self.dz],
            velocity: [self.dxt, self.ht, self.dzt],
            normal,
            jacobian: (1.0 + self.dxx) * (1.0 + self.dzz) - self.dxz * self.dxz,
        }
    }
}

impl Layer {
    /// Adds this tile's fields at calm point `(x, z)`, blended between its
    /// grid points.
    fn add_at(&self, x: f32, z: f32, s: &mut Sum) {
        let n = self.n;
        let (gx, gz) = (x / self.size * n as f32, z / self.size * n as f32);
        let (x0, z0) = (gx.floor(), gz.floor());
        let (fx, fz) = (gx - x0, gz - z0);
        let ni = n as i64;
        let i0 = (x0 as i64).rem_euclid(ni) as usize;
        let k0 = (z0 as i64).rem_euclid(ni) as usize;
        let (i1, k1) = ((i0 + 1) % n, (k0 + 1) % n);
        let idx = [i0 + k0 * n, i1 + k0 * n, i0 + k1 * n, i1 + k1 * n];
        let w = [
            (1.0 - fx) * (1.0 - fz),
            fx * (1.0 - fz),
            (1.0 - fx) * fz,
            fx * fz,
        ];
        let blend = |f: &[f32]| idx.iter().zip(w).map(|(&i, w)| f[i] * w).sum::<f32>();
        s.h += blend(&self.h);
        s.ht += blend(&self.ht);
        s.dx += blend(&self.dx);
        s.dz += blend(&self.dz);
        s.dxt += blend(&self.dxt);
        s.dzt += blend(&self.dzt);
        s.hx += blend(&self.hx);
        s.hz += blend(&self.hz);
        s.dxx += blend(&self.dxx);
        s.dzz += blend(&self.dzz);
        s.dxz += blend(&self.dxz);
    }
}

/// One tile's fields at time `t`: the spectrum moved on, then summed by
/// FFT, two real fields per transform.
#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate(
    n: usize,
    size: f32,
    h0: &[Complex],
    h0m: &[Complex],
    omega: &[f32],
    k: &[[f32; 3]],
    t: f32,
    desc: &OceanDesc,
    fft: &Fft,
) -> Layer {
    // Water moves towards the crests (x - λD in Tessendorf's notation),
    // so they sharpen and the troughs widen.
    let chop = -desc.chop;
    // Per wave: ĥ and ∂ĥ/∂t.
    let waves: Vec<(Complex, Complex)> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (s, c) = (f64::from(omega[i]) * f64::from(t)).sin_cos();
            let (s, c) = (s as f32, c as f32);
            let a = mul(h0[i], [c, s]);
            let b = mul(h0m[i], [c, -s]);
            let h = add(a, b);
            let w = omega[i];
            let ht = mul([0.0, w], sub(a, b));
            (h, ht)
        })
        .collect();
    // i·(kx/k)... : the factor each field multiplies ĥ by.
    let unit = |i: usize| -> (f32, f32, f32) {
        let [kx, kz, kl] = k[i];
        if kl > 0.0 {
            (kx, kz, kl)
        } else {
            (0.0, 0.0, 1.0)
        }
    };
    let pair = |fa: &(dyn Fn(usize, &(Complex, Complex)) -> Complex + Sync),
                fb: &(dyn Fn(usize, &(Complex, Complex)) -> Complex + Sync)|
     -> (Vec<f32>, Vec<f32>) {
        let mut data: Vec<Complex> = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let a = fa(i, &waves[i]);
                let b = fb(i, &waves[i]);
                // a + i·b
                [a[0] - b[1], a[1] + b[0]]
            })
            .collect();
        fft.grid(&mut data);
        data.iter().map(|v| (v[0], v[1])).unzip()
    };
    let neg_i_over = |v: Complex, f: f32| -> Complex { [v[1] * f, -v[0] * f] }; // -i·f·v
    let i_times = |v: Complex, f: f32| -> Complex { [-v[1] * f, v[0] * f] }; // i·f·v
    let scale = |v: Complex, f: f32| -> Complex { [v[0] * f, v[1] * f] };
    let (h, ht) = pair(&|_, w| w.0, &|_, w| w.1);
    let (dx, dz) = pair(
        &|i, w| {
            let (kx, _, kl) = unit(i);
            neg_i_over(w.0, chop * kx / kl)
        },
        &|i, w| {
            let (_, kz, kl) = unit(i);
            neg_i_over(w.0, chop * kz / kl)
        },
    );
    let (dxt, dzt) = pair(
        &|i, w| {
            let (kx, _, kl) = unit(i);
            neg_i_over(w.1, chop * kx / kl)
        },
        &|i, w| {
            let (_, kz, kl) = unit(i);
            neg_i_over(w.1, chop * kz / kl)
        },
    );
    let (hx, hz) = pair(&|i, w| i_times(w.0, k[i][0]), &|i, w| i_times(w.0, k[i][1]));
    let (dxx, dzz) = pair(
        &|i, w| {
            let (kx, _, kl) = unit(i);
            scale(w.0, chop * kx * kx / kl)
        },
        &|i, w| {
            let (_, kz, kl) = unit(i);
            scale(w.0, chop * kz * kz / kl)
        },
    );
    let (dxz, _) = pair(
        &|i, w| {
            let (kx, kz, kl) = unit(i);
            scale(w.0, chop * kx * kz / kl)
        },
        &|_, _| [0.0, 0.0],
    );
    Layer {
        n,
        size,
        h,
        ht,
        dx,
        dz,
        dxt,
        dzt,
        hx,
        hz,
        dxx,
        dzz,
        dxz,
    }
}

fn mul(a: Complex, b: Complex) -> Complex {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn add(a: Complex, b: Complex) -> Complex {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Complex, b: Complex) -> Complex {
    [a[0] - b[0], a[1] - b[1]]
}
