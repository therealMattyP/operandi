//! Whole-map edits of a weight map's values (spec
//! vertex-maps-2026-12-22/SPEC-WEIGHT-EXTRAS.md, WX-xx): the maths. The
//! commands are in weight_map_edit.rs.
//!
//! - WX-01 Only the chosen points change; no choice means every point. A
//!   point with no value stays without one (Smooth is the exception,
//!   WX-82).
//! - WX-10 Clamp: values above Cutoff become Cutoff; negatives are left.
//! - WX-20/21 Quantize: each value goes to the nearest multiple of Amount,
//!   halves up (towards +infinity).
//! - WX-30/31 Jitter: each value gets its own random offset, uniform from
//!   -Amount to +Amount.
//! - WX-40/41 Cull: values below Cutoff are removed; Hollow keeps the ones
//!   next to a kept value, as a one-point ring.
//! - WX-70/71 Normalize: the chosen points' lowest value becomes Min and
//!   their highest Max. With no range (WX-72) they all become Max.
//! - WX-80..83 Smooth: in-place passes in point order.
//!
//! Weight maps that also hold per-polygon corner values are refused: what
//! these do to such corners isn't measured (WX-Q13).
//!
//! These are the direct edits. The Mesh Stack's Jitter, Remap and Smooth
//! Weight ops follow their own measured rules (meshop_weight_common.rs).
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// One edit of a weight map's values, with its settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeightMapEdit {
    /// WX-10.
    Clamp { cutoff: f64 },
    /// WX-20.
    Quantize { amount: f64 },
    /// WX-30, WX-31; the same seed gives the same offsets.
    Jitter { amount: f64, seed: u32 },
    /// WX-40, WX-41.
    Cull { cutoff: f64, hollow: bool },
    /// WX-70, WX-71; 1 = 100 %.
    Normalize { min: f64, max: f64 },
    /// WX-80..83; amount 1 = 100 %.
    Smooth { amount: f64, count: u32 },
}

/// The most passes one Smooth runs (as the Mesh Stack's Smooth Weight).
pub const MAX_SMOOTH_PASSES: u32 = 10_000;

impl WeightMapEdit {
    /// The undo step's name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Clamp { .. } => "Clamp Weight Map",
            Self::Quantize { .. } => "Quantize Weight Map",
            Self::Jitter { .. } => "Jitter Weight Map",
            Self::Cull { .. } => "Cull Weight Map",
            Self::Normalize { .. } => "Normalize Weight Map",
            Self::Smooth { .. } => "Smooth Weight Map",
        }
    }

    /// Refuses settings no value can be worked out from.
    pub fn validate(self) -> Result<()> {
        let numbers = match self {
            Self::Clamp { cutoff } | Self::Cull { cutoff, .. } => [cutoff, 0.],
            Self::Quantize { amount }
            | Self::Jitter { amount, .. }
            | Self::Smooth { amount, .. } => [amount, 0.],
            Self::Normalize { min, max } => [min, max],
        };
        if numbers.iter().any(|n| !n.is_finite()) {
            return Err("The settings must be numbers".into());
        }
        match self {
            Self::Quantize { amount } if amount <= 0. => {
                Err("Quantize needs an Amount above 0".into())
            }
            Self::Jitter { amount, .. } if amount < 0. => {
                Err("Jitter needs an Amount of 0 or more".into())
            }
            Self::Smooth { amount, .. } if amount < 0. => {
                Err("Smooth needs an Amount of 0 or more".into())
            }
            Self::Smooth { count, .. } if count > MAX_SMOOTH_PASSES => {
                Err(format!("Count must be at most {MAX_SMOOTH_PASSES}"))
            }
            _ => Ok(()),
        }
    }
}

/// Runs `edit` on weight map `name` of `mesh`, on the points in `chosen`
/// (empty: every point, WX-01). `false` when no value changed.
pub fn edit_weight_map(
    mesh: &mut Mesh,
    name: &str,
    chosen: &BTreeSet<u32>,
    edit: WeightMapEdit,
) -> Result<bool> {
    edit.validate()?;
    let old = mesh
        .attributes
        .point_weights
        .get(name)
        .ok_or_else(|| format!("No weight map \u{201c}{name}\u{201d}"))?;
    refuse_corner_values(mesh, name)?;
    let acts_on = |v: u32| chosen.is_empty() || chosen.contains(&v);
    let new = match edit {
        WeightMapEdit::Clamp { cutoff } => mapped(old, acts_on, |w| w.min(cutoff)),
        WeightMapEdit::Quantize { amount } => {
            mapped(old, acts_on, |w| (w / amount + 0.5).floor() * amount)
        }
        WeightMapEdit::Jitter { amount, seed } => jittered(old, acts_on, amount, seed),
        WeightMapEdit::Cull { cutoff, hollow } => culled(mesh, old, acts_on, cutoff, hollow),
        WeightMapEdit::Normalize { min, max } => normalized(old, acts_on, min, max),
        WeightMapEdit::Smooth { amount, count } => smoothed(mesh, old, acts_on, amount, count),
    };
    if new == *old {
        return Ok(false);
    }
    mesh.attributes.point_weights.insert(name.to_owned(), new);
    Ok(true)
}

/// WX-Q13: see the module notes.
pub(crate) fn refuse_corner_values(mesh: &Mesh, name: &str) -> Result<()> {
    let has_corners = mesh
        .attributes
        .corner_weights
        .get(name)
        .is_some_and(|rows| rows.iter().flatten().any(Option::is_some));
    if has_corners {
        return Err(format!(
            "\u{201c}{name}\u{201d} has different values per polygon at some points, which this command can't edit yet"
        ));
    }
    Ok(())
}

/// WX-30, WX-31. The random numbers are Operandi's own: one per point,
/// from the seed and the point's index.
fn jittered(
    map: &BTreeMap<u32, f64>,
    acts_on: impl Fn(u32) -> bool,
    amount: f64,
    seed: u32,
) -> BTreeMap<u32, f64> {
    let mut out = map.clone();
    for (&v, w) in out.iter_mut().filter(|(v, _)| acts_on(**v)) {
        let r = crate::vertex_map_texture::random01((u64::from(seed) << 32) | u64::from(v));
        *w += (2. * r - 1.) * amount;
    }
    out
}

/// WX-90, WX-91, the Weight tool: every point in `chosen` (empty: every
/// point) gets `weight`, or `weight` added to its value with `additive`; a
/// point with no value counts as 0 and gets one. No limits.
pub(crate) fn set_weights(
    mesh: &mut Mesh,
    name: &str,
    chosen: &BTreeSet<u32>,
    weight: f64,
    additive: bool,
) -> Result<()> {
    if !weight.is_finite() {
        return Err("Weight must be a number".into());
    }
    refuse_corner_values(mesh, name)?;
    let n = mesh.vertices.len() as u32;
    let map = mesh
        .attributes
        .point_weights
        .get_mut(name)
        .ok_or_else(|| format!("No weight map \u{201c}{name}\u{201d}"))?;
    let mut set = |v: u32| {
        let value = map.entry(v).or_insert(0.);
        *value = if additive { *value + weight } else { weight };
    };
    if chosen.is_empty() {
        (0..n).for_each(&mut set);
    } else {
        chosen.iter().copied().filter(|&v| v < n).for_each(&mut set);
    }
    Ok(())
}

/// `map` with `f` run on the values `acts_on` picks.
fn mapped(
    map: &BTreeMap<u32, f64>,
    acts_on: impl Fn(u32) -> bool,
    f: impl Fn(f64) -> f64,
) -> BTreeMap<u32, f64> {
    map.iter()
        .map(|(&v, &w)| (v, if acts_on(v) { f(w) } else { w }))
        .collect()
}

/// WX-40, WX-41: "kept" is judged on the values before the cull.
fn culled(
    mesh: &Mesh,
    map: &BTreeMap<u32, f64>,
    acts_on: impl Fn(u32) -> bool,
    cutoff: f64,
    hollow: bool,
) -> BTreeMap<u32, f64> {
    let kept = |v: u32| map.get(&v).is_some_and(|&w| w >= cutoff);
    let mut ring = BTreeSet::new();
    if hollow {
        for (a, b) in mesh.edges() {
            if kept(a) {
                ring.insert(b);
            }
            if kept(b) {
                ring.insert(a);
            }
        }
    }
    map.iter()
        .filter(|&(&v, _)| !acts_on(v) || kept(v) || ring.contains(&v))
        .map(|(&v, &w)| (v, w))
        .collect()
}

/// WX-70..72. Points with no value stay without one.
fn normalized(
    map: &BTreeMap<u32, f64>,
    acts_on: impl Fn(u32) -> bool,
    min: f64,
    max: f64,
) -> BTreeMap<u32, f64> {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (_, &w) in map.iter().filter(|&(&v, _)| acts_on(v)) {
        low = low.min(w);
        high = high.max(w);
    }
    if low == high {
        return mapped(map, acts_on, |_| max);
    }
    let scale = (max - min) / (high - low);
    mapped(map, acts_on, |w| min + (w - low) * scale)
}

/// WX-80..83: each pass visits the points in order and reads what it has
/// already written. A point with no value counts as 0 and gets a value.
fn smoothed(
    mesh: &Mesh,
    map: &BTreeMap<u32, f64>,
    acts_on: impl Fn(u32) -> bool,
    amount: f64,
    count: u32,
) -> BTreeMap<u32, f64> {
    if amount == 0. || count == 0 {
        return map.clone();
    }
    let n = mesh.vertices.len();
    let mut near = vec![Vec::new(); n];
    for (a, b) in mesh.edges() {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    let mut now = vec![0.; n];
    for (&v, &w) in map {
        if let Some(slot) = now.get_mut(v as usize) {
            *slot = w;
        }
    }
    let points: Vec<u32> = (0..n as u32).filter(|&v| acts_on(v)).collect();
    for _ in 0..count {
        for &v in &points {
            let around = &near[v as usize];
            let sum: f64 = around.iter().map(|&u| now[u as usize]).sum();
            now[v as usize] =
                (now[v as usize] + amount * sum) / (1. + amount * around.len() as f64);
        }
    }
    let mut out = map.clone();
    out.extend(points.into_iter().map(|v| (v, now[v as usize])));
    out
}
