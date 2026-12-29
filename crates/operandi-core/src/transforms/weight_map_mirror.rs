//! Mirror a weight map across the symmetry plane (SPEC-WEIGHT-EXTRAS v1.6,
//! WX-100..102).
//!
//! - Into the same map: the + side's values go onto their − partners, then
//!   − side values onto partners that had none (WX-101: the + side wins, as
//!   for morphs, MRF-D03).
//! - Into another map, made when it is new: the whole source reflected,
//!   both sides; points on the plane get their own value (WX-100a). The
//!   source stays as it is.
//! - With points selected, only their partners are written (WX-100c).
//! - The destination's other values are kept (WX-100b).
use crate::symmetry::{Side, Symmetry, match_tolerance, partners_of};
use crate::weight_map_values::refuse_corner_values;
use crate::{Editor, Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Mirrors weight map `source` of `mesh` into `dest`, with the points
/// `selected` as the sources when not empty. False when nothing changed.
pub fn mirror_weight_map(
    mesh: &mut Mesh,
    symmetry: Symmetry,
    source: &str,
    dest: &str,
    selected: &BTreeSet<u32>,
) -> Result<bool> {
    refuse_corner_values(mesh, source)?;
    refuse_corner_values(mesh, dest)?;
    let writes = mirrored_values(mesh, symmetry, source, dest == source, selected);
    let maps = &mut mesh.attributes.point_weights;
    let mut result = maps.get(dest).cloned().unwrap_or_default();
    result.extend(writes);
    if maps.get(dest) == Some(&result) {
        return Ok(false);
    }
    maps.insert(dest.to_owned(), result);
    Ok(true)
}

/// The values Mirror writes, by destination point.
fn mirrored_values(
    mesh: &Mesh,
    symmetry: Symmetry,
    source: &str,
    in_place: bool,
    selected: &BTreeSet<u32>,
) -> BTreeMap<u32, f64> {
    let Some(values) = mesh.attributes.point_weights.get(source) else {
        return BTreeMap::new();
    };
    let sources: Vec<u32> = values
        .keys()
        .copied()
        .filter(|&v| (v as usize) < mesh.vertices.len())
        .filter(|v| selected.is_empty() || selected.contains(v))
        .collect();
    let tolerance = match_tolerance(mesh);
    let side = |v: u32| symmetry.side(mesh.vertices[v as usize], tolerance);
    let partners = partners_of(mesh, symmetry, &sources);
    let mut out = BTreeMap::new();
    for (&v, partner) in sources.iter().zip(partners) {
        // A point on the plane is its own partner.
        let to = if side(v) == Some(Side::Plane) {
            Some(v)
        } else {
            partner.filter(|&p| p != v)
        };
        let Some(to) = to else { continue };
        let loses = in_place
            && selected.is_empty()
            && side(v) == Some(Side::Negative)
            && values.contains_key(&to);
        if !loses {
            out.insert(to, values[&v]);
        }
    }
    out
}

impl Editor {
    /// `operandi.weightMap.mirror` on every active mesh with weight map
    /// `source`. One undo step; refused with Symmetry off.
    pub(crate) fn mirror_weight_map(&mut self, source: &str, dest: &str) -> Result<()> {
        self.require_idle()?;
        let symmetry = self.active_symmetry();
        if symmetry.axis.is_none() {
            return Err("Turn Symmetry on to mirror a weight map".into());
        }
        let dest = dest.trim();
        if dest.is_empty() {
            return Err("Name the destination weight map".into());
        }
        self.change_weight_map(source, "Mirror Weight Map", |mesh, points| {
            mirror_weight_map(mesh, symmetry, source, dest, points)
        })
    }
}
