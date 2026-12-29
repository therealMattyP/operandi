//! Morph maps through the flat interchange formats (spec
//! SPEC-FBX-GLTF-MORPHS, FXM-xx / GLM-xx), shared by the FBX and glTF
//! readers and writers.
//!
//! - Export: every morph map, in the mesh's kept order, as offsets from
//!   the base (an absolute map as value − base, FXM-03 / GLM-01). Only
//!   points whose offset isn't zero are listed (FXM-03 v1.1).
//! - Import: each blend shape or morph target becomes a relative morph
//!   map, the file's order kept (FXM-10 / GLM-02).
//! - Strength: FBX DeformPercent and glTF weights carry each map's Morph
//!   Influence Strength at the current frame out (FXM-04/05, GLM-01) and
//!   come back in as Morph Influences with keys (FXM-11, GLM-02).
use crate::Mesh;
use crate::anim_curve::{Key, Slope};
use crate::animation::ChannelKey;
use crate::meshops::meshop_morph_influence::{
    MorphInfluenceOp, add_morph_influence, morph_influences,
};
use crate::scene_items::{morph_maps, vertex_map_order};
use crate::statistics::MapKind;
use crate::time_tick::Tick;
use glam::{DMat3, DMat4, DVec3};
use std::collections::BTreeMap;

/// One morph map to write: its name and the offset of every point that
/// moves, by point index.
pub(super) struct ExportMorph {
    pub name: String,
    pub offsets: BTreeMap<u32, DVec3>,
}

/// The mesh's morph maps to write, in kept order (FXM-02, GLM-01).
pub(super) fn exported(mesh: &Mesh) -> Vec<ExportMorph> {
    vertex_map_order::ordered(mesh, MapKind::Morph)
        .into_iter()
        .filter_map(|name| {
            let offsets = morph_maps::offsets(mesh, &name)?
                .iter()
                .filter(|(_, d)| **d != DVec3::ZERO)
                .map(|(&v, &d)| (v, d))
                .collect();
            Some(ExportMorph { name, offsets })
        })
        .collect()
}

/// Morph-kind typed maps (from other formats) that FBX and glTF don't
/// write, by name, for the export notes.
pub(super) fn not_exported(mesh: &Mesh) -> Vec<String> {
    let a = &mesh.attributes;
    vertex_map_order::ordered(mesh, MapKind::Morph)
        .into_iter()
        .filter(|n| !a.relative_morphs.contains_key(n))
        .collect()
}

/// Takes `mesh`'s morph values from item space to world space with the
/// points: offsets by the linear part, absolute positions like points.
pub(super) fn to_world(mesh: &mut Mesh, matrix: DMat4) {
    let linear = DMat3::from_mat4(matrix);
    let a = &mut *mesh.attributes;
    let absolutes = &a.absolute_morphs;
    for (name, values) in &mut a.relative_morphs {
        let absolute = absolutes.contains(name);
        for d in values.values_mut() {
            *d = if absolute {
                matrix.transform_point3(*d)
            } else {
                linear * *d
            };
        }
    }
}

/// Puts the file's morphs on the built mesh as relative morph maps, in
/// file order. `remap` takes a file point to its mesh point (`u32::MAX`:
/// left out because no polygon uses it); zero offsets aren't stored.
/// A name already taken gets " 2", " 3"... added.
pub(super) fn add_imported(
    mesh: &mut Mesh,
    morphs: Vec<(String, BTreeMap<u32, DVec3>)>,
    remap: &[u32],
) {
    if morphs.is_empty() {
        return;
    }
    let mut order: Vec<String> = Vec::with_capacity(morphs.len());
    for (name, offsets) in morphs {
        let name = free_name(mesh, &name);
        let kept: BTreeMap<u32, DVec3> = offsets
            .into_iter()
            .filter(|(_, d)| *d != DVec3::ZERO && d.is_finite())
            .filter_map(|(v, d)| {
                let p = *remap.get(v as usize)?;
                (p != u32::MAX).then_some((p, d))
            })
            .collect();
        mesh.attributes.relative_morphs.insert(name.clone(), kept);
        order.push(name);
    }
    vertex_map_order::record_file_order(mesh, MapKind::Morph, &order);
}

/// `name`, or `name 2`, `name 3`... when the mesh already has that morph.
fn free_name(mesh: &Mesh, name: &str) -> String {
    let taken = |n: &str| mesh.attributes.relative_morphs.contains_key(n);
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|i| format!("{name} {i}"))
        .find(|n| !taken(n))
        .expect("some suffix is free")
}

/// Each morph map's strength for a one-value file slot (FBX
/// DeformPercent ÷ 100, glTF weight) at the scene's current time: the last
/// Morph Influence on the map in stack (creation) order wins (FXM-05a),
/// 0 when that one is off, even after an earlier one that is on
/// (FXM-05b/05c). A map with none is absent (0).
pub(super) fn strengths(scene: &crate::Scene, item: u64) -> BTreeMap<String, f64> {
    let now = scene.time.current;
    let mut out = BTreeMap::new();
    for i in morph_influences(scene, item, None, now) {
        let s = i.settings;
        out.insert(s.map_name, if s.enable { s.strength } else { 0.0 });
    }
    out
}

/// Exported items whose Morph Influence Strength or Enable is keyed: the
/// files get the value at the current frame only (FXM-05), so the notes
/// say the keys were left out.
pub(super) fn influence_notes(scene: &crate::Scene, notes: &mut Vec<String>) {
    for item in scene.items.iter().filter(|i| i.visible && i.is_mesh()) {
        let keyed = morph_influences(scene, item.id, None, scene.time.current)
            .iter()
            .any(|i| {
                ["strength", "enable"].iter().any(|c| {
                    let key = ChannelKey::new(item.id, &format!("op{}.{c}", i.op));
                    scene.animation.channels.contains_key(&key)
                })
            });
        if keyed {
            notes.push(format!(
                "{}: Morph Influence keys not written; the strength at the current frame was",
                item.name
            ));
        }
    }
}

/// A Morph Influence a file asks for on one of its morphs (FXM-11,
/// GLM-02): `morph` is the morph's index in the file's list, `keys` its
/// Strength keys (shape as the file had it where Operandi has the same).
#[derive(Clone, Debug, Default)]
pub(crate) struct RawInfluence {
    pub morph: usize,
    /// `None`: the map's name (MIF-01).
    pub label: Option<String>,
    pub strength: f64,
    pub keys: Vec<Key>,
}

/// How a file's key goes on to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum KeyShape {
    Linear,
    /// Holds its value until the next key.
    Stepped,
    /// A curve Operandi doesn't read the handles of: Smooth Flat keys.
    Smooth,
}

/// Strength keys from a file's `(seconds, value, shape)` list: a Linear
/// segment gets Linear slopes on both of its sides, a stepped one a
/// Stepped out side; anything else keeps the default Smooth Flat.
pub(super) fn keys_from(points: &[(f64, f64, KeyShape)]) -> Vec<Key> {
    let mut keys: Vec<Key> = Vec::with_capacity(points.len());
    let mut before = KeyShape::Smooth;
    for &(seconds, value, shape) in points.iter().filter(|p| p.0.is_finite() && p.1.is_finite()) {
        let mut k = Key::new(Tick::from_seconds(seconds), value);
        if before == KeyShape::Linear {
            k.slope_in = Slope::Linear;
        }
        k.slope_out = match shape {
            KeyShape::Linear => Slope::Linear,
            KeyShape::Stepped => Slope::Stepped,
            KeyShape::Smooth => k.slope_out,
        };
        before = shape;
        keys.push(k);
    }
    keys
}

/// Adds the file's Morph Influences to mesh item `item`, built from a raw
/// mesh whose morphs [`add_imported`] stored in file order (so the n-th
/// name in the kept order is the file's n-th morph, renamed or not).
pub(super) fn add_influences(
    scene: &mut crate::Scene,
    item: u64,
    influences: &[RawInfluence],
) -> crate::Result<()> {
    if influences.is_empty() {
        return Ok(());
    }
    let names = match scene.item(item) {
        Some(i) => vertex_map_order::ordered(&i.mesh, MapKind::Morph),
        None => return Ok(()),
    };
    for inf in influences {
        let Some(map) = names.get(inf.morph) else {
            continue;
        };
        let settings = MorphInfluenceOp {
            enable: true,
            map_name: map.clone(),
            strength: inf.strength,
            use_local: false,
        };
        let plain: Vec<_> = inf.keys.iter().map(|k| (k.time, k.value)).collect();
        let op = add_morph_influence(scene, item, &settings, inf.label.clone(), &plain, &[])?;
        // add_morph_influence makes Smooth Flat keys; put the file's shapes.
        let key = ChannelKey::new(item, &format!("op{op}.strength"));
        if let Some(channel) = scene.animation.channels.get_mut(&key) {
            for k in &inf.keys {
                channel.curve.put(k.clone());
            }
        }
    }
    Ok(())
}
