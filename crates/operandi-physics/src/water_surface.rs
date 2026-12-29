//! A water surface as anything floating on it, foam on it or a solver
//! next to it sees it: one height (and its motion) per horizontal point.
//!
//! Shared by every solver that makes a water surface (the ocean in
//! `ocean/`, shallow water) and everything that reads one (floating bodies
//! in `water_float.rs`, foam in `foam_field.rs`), so each side is written
//! once. Y is up, world metres, SI units. A surface is a snapshot at one
//! moment; [`WaterSpan`] blends two snapshots across a frame.
//!
//! Own design.

use crate::setup::Vec3;

/// The water at one horizontal point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSample {
    /// World Y of the surface, m.
    pub height: f32,
    /// Water above the bed there, m; `f32::INFINITY` for open (deep) water.
    pub depth: f32,
    /// Unit, pointing out of the water (up for a calm surface).
    pub normal: Vec3,
    /// The water's velocity at the surface, m/s.
    pub velocity: Vec3,
    /// How much foam is there, 0 to 1.
    pub foam: f32,
}

impl WaterSample {
    /// Calm, still water at `height`.
    pub fn calm(height: f32) -> WaterSample {
        WaterSample {
            height,
            depth: f32::INFINITY,
            normal: [0.0, 1.0, 0.0],
            velocity: [0.0; 3],
            foam: 0.0,
        }
    }
}

/// A water surface at one moment.
pub trait WaterSurface: Send + Sync {
    /// The water at world `(x, z)`; `None` where there is none (outside the
    /// solver's domain, or a dry cell).
    fn sample(&self, x: f32, z: f32) -> Option<WaterSample>;
}

/// A surface at the start and at the end of a frame: points in between
/// read a blend of the two, so floating bodies see the water move through
/// every substep without the solver making a surface each substep.
#[derive(Clone)]
pub struct WaterSpan {
    pub start: std::sync::Arc<dyn WaterSurface>,
    pub end: std::sync::Arc<dyn WaterSurface>,
}

impl WaterSpan {
    /// The same surface all through the frame.
    pub fn still(surface: std::sync::Arc<dyn WaterSurface>) -> WaterSpan {
        WaterSpan {
            start: surface.clone(),
            end: surface,
        }
    }

    /// The water at `(x, z)` at `t` through the frame (0 start, 1 end).
    /// Where only one end has water, that end's sample is used.
    pub fn sample(&self, x: f32, z: f32, t: f32) -> Option<WaterSample> {
        match (self.start.sample(x, z), self.end.sample(x, z)) {
            (Some(a), Some(b)) => Some(blend(a, b, t.clamp(0.0, 1.0))),
            (a, b) => a.or(b),
        }
    }
}

fn blend(a: WaterSample, b: WaterSample, t: f32) -> WaterSample {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let mix3 = |x: Vec3, y: Vec3| [mix(x[0], y[0]), mix(x[1], y[1]), mix(x[2], y[2])];
    let depth = if a.depth.is_finite() && b.depth.is_finite() {
        mix(a.depth, b.depth)
    } else {
        a.depth.max(b.depth)
    };
    let n = mix3(a.normal, b.normal);
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let normal = if len > 1e-6 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    };
    WaterSample {
        height: mix(a.height, b.height),
        depth,
        normal,
        velocity: mix3(a.velocity, b.velocity),
        foam: mix(a.foam, b.foam),
    }
}

/// Flat water at one height everywhere (a lake, a test, a stand-in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatWater {
    pub height: f32,
    /// The water's flow, m/s (a river's current).
    pub velocity: Vec3,
}

impl WaterSurface for FlatWater {
    fn sample(&self, _x: f32, _z: f32) -> Option<WaterSample> {
        Some(WaterSample {
            velocity: self.velocity,
            ..WaterSample::calm(self.height)
        })
    }
}
