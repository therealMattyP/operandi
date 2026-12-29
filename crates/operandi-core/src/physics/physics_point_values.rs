//! Simulated points shown by their values (physics plan section 13,
//! derived output): what the simulation values of particles and material
//! points change in what is shown, never in the simulation.
//!
//! * `scale` multiplies a point's size: the viewport's balls and a
//!   Replicator's copies grow and shrink with it (a spark that shrinks as
//!   it cools, a pebble picked bigger by a rule).
//! * `swollen`, which the solver writes for a material point that swells
//!   (`swell`), multiplies its size too: a Particle Surface's blob and a
//!   copy grow with the point, so a far-swollen body shows whole and not
//!   as layers of small blobs with gaps between them.
//! * `member` picks which of a Replicator's prototypes a point shows
//!   (rounded, held to the prototypes there are).
//! * Every value becomes a weight map of its own name on the shown
//!   points, for a Replicator's point source and for scripts.
//!
//! The solver never reads these names, so setting them changes nothing
//! that is simulated. Names are Operandi's own and *provisional*
//! (PHYS-Q46).
#[cfg(feature = "physics")]
use operandi_physics as op;

use crate::TypedMap;
use crate::physics_particles::PointData;

/// The value that multiplies a shown point's size.
pub const SCALE: &str = "scale";
/// The value that picks a shown point's prototype.
pub const MEMBER: &str = "member";

/// `values` (one per point of `data`) on `data`: sizes times `scale` and
/// `swollen`, prototypes from `member`, and every value kept by name.
#[cfg(feature = "physics")]
pub(crate) fn apply(data: &mut PointData, values: &op::values::Values) {
    let n = data.len();
    for name in [SCALE, op::values::SWOLLEN] {
        if let Some(scale) = values.get(name) {
            data.sizes.resize(n, 1.0);
            for (size, &s) in data.sizes.iter_mut().zip(scale) {
                *size *= shown_scale(s);
            }
        }
    }
    if let Some(member) = values.get(MEMBER) {
        data.members.resize(n, 0);
        for (m, &v) in data.members.iter_mut().zip(member) {
            *m = picked(v, data.prototypes);
        }
    }
    data.values = (values.channels.iter())
        .filter(|c| c.data.len() == n)
        .map(|c| (c.name.clone(), c.data.clone()))
        .collect();
    data.values.sort_by(|a, b| a.0.cmp(&b.0));
}

/// A `scale` value as a size factor: below 0 is 0 (the point shows
/// nothing), and a value that isn't a number leaves the size be.
#[cfg(feature = "physics")]
fn shown_scale(s: f32) -> f64 {
    if s.is_finite() {
        f64::from(s.max(0.0))
    } else {
        1.0
    }
}

/// A `member` value as a prototype: the nearest whole number, held to
/// `0..prototypes`.
#[cfg(feature = "physics")]
fn picked(v: f32, prototypes: u32) -> u32 {
    let last = prototypes.max(1) - 1;
    if !v.is_finite() {
        return 0;
    }
    (v.round().max(0.0) as u32).min(last)
}

/// One weight map per value of `data`, named after it.
pub(crate) fn value_maps(data: &PointData) -> impl Iterator<Item = (String, TypedMap)> + '_ {
    data.values.iter().map(|(name, v)| {
        let map = TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: (v.iter().enumerate())
                .map(|(i, &x)| (i as u32, vec![f64::from(x)]))
                .collect(),
            corners: Vec::new(),
        };
        (name.clone(), map)
    })
}

/// Shows simulated points in colours by one of their values: a point
/// at `from` or below takes `low`, at `to` or above `high`, and between
/// them a blend. Only the viewport's drawing reads it. An empty `value`
/// (the default) keeps the item's one colour, as does a value the points
/// don't carry. Names are Operandi's own and provisional (PHYS-Q74).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorByValue {
    pub value: String,
    /// Linear RGB, 0 to 1.
    pub low: [f64; 3],
    pub high: [f64; 3],
    pub from: f64,
    pub to: f64,
}

impl Default for ColorByValue {
    fn default() -> Self {
        Self {
            value: String::new(),
            low: [0.15, 0.35, 1.0],
            high: [1.0, 0.2, 0.1],
            from: 0.0,
            to: 1.0,
        }
    }
}

impl ColorByValue {
    /// Whether it colours anything: a value is named.
    pub fn is_on(&self) -> bool {
        !self.value.is_empty()
    }

    /// Whether it is as made (so it isn't saved).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The colour of a point whose value is `v` (sRGB bytes).
    pub fn color_of(&self, v: f32) -> [u8; 3] {
        let span = self.to - self.from;
        let t = if span.abs() < 1e-12 {
            if f64::from(v) >= self.to { 1.0 } else { 0.0 }
        } else {
            ((f64::from(v) - self.from) / span).clamp(0.0, 1.0)
        };
        let t = if t.is_finite() { t } else { 0.0 };
        [0, 1, 2].map(|c| {
            let linear = self.low[c] + (self.high[c] - self.low[c]) * t;
            linear_to_byte(linear)
        })
    }

    /// Every point's colour in `data`, in point order; `None` while it is
    /// off or the points don't carry its value.
    pub fn colors(&self, data: &PointData) -> Option<Vec<[u8; 3]>> {
        if !self.is_on() {
            return None;
        }
        let (_, values) = data.values.iter().find(|(name, _)| *name == self.value)?;
        Some(values.iter().map(|&v| self.color_of(v)).collect())
    }
}

/// A linear 0..1 channel as an sRGB byte.
fn linear_to_byte(v: f64) -> u8 {
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// One change to a [`ColorByValue`].
#[derive(Clone, Debug, PartialEq)]
pub enum ColorEdit {
    Value(String),
    Low([f64; 3]),
    High([f64; 3]),
    From(f64),
    To(f64),
}

impl ColorEdit {
    pub fn label(&self) -> &'static str {
        match self {
            ColorEdit::Value(_) => "Color By",
            ColorEdit::Low(_) => "Low Color",
            ColorEdit::High(_) => "High Color",
            ColorEdit::From(_) => "Color From",
            ColorEdit::To(_) => "Color To",
        }
    }

    /// Refuses a colour outside 0 to 1, a range that isn't a number, or a
    /// name that isn't a value's.
    pub fn check(&self) -> crate::Result<()> {
        let unit = |c: &[f64; 3]| c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v));
        match self {
            ColorEdit::Value(name)
                if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                Err("Color By is a value's name: letters, digits and _".into())
            }
            ColorEdit::Low(c) | ColorEdit::High(c) if !unit(c) => {
                Err("A colour's channels go from 0 to 1".into())
            }
            ColorEdit::From(v) | ColorEdit::To(v) if !v.is_finite() || v.abs() > 1.0e9 => {
                Err("Color From and To must be numbers within 1e9".into())
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&self, c: &mut ColorByValue) {
        match self {
            ColorEdit::Value(v) => c.value = v.clone(),
            ColorEdit::Low(v) => c.low = *v,
            ColorEdit::High(v) => c.high = *v,
            ColorEdit::From(v) => c.from = *v,
            ColorEdit::To(v) => c.to = *v,
        }
    }

    /// The edit for command attribute `attr` (colorBy, colorLow,
    /// colorHigh, colorFrom, colorTo) with `value`; `None` for another
    /// attribute.
    pub fn from_command(
        attr: &str,
        value: Option<&serde_json::Value>,
    ) -> Option<crate::Result<Self>> {
        use serde_json::Value;
        let number = || -> crate::Result<f64> {
            match value {
                Some(Value::Number(n)) => n.as_f64().ok_or_else(|| "value is a number".into()),
                Some(Value::String(s)) => s.trim().parse().map_err(|_| "value is a number".into()),
                _ => Err("value is a number".into()),
            }
        };
        let color = || -> crate::Result<[f64; 3]> {
            let bad = || "value is a colour [r, g, b], 0 to 1".to_string();
            let list: Vec<f64> = match value {
                Some(Value::Array(v)) => v
                    .iter()
                    .map(|x| x.as_f64().ok_or_else(bad))
                    .collect::<crate::Result<_>>()?,
                Some(Value::String(s)) => (s
                    .trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(','))
                .map(|p| p.trim().parse().map_err(|_| bad()))
                .collect::<crate::Result<_>>()?,
                _ => return Err(bad()),
            };
            match list[..] {
                [r, g, b] => Ok([r, g, b]),
                _ => Err(bad()),
            }
        };
        Some(match attr {
            "colorBy" => match value {
                Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => {
                    Ok(ColorEdit::Value(String::new()))
                }
                Some(Value::String(s)) => Ok(ColorEdit::Value(s.trim().to_string())),
                Some(Value::Null) => Ok(ColorEdit::Value(String::new())),
                _ => Err("value is a value's name, or none".into()),
            },
            "colorLow" => color().map(ColorEdit::Low),
            "colorHigh" => color().map(ColorEdit::High),
            "colorFrom" => number().map(ColorEdit::From),
            "colorTo" => number().map(ColorEdit::To),
            _ => return None,
        })
    }
}

/// Whether any Particles item or material body colours its points by a
/// value (the `color_by_value` scene feature).
pub(crate) fn has_color_by(scene: &crate::Scene) -> bool {
    scene.items.iter().any(|i| {
        i.particles().is_some_and(|p| !p.color_by.is_default())
            || i.continuum().is_some_and(|c| !c.color_by.is_default())
            || i.whitewater().is_some_and(|w| !w.color_by.is_default())
    })
}

#[cfg(all(test, feature = "physics"))]
mod tests {
    use super::*;

    fn values(name: &str, data: Vec<f32>) -> op::values::Values {
        op::values::Values {
            channels: vec![op::values::Channel {
                name: name.into(),
                data,
            }],
        }
    }

    fn three(prototypes: u32) -> PointData {
        PointData {
            ids: vec![1, 2, 3],
            positions: vec![glam::DVec3::ZERO; 3],
            sizes: vec![1.0, 2.0, 1.0],
            members: vec![0; 3],
            prototypes,
            ..Default::default()
        }
    }

    #[test]
    fn scale_multiplies_the_size_and_a_bad_one_is_left_out() {
        let mut d = three(1);
        apply(&mut d, &values(SCALE, vec![0.5, 0.5, f32::NAN]));
        assert_eq!(d.sizes, vec![0.5, 1.0, 1.0]);
        let mut d = three(1);
        apply(&mut d, &values(SCALE, vec![-1.0, 3.0, 1.0]));
        assert_eq!(d.sizes, vec![0.0, 6.0, 1.0]);
    }

    #[test]
    fn a_swollen_point_shows_that_much_bigger_times_its_scale() {
        let mut d = three(1);
        apply(&mut d, &values(op::values::SWOLLEN, vec![3.0, 1.5, 1.0]));
        assert_eq!(d.sizes, vec![3.0, 3.0, 1.0]);
        let mut d = three(1);
        let mut both = values(SCALE, vec![0.5, 1.0, 2.0]);
        both.channels.push(op::values::Channel {
            name: op::values::SWOLLEN.into(),
            data: vec![2.0, 2.0, 2.0],
        });
        apply(&mut d, &both);
        assert_eq!(d.sizes, vec![1.0, 4.0, 4.0]);
    }

    #[test]
    fn member_picks_a_prototype_there_is() {
        let mut d = three(3);
        apply(&mut d, &values(MEMBER, vec![1.4, 7.0, -2.0]));
        assert_eq!(d.members, vec![1, 2, 0]);
        let mut d = three(1);
        apply(&mut d, &values(MEMBER, vec![1.0, 2.0, f32::INFINITY]));
        assert_eq!(d.members, vec![0, 0, 0]);
    }

    #[test]
    fn every_value_is_kept_by_name_and_becomes_a_map() {
        let mut d = three(1);
        let mut v = values("temp", vec![300.0, 900.0, 1200.0]);
        v.channels.push(op::values::Channel {
            name: "heat".into(),
            data: vec![1.0, 2.0, 3.0],
        });
        apply(&mut d, &v);
        let names: Vec<&str> = d.values.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["heat", "temp"]);
        let maps: Vec<(String, TypedMap)> = value_maps(&d).collect();
        assert_eq!(maps[1].0, "temp");
        assert_eq!(maps[1].1.points[&2], vec![1200.0]);
        assert_eq!(d.sizes, vec![1.0, 2.0, 1.0], "no scale: sizes as they were");
    }
}
