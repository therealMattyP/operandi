//! Morph maps (spec vertex-maps-2026-12-22/SPEC-MORPHS.md v1.1, MRF-xx):
//! a named per-point shape stored beside the base mesh.
//!
//! - MRF-01 A *relative* morph stores an offset per point, an *absolute*
//!   morph a position. Both live in `MeshAttributes::relative_morphs`;
//!   the names in `MeshAttributes::absolute_morphs` are the absolute ones,
//!   so every tool that carries morph values carries both kinds.
//! - MRF-02/03 Sparse: a point may have no value (relative: no offset,
//!   absolute: at its base position). A stored zero is a value.
//! - MRF-04 No count limit.
//! - MRF-11 A new relative morph is empty; a new absolute morph holds every
//!   point's base position.
//! - MRF-14/15 With a morph picked, point-moving tools work on the morphed
//!   positions and write the morph (relative: new − base, absolute: new);
//!   the base stays put and points the edit didn't move keep what they had
//!   ([`lens_mesh`] then [`fold_mesh`]).
//! - MRF-18 Set Value on a morph ([`set_value`]).
//! - MRF-30 Apply Morph ([`apply_morph`]), with MRF-D01's rule for an
//!   absolute source into a picked relative morph. Absolute into absolute
//!   isn't specified and is refused.
//! - MRF-31 Clear removes every value (statistics_edit.rs `clear_map`).
use crate::{Mesh, Result};
use glam::DVec3;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// What a morph map stores per point (MRF-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphKind {
    /// An offset from the base position.
    Relative,
    /// A position.
    Absolute,
}
impl MorphKind {
    /// The word scripts use (`vertMap.new type:`): `morf` / `spot`, with
    /// the long names accepted too.
    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "morf" | "morph" | "relative" | "relativemorph" => Some(Self::Relative),
            "spot" | "absolute" | "absolutemorph" => Some(Self::Absolute),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Relative => "Relative Morph",
            Self::Absolute => "Absolute Morph",
        }
    }
}

/// The kind of `mesh`'s morph map `name`, `None` when it has none.
pub fn kind_of(mesh: &Mesh, name: &str) -> Option<MorphKind> {
    let a = &mesh.attributes;
    a.relative_morphs.contains_key(name).then(|| {
        if a.absolute_morphs.contains(name) {
            MorphKind::Absolute
        } else {
            MorphKind::Relative
        }
    })
}

/// MRF-10/11: adds an empty relative morph, or an absolute morph holding
/// every point's base position. Refuses a name the mesh already uses for
/// a morph.
pub fn new_morph(mesh: &mut Mesh, name: &str, kind: MorphKind, init: bool) -> Result<()> {
    if name.trim().is_empty() {
        return Err("A morph map needs a name".into());
    }
    if mesh.attributes.relative_morphs.contains_key(name) {
        return Err(format!(
            "This mesh already has a morph map \u{201c}{name}\u{201d}"
        ));
    }
    let values: BTreeMap<u32, DVec3> = match kind {
        MorphKind::Absolute if init => (0u32..).zip(mesh.vertices.iter().copied()).collect(),
        MorphKind::Relative | MorphKind::Absolute => BTreeMap::new(),
    };
    let a = &mut *mesh.attributes;
    a.relative_morphs.insert(name.to_owned(), values);
    if kind == MorphKind::Absolute {
        a.absolute_morphs.insert(name.to_owned());
    }
    Ok(())
}

/// Every point of `mesh` where morph `name` puts it (MRF-20): relative
/// base + offset, absolute the value or the base. `None` without the map.
pub fn morphed_points(mesh: &Mesh, name: &str) -> Option<Vec<DVec3>> {
    let map = mesh.attributes.relative_morphs.get(name)?;
    let absolute = mesh.attributes.absolute_morphs.contains(name);
    let mut out = mesh.vertices.clone();
    for (&v, &value) in map {
        if let Some(p) = out.get_mut(v as usize) {
            *p = if absolute { value } else { *p + value };
        }
    }
    Some(out)
}

/// Morph `name` as offsets from the base, whatever its kind: an absolute
/// value becomes value − base, so readers that add offsets (exports,
/// falloffs, Morph Influence) see the same shape. `None` without the map.
pub fn offsets<'a>(mesh: &'a Mesh, name: &str) -> Option<Cow<'a, BTreeMap<u32, DVec3>>> {
    let map = mesh.attributes.relative_morphs.get(name)?;
    if !mesh.attributes.absolute_morphs.contains(name) {
        return Some(Cow::Borrowed(map));
    }
    let base = &mesh.vertices;
    let out = map
        .iter()
        .filter_map(|(&v, &p)| Some((v, p - *base.get(v as usize)?)))
        .collect();
    Some(Cow::Owned(out))
}

/// Every morph of `mesh` by name, as [`offsets`].
pub fn all_offsets(mesh: &Mesh) -> impl Iterator<Item = (&String, Cow<'_, BTreeMap<u32, DVec3>>)> {
    (mesh.attributes.relative_morphs.keys()).filter_map(|n| Some((n, offsets(mesh, n)?)))
}

/// `mesh` with every absolute morph turned into offsets (value − base),
/// for writers that only know offset morphs; borrowed when it has none.
pub fn with_offsets(mesh: &Mesh) -> Cow<'_, Mesh> {
    if mesh.attributes.absolute_morphs.is_empty() {
        return Cow::Borrowed(mesh);
    }
    let maps: BTreeMap<String, BTreeMap<u32, DVec3>> = all_offsets(mesh)
        .map(|(n, o)| (n.clone(), o.into_owned()))
        .collect();
    let mut out = mesh.clone();
    let a = &mut *out.attributes;
    a.relative_morphs = maps;
    a.absolute_morphs.clear();
    Cow::Owned(out)
}

/// Where morph `name` puts point `v` (the base position without the map).
pub fn morphed_point(mesh: &Mesh, name: &str, v: u32) -> DVec3 {
    let base = mesh.vertices[v as usize];
    let a = &mesh.attributes;
    match a.relative_morphs.get(name).and_then(|m| m.get(&v)) {
        Some(&value) if a.absolute_morphs.contains(name) => value,
        Some(&offset) => base + offset,
        None => base,
    }
}

/// Moves points `moves` (point, new position) in morph `name` (MRF-14):
/// relative stores new − base, absolute the position; the base stays.
pub fn write_points(mesh: &mut Mesh, name: &str, moves: &[(u32, DVec3)]) {
    let absolute = mesh.attributes.absolute_morphs.contains(name);
    let base: Vec<DVec3> = moves
        .iter()
        .map(|&(v, _)| mesh.vertices[v as usize])
        .collect();
    if let Some(map) = mesh.attributes.relative_morphs.get_mut(name) {
        for (&(v, p), b) in moves.iter().zip(base) {
            map.insert(v, if absolute { p } else { p - b });
        }
    }
}

/// A copy of `mesh` drawn at morph `name`'s positions; everything else is
/// shared with `mesh`. `None` without the map.
pub fn lens_mesh(mesh: &Mesh, name: &str) -> Option<Mesh> {
    let vertices = morphed_points(mesh, name)?;
    Some(Mesh {
        vertices,
        ..mesh.clone_without_points()
    })
}

/// Turns `result`, an edit made on the morphed mesh `lensed` (from
/// [`lens_mesh`] of `base`), back into `base`'s positions plus the edit
/// written into morph `name` (MRF-14): every point the edit moved stores
/// its new offset (relative) or position (absolute); the others keep what
/// they had. `None` when the edit changed the topology (MRF-17: such
/// tools act on the base instead).
pub fn fold_mesh(base: &Mesh, lensed: &Mesh, result: &Mesh, name: &str) -> Option<Mesh> {
    if result.vertices.len() != base.vertices.len()
        || !(crate::Shared::same(&result.faces, &base.faces) || *result.faces == *base.faces)
    {
        return None;
    }
    let moved = crate::geometry::mesh::moved_points(&lensed.vertices, &result.vertices);
    // One copy of the points: the base's, under the result's other data.
    let mut out = Mesh {
        vertices: base.vertices.clone(),
        ..result.clone_without_points()
    };
    if moved.is_empty() {
        return Some(out);
    }
    let absolute = base.attributes.absolute_morphs.contains(name);
    let a = &mut *out.attributes;
    // A result whose attributes the tool rebuilt without the map (it
    // shouldn't) gets the base's map back first.
    let map = a
        .relative_morphs
        .entry(name.to_owned())
        .or_insert_with(|| base.attributes.relative_morphs[name].clone());
    for v in moved {
        let p = result.vertices[v as usize];
        let value = if absolute {
            p
        } else {
            p - base.vertices[v as usize]
        };
        map.insert(v, value);
    }
    if absolute {
        a.absolute_morphs.insert(name.to_owned());
    }
    Some(out)
}

/// MRF-18: Set Value on the points `points` of morph `name`: component
/// `axis` (0 X, 1 Y, 2 Z) becomes `value`. Relative: the offset's other
/// components become 0 where the point had no value. Absolute: the stored
/// position's other two are kept (a point with no value starts from its
/// base position).
pub fn set_value(
    mesh: &mut Mesh,
    name: &str,
    points: &[u32],
    axis: usize,
    value: f64,
) -> Result<()> {
    if axis > 2 {
        return Err("The component is 0 (X), 1 (Y) or 2 (Z)".into());
    }
    if !value.is_finite() {
        return Err("The value must be a number".into());
    }
    let kind = kind_of(mesh, name).ok_or_else(|| format!("No morph map \u{201c}{name}\u{201d}"))?;
    let n = mesh.vertices.len();
    let base: Vec<DVec3> = points
        .iter()
        .filter(|&&v| (v as usize) < n)
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let map = mesh
        .attributes
        .relative_morphs
        .get_mut(name)
        .expect("kind_of found the map");
    for (&v, b) in points.iter().filter(|&&v| (v as usize) < n).zip(base) {
        let start = match kind {
            MorphKind::Relative => DVec3::ZERO,
            MorphKind::Absolute => b,
        };
        let entry = map.entry(v).or_insert(start);
        entry[axis] = value;
    }
    Ok(())
}

/// MRF-30 Apply Morph: `amount` (1 = 100 %, may be negative or past 1)
/// of morph `source` goes into the base (no morph picked, `into` is
/// `None`) or into the picked morph `into`. The source is unchanged.
pub fn apply_morph(mesh: &mut Mesh, source: &str, amount: f64, into: Option<&str>) -> Result<()> {
    if !amount.is_finite() {
        return Err("The amount must be a number".into());
    }
    let from_kind =
        kind_of(mesh, source).ok_or_else(|| format!("No morph map \u{201c}{source}\u{201d}"))?;
    let values = mesh.attributes.relative_morphs[source].clone();
    let n = mesh.vertices.len();
    let Some(target) = into else {
        // Into the base: relative base += amount × offset, absolute
        // base += amount × (value − base), only where the source has a value.
        for (&v, &value) in values.iter().filter(|(v, _)| (**v as usize) < n) {
            let p = &mut mesh.vertices[v as usize];
            *p += amount
                * match from_kind {
                    MorphKind::Relative => value,
                    MorphKind::Absolute => value - *p,
                };
        }
        return Ok(());
    };
    let to_kind =
        kind_of(mesh, target).ok_or_else(|| format!("No morph map \u{201c}{target}\u{201d}"))?;
    let base = mesh.vertices.clone();
    let values: BTreeMap<u32, DVec3> = match (from_kind, to_kind) {
        (MorphKind::Relative, _) => values,
        // MRF-D01 (decided 2026-12-22): an absolute source adds
        // amount × (value − base), only where the value isn't the base.
        (MorphKind::Absolute, MorphKind::Relative) => values
            .into_iter()
            .filter(|(v, p)| (*v as usize) < n && *p != base[*v as usize])
            .map(|(v, p)| (v, p - base[v as usize]))
            .collect(),
        (MorphKind::Absolute, MorphKind::Absolute) => {
            return apply_absolute_into_absolute(mesh, &values, amount, target);
        }
    };
    let map = mesh
        .attributes
        .relative_morphs
        .get_mut(target)
        .expect("kind_of found the map");
    for (&v, &offset) in values.iter().filter(|(v, _)| (**v as usize) < n) {
        // A picked point with no value counts as zero offset (relative)
        // or its base position (absolute) and gets a value.
        let start = match to_kind {
            MorphKind::Relative => DVec3::ZERO,
            MorphKind::Absolute => base[v as usize],
        };
        *map.entry(v).or_insert(start) += amount * offset;
    }
    Ok(())
}

/// MRF-30, absolute source into the picked absolute morph `target`: at
/// each point where the source has a value, the picked value moves
/// `amount` of the way to it (T += amount × (S − T)); other points keep
/// theirs. A picked point with no value starts at its base position
/// (MRF-D04, decided 2026-12-22).
fn apply_absolute_into_absolute(
    mesh: &mut Mesh,
    source: &BTreeMap<u32, DVec3>,
    amount: f64,
    target: &str,
) -> Result<()> {
    let base = &mesh.vertices;
    let map = (mesh.attributes.relative_morphs.get_mut(target)).expect("kind_of found the map");
    for (&v, &s) in source {
        let Some(&b) = base.get(v as usize) else {
            continue;
        };
        let t = map.entry(v).or_insert(b);
        *t += amount * (s - *t);
    }
    Ok(())
}

impl Mesh {
    /// A copy of the mesh with an empty point list: its polygons, maps and
    /// attributes are shared, not copied.
    pub(crate) fn clone_without_points(&self) -> Mesh {
        Mesh {
            attributes: self.attributes.clone(),
            vertices: Vec::new(),
            faces: self.faces.clone(),
            uv_maps: self.uv_maps.clone(),
        }
    }
}

#[cfg(test)]
#[path = "morph_maps_tests.rs"]
mod tests;
