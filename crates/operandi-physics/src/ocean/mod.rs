//! The ocean: a wide sea of wind waves that tiles without end, made from
//! a wave spectrum (`spectrum.rs`) by Tessendorf's method ("Simulating
//! Ocean Water", SIGGRAPH course notes 2001-2004): each wave of the grid
//! gets a random amplitude from the spectrum and moves at the speed linear
//! water-wave theory gives it, and one inverse FFT (`fft.rs`) per quantity
//! sums them on a grid. Horizontal displacement ("chop") sharpens the
//! crests; where it folds the surface together (the Jacobian drops) foam
//! forms (`foam.rs`). Several tiles of different sizes ("cascades") are
//! summed so a large sea doesn't show its tile.
//!
//! Nothing here steps: the sea at any time is a function of the time and
//! the settings, so a frame never depends on the one before (only the
//! lasting foam does, `foam.rs`). The ocean is a [`WaterSurface`] for
//! floating bodies and anything else that reads water.
//!
//! Own module with a narrow interface ([`OceanDesc`] in, [`OceanTile`]
//! out), so it can move into a kit. Every name, default and range is
//! Operandi's own and provisional.

pub(crate) mod fft;
mod foam;
pub mod spectrum;
mod tile;

pub use foam::{OceanFoam, OceanFoamFrame};
pub use spectrum::SpectrumKind;
pub use tile::{OceanPoint, OceanTile};

use serde::{Deserialize, Serialize};

use crate::water_surface::{WaterSample, WaterSurface};
use fft::{Complex, Fft};
use spectrum::{SeaState, dispersion, dispersion_slope};

/// Identifies an ocean within a setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OceanId(pub u64);

/// The smallest and largest grid a tile can have, per side.
pub const MIN_OCEAN_RESOLUTION: u32 = 16;
pub const MAX_OCEAN_RESOLUTION: u32 = 2048;
/// The most tiles an ocean sums.
pub const MAX_OCEAN_CASCADES: u32 = 4;
/// Each smaller tile is this many times smaller than the one before: not
/// a whole number, so the tiles' repeats never line up.
pub const CASCADE_RATIO: f32 = 5.13;
/// A smaller tile takes over from this many of its own longest waves on.
const CASCADE_OVERLAP: f32 = 4.0;

/// An ocean's settings. SI units; angles in radians; Y is up and the sea
/// rests at `level`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OceanDesc {
    pub id: OceanId,
    /// World Y of the calm sea, m.
    pub level: f32,
    /// Side of the largest tile, m: the longest waves are this long.
    pub size: f32,
    /// Grid points along each side of every tile, a power of two.
    pub resolution: u32,
    /// How many tiles are summed, each [`CASCADE_RATIO`] times smaller.
    pub cascades: u32,
    pub spectrum: SpectrumKind,
    /// m/s, at 10 m above the sea.
    pub wind_speed: f32,
    /// Where the wind blows to, from +X towards +Z.
    pub wind_direction: f32,
    /// 0 to 1: how much the long waves line up with the wind.
    pub swell: f32,
    /// 0 to 1: how much of the waves running against the wind are kept.
    pub against_wind: f32,
    /// How much the crests sharpen (horizontal displacement); 0 rolls
    /// smooth, about 1 is a real sea, past that the surface folds.
    pub chop: f32,
    /// Scales the wave heights (and the chop with them).
    pub height_scale: f32,
    /// m: waves shorter than this are left out.
    pub min_wavelength: f32,
    /// m of water below the calm sea; deep water when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<f32>,
    /// Seconds after which the sea repeats exactly; never when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_seconds: Option<f32>,
    /// Seconds added to the scene's time.
    pub time_offset: f32,
    /// m/s².
    pub gravity: f32,
    /// Another seed gives another sea of the same kind.
    pub seed: u64,
    pub foam: OceanFoam,
}

impl Default for OceanDesc {
    fn default() -> OceanDesc {
        OceanDesc {
            id: OceanId(0),
            level: 0.0,
            size: 200.0,
            resolution: 256,
            cascades: 2,
            spectrum: SpectrumKind::default(),
            wind_speed: 10.0,
            wind_direction: 0.0,
            swell: 0.2,
            against_wind: 0.2,
            chop: 1.0,
            height_scale: 1.0,
            min_wavelength: 0.05,
            depth: None,
            loop_seconds: None,
            time_offset: 0.0,
            gravity: 9.81,
            seed: 0,
            foam: OceanFoam::default(),
        }
    }
}

impl OceanDesc {
    /// Settings a tile can't be made from.
    pub fn validate(&self) -> crate::Result<()> {
        let bad = |what: &str| {
            Err(crate::PhysicsError::InvalidSetup(format!(
                "ocean {}: {what}",
                self.id.0
            )))
        };
        if !(self.size.is_finite() && self.size > 0.0) {
            return bad("size must be above 0");
        }
        if !self.resolution.is_power_of_two()
            || !(MIN_OCEAN_RESOLUTION..=MAX_OCEAN_RESOLUTION).contains(&self.resolution)
        {
            return bad("resolution must be a power of two from 16 to 2048");
        }
        if !(1..=MAX_OCEAN_CASCADES).contains(&self.cascades) {
            return bad("cascades must be 1 to 4");
        }
        let finite = [
            self.level,
            self.wind_speed,
            self.wind_direction,
            self.swell,
            self.against_wind,
            self.chop,
            self.height_scale,
            self.min_wavelength,
            self.time_offset,
            self.gravity,
        ];
        if finite.iter().any(|v| !v.is_finite()) {
            return bad("a setting is not a number");
        }
        if self.wind_speed < 0.0 || self.gravity <= 0.0 || self.min_wavelength < 0.0 {
            return bad("wind speed, gravity and shortest wave can't be below 0");
        }
        if self.depth.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
            return bad("depth must be above 0");
        }
        if self
            .loop_seconds
            .is_some_and(|t| !(t.is_finite() && t > 0.0))
        {
            return bad("loop length must be above 0");
        }
        Ok(())
    }

    fn depth_or_deep(&self) -> f32 {
        self.depth.unwrap_or(f32::INFINITY)
    }

    /// Side of tile `cascade`, m.
    pub fn tile_size(&self, cascade: u32) -> f32 {
        self.size / CASCADE_RATIO.powi(cascade as i32)
    }
}

/// One tile's waves, ready to be summed at any time.
#[derive(Clone, Debug)]
struct Cascade {
    n: usize,
    size: f32,
    /// Per grid wave (FFT order), its amplitude and that of the wave
    /// running the other way, conjugated: ĥ(k, t) = h0 e^{iωt} + h0m e^{-iωt}.
    h0: Vec<Complex>,
    h0m: Vec<Complex>,
    omega: Vec<f32>,
    /// kx, kz and |k|.
    k: Vec<[f32; 3]>,
}

/// An ocean whose waves are drawn: [`Ocean::tile_at`] gives the sea at
/// any time.
#[derive(Clone, Debug)]
pub struct Ocean {
    desc: OceanDesc,
    cascades: Vec<Cascade>,
    fft: Fft,
}

impl Ocean {
    pub fn new(desc: &OceanDesc) -> crate::Result<Ocean> {
        desc.validate()?;
        let n = desc.resolution as usize;
        let cascades = (0..desc.cascades).map(|c| cascade(desc, c, n)).collect();
        Ok(Ocean {
            desc: desc.clone(),
            cascades,
            fft: Fft::new(n),
        })
    }

    pub fn desc(&self) -> &OceanDesc {
        &self.desc
    }

    /// The sea at `seconds` of scene time.
    pub fn tile_at(&self, seconds: f32) -> OceanTile {
        let t = seconds + self.desc.time_offset;
        let layers = (self.cascades.iter())
            .map(|c| {
                tile::evaluate(
                    c.n, c.size, &c.h0, &c.h0m, &c.omega, &c.k, t, &self.desc, &self.fft,
                )
            })
            .collect();
        OceanTile::new(self.desc.level, self.desc.depth, layers, self.desc.foam)
    }
}

fn cascade(desc: &OceanDesc, c: u32, n: usize) -> Cascade {
    let size = desc.tile_size(c);
    let dk = std::f32::consts::TAU / size;
    // This tile's band of wavenumbers: from where the larger tile hands
    // over to where the next smaller one takes over.
    let lo = if c == 0 { 0.0 } else { CASCADE_OVERLAP * dk };
    let hi_next = CASCADE_OVERLAP * std::f32::consts::TAU / desc.tile_size(c + 1);
    let hi_short = if desc.min_wavelength > 0.0 {
        std::f32::consts::TAU / desc.min_wavelength
    } else {
        f32::INFINITY
    };
    let hi = (if c + 1 < desc.cascades {
        hi_next
    } else {
        f32::INFINITY
    })
    .min(hi_short);
    let depth = desc.depth_or_deep();
    let sea = SeaState {
        kind: desc.spectrum,
        wind_speed: desc.wind_speed,
        depth,
        gravity: desc.gravity,
        swell: desc.swell.clamp(0.0, 1.0),
    };
    let loop_omega = desc.loop_seconds.map(|t| std::f32::consts::TAU / t);
    let half = n as i64 / 2;
    let index = |i: usize| -> i64 {
        let i = i as i64;
        if i < half { i } else { i - n as i64 }
    };
    let mut k = vec![[0.0f32; 3]; n * n];
    let mut omega = vec![0.0f32; n * n];
    let mut amp = vec![[0.0f32; 2]; n * n];
    let mut norms = SpreadNorms::new(&sea);
    for z in 0..n {
        for x in 0..n {
            let (ix, iz) = (index(x), index(z));
            let (kx, kz) = (ix as f32 * dk, iz as f32 * dk);
            let kl = (kx * kx + kz * kz).sqrt();
            let i = x + z * n;
            k[i] = [kx, kz, kl];
            // The Nyquist row and column have no partner; leave them out
            // so every field stays real.
            if kl <= 0.0 || ix == -half || iz == -half || kl < lo || kl >= hi {
                continue;
            }
            let mut w = dispersion(kl, depth, desc.gravity);
            if let Some(w0) = loop_omega {
                w = ((w / w0).round()).max(1.0) * w0;
            }
            omega[i] = w;
            let w_true = dispersion(kl, depth, desc.gravity);
            let theta = wrap_angle(kz.atan2(kx) - desc.wind_direction);
            let mut s = sea.frequency(w_true) * sea.spread(w_true, theta, norms.at(w_true));
            if theta.cos() < 0.0 {
                s *= desc.against_wind.clamp(0.0, 1.0);
            }
            // Energy per wavenumber area: S(ω) D(θ) dω/dk / k.
            let s_k = s * dispersion_slope(kl, depth, desc.gravity) / kl;
            let a = (s_k * dk * dk * 0.5).max(0.0).sqrt() * desc.height_scale;
            let (g1, g2) = gaussian_pair(desc.seed, c, ix, iz);
            amp[i] = [
                a * g1 * std::f32::consts::FRAC_1_SQRT_2,
                a * g2 * std::f32::consts::FRAC_1_SQRT_2,
            ];
        }
    }
    // h0m(k) = conj(h0(-k)).
    let mut h0m = vec![[0.0f32; 2]; n * n];
    for z in 0..n {
        for x in 0..n {
            let (mx, mz) = ((n - x) % n, (n - z) % n);
            let o = amp[mx + mz * n];
            h0m[x + z * n] = [o[0], -o[1]];
        }
    }
    Cascade {
        n,
        size,
        h0: amp,
        h0m,
        omega,
        k,
    }
}

/// The directional spread's normalisation, kept per frequency band (it
/// changes slowly with ω, and costs a sum over directions).
struct SpreadNorms<'a> {
    sea: &'a SeaState,
    cache: std::collections::HashMap<u32, f32>,
}

impl<'a> SpreadNorms<'a> {
    fn new(sea: &'a SeaState) -> SpreadNorms<'a> {
        SpreadNorms {
            sea,
            cache: std::collections::HashMap::new(),
        }
    }

    fn at(&mut self, omega: f32) -> f32 {
        // Bands 1 % wide in ω.
        let band = (omega.max(1e-4).ln() * 100.0).round() as i64;
        let key = band as i32 as u32;
        let sea = self.sea;
        *self
            .cache
            .entry(key)
            .or_insert_with(|| sea.spread_norm((band as f32 / 100.0).exp()))
    }
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let a = (a + std::f32::consts::PI).rem_euclid(tau);
    a - std::f32::consts::PI
}

/// Two independent standard normal numbers for one grid wave, the same
/// on every machine.
fn gaussian_pair(seed: u64, cascade: u32, ix: i64, iz: i64) -> (f32, f32) {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for v in [u64::from(cascade), ix as u64, iz as u64] {
        h = splitmix(h ^ v);
    }
    let u1 = ((h >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
    let h2 = splitmix(h);
    let u2 = ((h2 >> 11) as f64) / (1u64 << 53) as f64;
    let r = (-2.0 * u1.ln()).sqrt();
    let a = std::f64::consts::TAU * u2;
    ((r * a.cos()) as f32, (r * a.sin()) as f32)
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
pub(crate) fn fft_for_tests(n: usize) -> Fft {
    Fft::new(n)
}

impl WaterSurface for OceanTile {
    fn sample(&self, x: f32, z: f32) -> Option<WaterSample> {
        Some(self.water_at(x, z))
    }
}
