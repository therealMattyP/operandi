//! Global Illumination ▸ Fast GI and ▸ Light Paths (Cycles placement spec
//! CP-11..CP-15) as Cycles' integrator takes them.
use operandi_core::render_settings::CyclesExtras;

/// The rows as a render uses them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GiRows {
    /// Fast GI: bounces before ambient occlusion stands in, its factor
    /// and distance (metres). `None` when Fast GI is off.
    pub fast_gi: Option<(u32, f32, f32)>,
    /// Direct, indirect, diffuse, glossy, transmission, emission.
    pub light_paths: [bool; 6],
}

impl Default for GiRows {
    fn default() -> Self {
        Self::from_rows(&CyclesExtras::default())
    }
}

impl GiRows {
    pub fn from_rows(c: &CyclesExtras) -> Self {
        Self {
            fast_gi: c.fast_gi.then_some((
                c.fast_gi_bounces,
                c.fast_gi_ao_factor as f32,
                c.fast_gi_ao_distance as f32,
            )),
            light_paths: c.light_paths.all(),
        }
    }
}

#[cfg(feature = "cycles")]
pub(crate) mod ffi {
    use super::GiRows;

    /// `OcGi` in operandi_cycles.h.
    #[repr(C)]
    pub(crate) struct OcGi {
        fast_gi: u32,
        ao_bounces: u32,
        ao_factor: f32,
        ao_distance: f32,
        light_paths: [u32; 6],
    }

    impl OcGi {
        pub(crate) fn new(g: &GiRows) -> Self {
            let (bounces, factor, distance) = g.fast_gi.unwrap_or((0, 0.0, 0.0));
            Self {
                fast_gi: g.fast_gi.is_some() as u32,
                ao_bounces: bounces,
                ao_factor: factor,
                ao_distance: distance,
                light_paths: g.light_paths.map(u32::from),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_reach_cycles_only_when_fast_gi_is_on() {
        let mut c = CyclesExtras::default();
        assert_eq!(GiRows::from_rows(&c), GiRows::default());
        assert!(GiRows::default().fast_gi.is_none());
        assert_eq!(GiRows::default().light_paths, [true; 6]);
        c.fast_gi_bounces = 3;
        assert!(GiRows::from_rows(&c).fast_gi.is_none());
        c.fast_gi = true;
        c.light_paths.glossy = false;
        let g = GiRows::from_rows(&c);
        assert_eq!(g.fast_gi, Some((3, 1.0, 10.0)));
        assert_eq!(g.light_paths, [true, true, true, false, true, true]);
    }
}
