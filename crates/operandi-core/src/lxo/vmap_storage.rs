//! Where LXO's absolute morphs live on a mesh, in one place for both
//! directions.
//!
//! An absolute morph (`SPOT`) is stored with the relative morphs in
//! `relative_morphs`, its name in `absolute_morphs`, its values positions
//! (MRF-01; a missing point sits at its base position, MRF-02). Typed maps
//! of kind `absolute_position3` (from other formats) are absolute morphs
//! too and are exported the same way.
use crate::Mesh;
use glam::DVec3;
use std::collections::BTreeMap;

const ABSOLUTE_KIND: &str = "absolute_position3";

/// Stores an absolute morph read from a file (`SPOT`).
pub(super) fn put_absolute_morph(mesh: &mut Mesh, name: &str, values: BTreeMap<u32, DVec3>) {
    let a = &mut mesh.attributes;
    a.relative_morphs
        .entry(name.to_owned())
        .or_default()
        .extend(values);
    a.absolute_morphs.insert(name.to_owned());
}

/// The mesh's absolute morph `name`: each stored point's position. `None`
/// when `name` isn't an absolute morph.
pub(super) fn absolute_morph(mesh: &Mesh, name: &str) -> Option<BTreeMap<u32, DVec3>> {
    let a = &mesh.attributes;
    if a.absolute_morphs.contains(name) {
        return a.relative_morphs.get(name).cloned();
    }
    let map = a.typed_maps.get(name)?;
    (map.kind == ABSOLUTE_KIND).then(|| {
        map.points
            .iter()
            .map(|(&v, p)| (v, DVec3::new(p[0], p[1], p[2])))
            .collect()
    })
}

/// Whether the absolute morph `name` also holds per-corner positions,
/// which LXO can't carry (LXV-Q02). Only typed maps can.
pub(super) fn absolute_has_corners(mesh: &Mesh, name: &str) -> bool {
    let a = &mesh.attributes;
    !a.absolute_morphs.contains(name)
        && (a.typed_maps.get(name)).is_some_and(|m| {
            m.kind == ABSOLUTE_KIND && m.corners.iter().flatten().any(Option::is_some)
        })
}

/// The UV maps, named in file order, that don't fit on one mesh: a mesh
/// holds `MAX_UV_MAPS`, one of them always "Texture". They are left out
/// with a note, so the rest of the scene still opens.
pub(super) fn uv_maps_past_the_limit<'a>(
    names: impl Iterator<Item = &'a str>,
) -> std::collections::BTreeSet<String> {
    let mut kept = std::collections::BTreeSet::from(["Texture"]);
    let mut extra = std::collections::BTreeSet::new();
    for name in names {
        if kept.len() < crate::mesh::MAX_UV_MAPS {
            kept.insert(name);
        } else if !kept.contains(name) {
            extra.insert(name.to_owned());
        }
    }
    extra
}

/// The import report's note for them.
pub(super) fn extra_uv_maps_note(mesh: &str, extra: usize) -> String {
    format!(
        "{mesh}: {extra} UV map(s) left out (a mesh holds at most {})",
        crate::mesh::MAX_UV_MAPS
    )
}
