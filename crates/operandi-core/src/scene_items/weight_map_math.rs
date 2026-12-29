//! Vertex Map Math into a weight map (spec SPEC-WEIGHT-EXTRAS v1.4,
//! WX-60..67): two sources, each read as Scale x (value + Offset), are
//! combined by an operation and blended into the destination.
//!
//! - WX-62 Written only where a source has a value, and only on the chosen
//!   points when there are any; other destination values stay.
//! - WX-63 A morph source gives one number by its Mode.
//! - WX-64 A source with no value on a point counts as 0 there. This is a
//!   deliberate difference: the reference reuses the value of the point
//!   before.
//! - WX-67 Add, Multiply, Average, Subtract or Divide; Amount blends:
//!   old x (1 - Amount) + Amount x result. The destination must exist.
//!
//! Dividing by zero isn't measured (WX-Q16): the point keeps its value.
//! Not offered: colour maps (as measured), absolute morphs, UV maps.
use crate::weight_map_values::refuse_corner_values;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// How a morph's offset becomes one number (WX-63).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceMode {
    /// The first component.
    #[default]
    Direct,
    /// The component at this index (0 X, 1 Y, 2 Z).
    Component(usize),
    /// The offset's length.
    Magnitude,
    /// The largest component.
    Maximum,
    /// The smallest component.
    Minimum,
}
impl SourceMode {
    fn read(self, v: DVec3) -> f64 {
        match self {
            Self::Direct => v.x,
            Self::Component(i) => v[i],
            Self::Magnitude => v.length(),
            Self::Maximum => v.max_element(),
            Self::Minimum => v.min_element(),
        }
    }
}

/// The map a source reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceMap {
    Weight(String),
    Morph(String, SourceMode),
}

/// One source: Scale x (value + Offset) (WX-60); scale 1 = 100 %.
#[derive(Clone, Debug, PartialEq)]
pub struct MathSource {
    pub map: SourceMap,
    pub scale: f64,
    pub offset: f64,
}

/// What is done with the two sources (WX-67).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MathOperation {
    #[default]
    Add,
    Multiply,
    Average,
    Subtract,
    Divide,
}
impl MathOperation {
    pub const ALL: [Self; 5] = [
        Self::Add,
        Self::Multiply,
        Self::Average,
        Self::Subtract,
        Self::Divide,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "Add",
            Self::Multiply => "Multiply",
            Self::Average => "Average",
            Self::Subtract => "Subtract",
            Self::Divide => "Divide",
        }
    }

    /// The operation named `word` in a script, whatever its case.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|op| op.label().eq_ignore_ascii_case(word))
    }

    /// `None` for a division by zero.
    fn run(self, a: f64, b: f64) -> Option<f64> {
        Some(match self {
            Self::Add => a + b,
            Self::Multiply => a * b,
            Self::Average => (a + b) / 2.,
            Self::Subtract => a - b,
            Self::Divide if b == 0. => return None,
            Self::Divide => a / b,
        })
    }
}

/// A whole Vertex Map Math edit.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightMapMath {
    /// The weight map written.
    pub destination: String,
    pub operation: MathOperation,
    /// How much of the result replaces the old value; 1 = 100 %.
    pub amount: f64,
    pub a: MathSource,
    /// Left out, the result is `a` alone (Add only).
    pub b: Option<MathSource>,
}

impl WeightMapMath {
    fn sources(&self) -> impl Iterator<Item = &MathSource> {
        std::iter::once(&self.a).chain(&self.b)
    }

    pub fn validate(&self) -> Result<()> {
        if !self.amount.is_finite() {
            return Err("Amount must be a number".into());
        }
        if self.b.is_none() && self.operation != MathOperation::Add {
            return Err(format!("{} needs a Source B", self.operation.label()));
        }
        for s in self.sources() {
            if !s.scale.is_finite() || !s.offset.is_finite() {
                return Err("Scale and Offset must be numbers".into());
            }
            if let SourceMap::Morph(_, SourceMode::Component(i)) = s.map
                && i > 2
            {
                return Err("Index is 0 (X), 1 (Y) or 2 (Z)".into());
            }
        }
        Ok(())
    }
}

/// `source`'s term (WX-60) at every point where its map has a value.
fn terms(mesh: &Mesh, source: &MathSource) -> Result<BTreeMap<u32, f64>> {
    let a = &mesh.attributes;
    let missing = |name: &str| format!("This mesh has no map \u{201c}{name}\u{201d}");
    let term = |value: f64| source.scale * (value + source.offset);
    match &source.map {
        SourceMap::Weight(name) => {
            let map = a.point_weights.get(name).ok_or_else(|| missing(name))?;
            refuse_corner_values(mesh, name)?;
            Ok(map.iter().map(|(&v, &w)| (v, term(w))).collect())
        }
        SourceMap::Morph(name, mode) => {
            let map = a.relative_morphs.get(name).ok_or_else(|| missing(name))?;
            if a.absolute_morphs.contains(name) {
                return Err("Vertex Map Math can't read an absolute morph yet".into());
            }
            Ok(map.iter().map(|(&v, &d)| (v, term(mode.read(d)))).collect())
        }
    }
}

/// Runs `math` on `mesh` for the points in `chosen` (empty: every point).
/// `false` when no value changed.
pub fn apply_math(mesh: &mut Mesh, chosen: &BTreeSet<u32>, math: &WeightMapMath) -> Result<bool> {
    math.validate()?;
    let name = &math.destination;
    let old = mesh.attributes.point_weights.get(name).ok_or_else(|| {
        format!(
            "Make the weight map \u{201c}{name}\u{201d} first; Math writes into a map that exists"
        )
    })?;
    refuse_corner_values(mesh, name)?;
    let a = terms(mesh, &math.a)?;
    let b = match &math.b {
        Some(source) => terms(mesh, source)?,
        None => BTreeMap::new(),
    };
    let mut new = old.clone();
    if math.amount != 0. {
        let read = |terms: &BTreeMap<u32, f64>, v: u32| terms.get(&v).copied().unwrap_or(0.);
        let points: BTreeSet<u32> = a.keys().chain(b.keys()).copied().collect();
        for v in points {
            if !(chosen.is_empty() || chosen.contains(&v)) {
                continue;
            }
            if let Some(result) = math.operation.run(read(&a, v), read(&b, v)) {
                let value = read(old, v) * (1. - math.amount) + math.amount * result;
                new.insert(v, value);
            }
        }
    }
    if new == *old {
        return Ok(false);
    }
    mesh.attributes.point_weights.insert(name.clone(), new);
    Ok(true)
}
