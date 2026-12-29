//! Morph values through topology changes (SPEC-MORPHS MRF-41/44/45):
//! split and welded points take their parents' mean, where a missing
//! value means "no change"; a mean that is itself "no change" isn't kept.

use crate::{Mesh, MeshAttributes};
use glam::DVec3;
use std::collections::BTreeMap;

/// Morph values of split points (MRF-41/45): the parents' mean, where a
/// parent with no value counts as "no change" (a zero offset, or its own
/// position in an absolute morph). A mean that is itself "no change" (the
/// parents' mean position, or zero) is not stored. `old` are the source's points.
pub(super) fn average_morphs(a: &mut MeshAttributes, averages: &[(u32, &[u32])], old: &[DVec3]) {
    let MeshAttributes {
        relative_morphs,
        absolute_morphs,
        ..
    } = a;
    for (name, map) in relative_morphs.iter_mut() {
        let absolute = absolute_morphs.contains(name);
        for &(new, parents) in averages {
            if let Some(value) = morph_mean(map, parents, absolute.then_some(old)) {
                map.insert(new, value);
            }
        }
    }
}

/// The mean of `parents`' morph values, or `None` when it equals the mean
/// of their "no change" values. `bases` is `Some` for an absolute morph.
pub(crate) fn morph_mean(
    map: &BTreeMap<u32, DVec3>,
    parents: &[u32],
    bases: Option<&[DVec3]>,
) -> Option<DVec3> {
    if parents.is_empty() {
        return None;
    }
    let base = |s: u32| bases.and_then(|b| b.get(s as usize)).copied();
    let n = parents.len() as f64;
    let (mut sum, mut rest_sum) = (DVec3::ZERO, DVec3::ZERO);
    for &s in parents {
        let rest = base(s).unwrap_or(DVec3::ZERO);
        sum += map.get(&s).copied().unwrap_or(rest);
        rest_sum += rest;
    }
    (sum / n != rest_sum / n).then_some(sum / n)
}

/// Morph values of welded points: each group's survivor `to[group[0]]`
/// takes the group's mean (`average`), or the values of the group's
/// `keep` point. `source` is the mesh before the weld.
pub(crate) fn weld_morphs(
    source: &Mesh,
    out: &mut Mesh,
    to: &[Option<u32>],
    groups: &[(&[u32], Option<u32>)],
) {
    if source.attributes.relative_morphs.is_empty() {
        return;
    }
    let a = &mut *out.attributes;
    for (name, map) in a.relative_morphs.iter_mut() {
        let old = &source.attributes.relative_morphs[name];
        let bases =
            (source.attributes.absolute_morphs.contains(name)).then_some(&source.vertices[..]);
        for &(members, keep) in groups {
            let Some(&Some(new)) = members.first().map(|&m| &to[m as usize]) else {
                continue;
            };
            let value = match keep {
                Some(k) => old.get(&k).copied(),
                None => morph_mean(old, members, bases),
            };
            match value {
                Some(v) => map.insert(new, v),
                None => map.remove(&new),
            };
        }
    }
}
