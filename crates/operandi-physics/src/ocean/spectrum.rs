//! Wave spectra: how much wave energy a sea holds at each frequency and in
//! each direction, from the wind (and the water's depth).
//!
//! The frequency spectra (Pierson-Moskowitz, JONSWAP, TMA) and the
//! directional spread (Donelan-Banner, with Horvath's swell term) follow
//! Horvath, "Empirical directional wave spectra for computer graphics",
//! DigiPro 2015. Written fresh from the paper's formulas.

use serde::{Deserialize, Serialize};

/// The frequency spectrum's shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum SpectrumKind {
    /// A fully grown sea: the wind has blown long enough over enough
    /// water that the waves no longer grow.
    PiersonMoskowitz,
    /// A sea still growing over `fetch` metres of open water downwind; a
    /// higher `peak` (gamma, about 3.3) gives a sharper, more regular
    /// swell.
    Jonswap { fetch: f32, peak: f32 },
    /// JONSWAP in water `OceanDesc::depth` deep: shallow water holds back
    /// the long waves (Bouws et al. 1985, the Kitaigorodskii factor).
    Tma { fetch: f32, peak: f32 },
}

impl Default for SpectrumKind {
    fn default() -> SpectrumKind {
        SpectrumKind::Jonswap {
            fetch: 100_000.0,
            peak: 3.3,
        }
    }
}

/// What the spectrum is evaluated from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaState {
    pub kind: SpectrumKind,
    /// m/s, at 10 m above the water.
    pub wind_speed: f32,
    /// m; infinite for deep water.
    pub depth: f32,
    /// m/s².
    pub gravity: f32,
    /// 0 to 1: how much long swell runs along the wind (Horvath's ξ).
    pub swell: f32,
}

impl SeaState {
    /// Angular frequency of the spectrum's peak, rad/s.
    pub fn peak_frequency(&self) -> f32 {
        let (g, u) = (self.gravity, self.wind_speed.max(0.01));
        match self.kind {
            SpectrumKind::PiersonMoskowitz => 0.855 * g / u,
            SpectrumKind::Jonswap { fetch, .. } | SpectrumKind::Tma { fetch, .. } => {
                22.0 * (g * g / (u * fetch.max(1.0))).cbrt()
            }
        }
    }

    /// Energy per angular frequency, m²·s (one-sided).
    pub fn frequency(&self, omega: f32) -> f32 {
        if omega <= 0.0 {
            return 0.0;
        }
        let g = self.gravity;
        let wp = self.peak_frequency();
        let shape = (-1.25 * (wp / omega).powi(4)).exp();
        match self.kind {
            SpectrumKind::PiersonMoskowitz => 8.1e-3 * g * g / omega.powi(5) * shape,
            SpectrumKind::Jonswap { fetch, peak } => jonswap(omega, wp, fetch, peak, self),
            SpectrumKind::Tma { fetch, peak } => {
                jonswap(omega, wp, fetch, peak, self) * depth_factor(omega, self.depth, g)
            }
        }
    }

    /// How the energy at `omega` spreads over directions `theta` (rad,
    /// from the wind's direction); integrates to 1 over the circle.
    pub fn spread(&self, omega: f32, theta: f32, norm: f32) -> f32 {
        let wp = self.peak_frequency();
        donelan_banner(omega / wp, theta) * swell_factor(omega, wp, theta, self.swell) * norm
    }

    /// The factor that makes [`SeaState::spread`] integrate to 1 at `omega`.
    pub fn spread_norm(&self, omega: f32) -> f32 {
        const STEPS: usize = 256;
        let d = std::f32::consts::TAU / STEPS as f32;
        let total: f32 = (0..STEPS)
            .map(|i| {
                let theta = -std::f32::consts::PI + (i as f32 + 0.5) * d;
                self.spread(omega, theta, 1.0) * d
            })
            .sum();
        if total > 0.0 { 1.0 / total } else { 0.0 }
    }
}

fn jonswap(omega: f32, wp: f32, fetch: f32, peak: f32, s: &SeaState) -> f32 {
    let (g, u) = (s.gravity, s.wind_speed.max(0.01));
    let alpha = 0.076 * (u * u / (fetch.max(1.0) * g)).powf(0.22);
    let sigma = if omega <= wp { 0.07 } else { 0.09 };
    let r = (-(omega - wp).powi(2) / (2.0 * sigma * sigma * wp * wp)).exp();
    alpha * g * g / omega.powi(5) * (-1.25 * (wp / omega).powi(4)).exp() * peak.max(1.0).powf(r)
}

/// Kitaigorodskii's depth attenuation for TMA.
fn depth_factor(omega: f32, depth: f32, g: f32) -> f32 {
    if !depth.is_finite() {
        return 1.0;
    }
    let wh = omega * (depth.max(0.0) / g).sqrt();
    if wh <= 1.0 {
        0.5 * wh * wh
    } else if wh < 2.0 {
        1.0 - 0.5 * (2.0 - wh).powi(2)
    } else {
        1.0
    }
}

/// Donelan, Hamilton and Hui 1985 with Banner 1990's tail, unnormalised
/// (`ratio` is ω / ω_peak).
fn donelan_banner(ratio: f32, theta: f32) -> f32 {
    let beta = if ratio < 0.95 {
        2.61 * ratio.max(0.56).powf(1.3)
    } else if ratio < 1.6 {
        2.28 * ratio.powf(-0.65)
    } else {
        let e = -0.4 + 0.8393 * (-0.567 * (ratio * ratio).ln().powi(2)).exp();
        10f32.powf(e)
    };
    let sech = 1.0 / (beta * theta).cosh();
    beta / (2.0 * (beta * std::f32::consts::PI).tanh()) * sech * sech
}

/// Horvath's swell: long waves line up with the wind.
fn swell_factor(omega: f32, wp: f32, theta: f32, swell: f32) -> f32 {
    if swell <= 0.0 {
        return 1.0;
    }
    let s = 16.0 * (wp / omega).tanh() * swell * swell;
    (theta * 0.5).cos().abs().powf(2.0 * s)
}

/// Angular frequency of a wave of wavenumber `k` (rad/m) in water `depth`
/// deep (linear dispersion), rad/s.
pub fn dispersion(k: f32, depth: f32, g: f32) -> f32 {
    if depth.is_finite() {
        (g * k * (k * depth).tanh()).sqrt()
    } else {
        (g * k).sqrt()
    }
}

/// dω/dk at `k`.
pub fn dispersion_slope(k: f32, depth: f32, g: f32) -> f32 {
    let w = dispersion(k, depth, g).max(1e-6);
    if depth.is_finite() {
        let kh = k * depth;
        let th = kh.tanh();
        let sech2 = 1.0 - th * th;
        g * (th + kh * sech2) / (2.0 * w)
    } else {
        g / (2.0 * w)
    }
}
