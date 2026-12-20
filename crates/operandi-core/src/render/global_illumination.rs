//! The Render item's Global Illumination tab rows beyond caustics
//! (render settings mapping plan, 2026-12-12): Ambient Light and Indirect
//! Illumination. Caustics live on `RenderSettings` itself (Direct
//! Caustics spec v1).
//!
//! Only rows Cycles renders with exist (Jason 2026-12-12: no values that
//! nothing backs). Ambient Intensity and Color are an even light from
//! every direction that the camera doesn't see; Indirect Illumination's
//! switch turns bounced light off matte surfaces on and off; its Bounces
//! row is Diffuse Depth itself.
use serde::{Deserialize, Serialize};

/// Most Ambient Intensity the panel takes, W/sr/m².
pub const MAX_AMBIENT_INTENSITY: f64 = 1e6;

/// The Global Illumination tab's rows. `Default` is what a scene saved
/// before the tab had them meant: no ambient light, bounced light on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GlobalIllumination {
    /// Ambient Intensity, W/sr/m²: radiance of an even light from every
    /// direction. 0 is none.
    pub ambient_intensity: f64,
    /// Ambient Color, linear RGB.
    pub ambient_color: [f64; 3],
    /// Indirect Illumination's Enable: light bounces off matte surfaces.
    /// Off leaves direct light, reflections and refractions.
    pub indirect: bool,
}

impl Default for GlobalIllumination {
    fn default() -> Self {
        Self {
            ambient_intensity: 0.0,
            ambient_color: [1.0; 3],
            indirect: true,
        }
    }
}

impl GlobalIllumination {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The ambient light's radiance (linear RGB): colour × intensity.
    pub fn ambient_radiance(&self) -> [f64; 3] {
        self.ambient_color.map(|c| c * self.ambient_intensity)
    }

    pub fn validate(&self) -> crate::Result<()> {
        let finite_in = |v: f64, hi: f64| v.is_finite() && (0.0..=hi).contains(&v);
        if !finite_in(self.ambient_intensity, MAX_AMBIENT_INTENSITY) {
            return Err(format!(
                "Ambient Intensity must be 0 to {MAX_AMBIENT_INTENSITY}"
            ));
        }
        if self.ambient_color.iter().any(|&c| !finite_in(c, 1e6)) {
            return Err("Ambient Color must be 0 or more".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_light_nothing() {
        let gi = GlobalIllumination::default();
        gi.validate().unwrap();
        assert_eq!(gi.ambient_radiance(), [0.0; 3]);
        assert!(gi.indirect);
    }

    #[test]
    fn ambient_radiance_is_colour_times_intensity() {
        let gi = GlobalIllumination {
            ambient_intensity: 2.0,
            ambient_color: [1.0, 0.5, 0.0],
            ..Default::default()
        };
        assert_eq!(gi.ambient_radiance(), [2.0, 1.0, 0.0]);
    }

    #[test]
    fn bad_values_are_refused() {
        for gi in [
            GlobalIllumination {
                ambient_intensity: -1.0,
                ..Default::default()
            },
            GlobalIllumination {
                ambient_color: [f64::NAN, 1.0, 1.0],
                ..Default::default()
            },
        ] {
            assert!(gi.validate().is_err(), "{gi:?}");
        }
    }
}
