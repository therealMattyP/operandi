//! MRF-34 Mirror a morph map across the symmetry plane (SPEC-MORPHS v1.1):
//! each point writes its value, reflected, to its mirror partner.
//!
//! - Selected points are the sources; with nothing selected the + side
//!   writes first, then − side points whose partner had no value
//!   (MRF-D03: the + side wins).
//! - Relative: the offset with the plane's normal component negated.
//!   Absolute: the position reflected across the plane (MRF-D02).
//! - Destination: the source itself, an existing map of the same kind
//!   (its other values stay) or a new name (a new map of the same kind
//!   holding only the written values).
//! - Points on the plane and points without a partner write nothing
//!   (*provisional*, MRF-Q06 is open).
use crate::morph_maps::{self, MorphKind};
use crate::symmetry::{Side, Symmetry, match_tolerance, partners_of};
use crate::{Editor, Mesh, Result};
use glam::DVec3;
use std::collections::BTreeMap;

/// Mirrors morph `source` of `mesh` into `dest` across `symmetry`, with
/// `selected` (point indices) as the sources when not empty.
pub fn mirror_morph(
    mesh: &mut Mesh,
    symmetry: Symmetry,
    source: &str,
    dest: &str,
    selected: &[u32],
) -> Result<()> {
    if symmetry.axis.is_none() {
        return Err("Turn Symmetry on to mirror a morph map".into());
    }
    let kind = morph_maps::kind_of(mesh, source)
        .ok_or_else(|| format!("No morph map \u{201c}{source}\u{201d}"))?;
    let dest = dest.trim();
    if dest.is_empty() {
        return Err("Name the destination morph map".into());
    }
    match morph_maps::kind_of(mesh, dest) {
        Some(k) if k != kind => {
            return Err(format!(
                "\u{201c}{dest}\u{201d} is a {} map; mirror into a {} map",
                k.label(),
                kind.label()
            ));
        }
        None if mesh.attributes.point_weights.contains_key(dest) => {
            return Err(format!("\u{201c}{dest}\u{201d} is not a morph map"));
        }
        _ => {}
    }
    let writes = mirrored_values(mesh, symmetry, source, kind, selected);
    let a = &mut *mesh.attributes;
    let map = a.relative_morphs.entry(dest.to_owned()).or_default();
    map.extend(writes);
    if kind == MorphKind::Absolute {
        a.absolute_morphs.insert(dest.to_owned());
    }
    Ok(())
}

/// The values Mirror writes, by destination point.
fn mirrored_values(
    mesh: &Mesh,
    symmetry: Symmetry,
    source: &str,
    kind: MorphKind,
    selected: &[u32],
) -> BTreeMap<u32, DVec3> {
    let values = &mesh.attributes.relative_morphs[source];
    let tolerance = match_tolerance(mesh);
    let reflect = |v: DVec3| match kind {
        MorphKind::Relative => symmetry.mirror_vector(v),
        MorphKind::Absolute => symmetry.mirror(v),
    };
    let side = |v: u32| symmetry.side(mesh.vertices[v as usize], tolerance);
    let candidates: Vec<u32> = if selected.is_empty() {
        values.keys().copied().collect()
    } else {
        (selected.iter().copied())
            .filter(|v| values.contains_key(v))
            .collect()
    };
    let candidates: Vec<u32> = (candidates.into_iter())
        .filter(|&v| (v as usize) < mesh.vertices.len())
        .collect();
    let partners = partners_of(mesh, symmetry, &candidates);
    let pairs = candidates
        .iter()
        .zip(&partners)
        .filter_map(|(&v, p)| Some((v, (*p).filter(|&p| p != v)?)))
        .filter(|&(v, _)| matches!(side(v), Some(Side::Positive | Side::Negative)));
    let mut out = BTreeMap::new();
    if !selected.is_empty() {
        for (v, p) in pairs {
            out.insert(p, reflect(values[&v]));
        }
        return out;
    }
    let pairs: Vec<(u32, u32)> = pairs.collect();
    for &(v, p) in pairs
        .iter()
        .filter(|(v, _)| side(*v) == Some(Side::Positive))
    {
        out.insert(p, reflect(values[&v]));
    }
    for &(v, p) in pairs
        .iter()
        .filter(|(v, _)| side(*v) == Some(Side::Negative))
    {
        if !values.contains_key(&p) {
            out.insert(p, reflect(values[&v]));
        }
    }
    out
}

impl Editor {
    /// `operandi.morph.mirror` on every active mesh with morph `source` (MRF-34).
    /// One undo step; refused, changing nothing, with Symmetry off.
    pub(crate) fn mirror_morph(&mut self, source: &str, dest: &str) -> Result<()> {
        self.require_idle()?;
        let symmetry = self.active_symmetry();
        if symmetry.axis.is_none() {
            return Err("Turn Symmetry on to mirror a morph map".into());
        }
        let ids: Vec<u64> = (self.scene.active_meshes().into_iter())
            .filter(|&id| {
                (self.scene.item(id))
                    .is_some_and(|i| i.mesh.attributes.relative_morphs.contains_key(source))
            })
            .collect();
        if ids.is_empty() {
            return Err(format!(
                "No active mesh has a morph map \u{201c}{source}\u{201d}"
            ));
        }
        let before = self.scene.clone();
        for id in ids {
            let selected = self.scene.selection.vertices_of(id).to_vec();
            let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
            if let Err(e) = mirror_morph(&mut item.mesh, symmetry, source, dest, &selected) {
                self.scene = before;
                return Err(e);
            }
        }
        self.record("Mirror Morph".into(), before);
        Ok(())
    }
}

#[cfg(test)]
#[path = "morph_mirror_tests.rs"]
mod tests;
