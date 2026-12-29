//! How a swept profile changes along its path (CSW-70..88): its size and
//! its turn, each a list of keys over the path's length.
//!
//! A key's position is a fraction of the length of the whole path (CSW-72,
//! CSW-73), its value a fraction too: 1 is the profile's own size, or one
//! full turn. The values between keys come from the animation curves
//! (anim_curve.rs), whose Smooth Flat keys are the measured curve
//! (CSW-81..84): this is the one place that says which slopes a key's
//! shape means.
use crate::anim_curve::{self, Slope};
use crate::gradient::{Curve, Key, KeyShape};
use crate::path_tools::{PathKind, PathShape, PathTool, Section};
use crate::time_tick::Tick;
use crate::{Mesh, Result};
use glam::DVec3;

/// Keys furthest from the path: positions stay well inside what a curve's
/// time can hold.
const MOST_POSITION: f64 = 1e4;

/// Keys along a path, ready to read.
pub struct AlongPath(anim_curve::Curve);

impl AlongPath {
    /// Of two keys in one place the later one listed counts (CSW-88).
    pub fn new(keys: &Curve<f64>) -> Self {
        let mut curve = anim_curve::Curve::default();
        for k in &keys.keys {
            let slope = match k.shape {
                KeyShape::Smooth => Slope::SmoothFlat,
                KeyShape::Linear => Slope::Linear,
                // Holds the key before it up to this one (CSW-84).
                KeyShape::Stepped => Slope::Stepped,
            };
            let mut key = anim_curve::Key::new(Tick::from_seconds(k.at), k.out);
            (key.slope_in, key.slope_out) = (slope, slope);
            curve.put(key);
        }
        Self(curve)
    }
    /// The value at `position`, a fraction of the path's length; held
    /// outside the keys (CSW-71).
    pub fn at(&self, position: f64) -> f64 {
        self.0.value_at(Tick::from_seconds(position))
    }
}

/// One smooth key at the path's start: the same `value` all along.
pub fn constant(value: f64) -> Curve<f64> {
    Curve::single(value)
}

/// `keys` can be read, or why not; `what` names them.
pub fn check_keys(keys: &Curve<f64>, what: &str) -> Result<()> {
    if keys.keys.is_empty() {
        return Err(format!("{what} needs at least one key"));
    }
    if !keys.valid()
        || keys
            .keys
            .iter()
            .any(|k: &Key<f64>| k.at.abs() > MOST_POSITION)
    {
        return Err(format!(
            "{what}'s keys must be numbers, in order along the curve (at most {} of them)",
            crate::gradient::MAX_KEYS
        ));
    }
    Ok(())
}

/// The profile at one section, beside where the path puts it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ring {
    pub scale: f64,
    /// Radians about the path's direction.
    pub twist: f64,
}
impl Ring {
    pub const PLAIN: Self = Self {
        scale: 1.,
        twist: 0.,
    };
}

/// The size and turn keys of a sweep.
pub struct RingShape<'a> {
    pub scale: &'a Curve<f64>,
    pub twist: &'a Curve<f64>,
}

impl RingShape<'_> {
    /// Each of `path`'s sections' ring. A positive twist turns clockwise
    /// seen looking back along the path from its end (CSW-86).
    pub(crate) fn rings(&self, tool: &PathTool, path: &[Section]) -> Vec<Ring> {
        let (scale, twist) = (AlongPath::new(self.scale), AlongPath::new(self.twist));
        let lengths = Lengths::of(tool);
        path.iter()
            .map(|s| {
                let at = lengths.fraction(s.along);
                Ring {
                    scale: scale.at(at),
                    twist: -twist.at(at) * std::f64::consts::TAU,
                }
            })
            .collect()
    }
}

/// The length of a path up to places on it, measured along short steps.
struct Lengths {
    steps_per_span: usize,
    /// The length up to each step; the last is the whole path's.
    upto: Vec<f64>,
}

impl Lengths {
    /// Steps a span of a smooth path is measured in.
    const FINE: usize = 64;

    fn of(tool: &PathTool) -> Self {
        let c = &tool.curve;
        let (steps_per_span, points): (usize, Vec<DVec3>) = if c.kind == PathKind::Pen {
            let back = c.points.first().copied().filter(|_| c.closed);
            (1, c.points.iter().copied().chain(back).collect())
        } else {
            let shape = PathShape::of(c);
            let at = |k: usize| shape.point_at(k as f64 / Self::FINE as f64);
            let steps = shape.spans() * Self::FINE;
            (Self::FINE, (0..=steps).map(at).collect())
        };
        let mut upto = vec![0.];
        let mut length = 0.;
        for w in points.windows(2) {
            length += w[0].distance(w[1]);
            upto.push(length);
        }
        Self {
            steps_per_span,
            upto,
        }
    }

    /// How far along the whole path the place `along` (in spans) is, 0 to 1.
    fn fraction(&self, along: f64) -> f64 {
        let last = self.upto.len() - 1;
        let whole = self.upto[last];
        if whole <= 0. {
            return 0.;
        }
        let step = (along * self.steps_per_span as f64).clamp(0., last as f64);
        let k = (step.floor() as usize).min(last.saturating_sub(1));
        let (a, b) = (self.upto[k], self.upto[(k + 1).min(last)]);
        (a + (b - a) * (step - k as f64)) / whole
    }
}

/// Marks `mesh`'s polygons without area as meant (CSW-77: a ring at size 0
/// keeps its points and polygons).
pub(crate) fn admit_flat_polygons(mesh: &mut Mesh) {
    let flat: Vec<u32> = (0..mesh.faces.len())
        .filter(|&f| !mesh.is_polyline(f) && mesh.normal(f) == DVec3::ZERO)
        .map(|f| f as u32)
        .collect();
    if !flat.is_empty() {
        mesh.attributes.degenerate_faces.extend(flat);
    }
}
