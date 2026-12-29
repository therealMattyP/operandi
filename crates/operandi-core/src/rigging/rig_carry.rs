//! Rig records whose items got new ids (`NewIds`): character rigs, IK
//! joint settings and tasks, and the ids a rig piece keeps as text.
use crate::character_rig::{CharacterRig, Part};
use crate::rig::{Piece, Rig};
use crate::scene_items::new_ids::NewIds;

/// Adds `from`'s character rigs and IK settings to `to`, renumbered.
/// `ids` covers items and rig pieces.
pub(crate) fn carry(to: &mut Rig, from: &Rig, ids: &NewIds) {
    to.characters
        .extend(from.characters.iter().filter_map(|c| character(c, ids)));
    to.joint_ik.extend(from.joint_ik.iter().filter_map(|j| {
        let mut copy = j.clone();
        copy.joint = ids.get(j.joint)?;
        Some(copy)
    }));
    to.ik_tasks.extend(from.ik_tasks.iter().filter_map(|t| {
        let mut copy = t.clone();
        copy.piece = ids.get(t.piece)?;
        copy.joint = ids.get(t.joint)?;
        // A pull towards an item that is gone goes: without a goal the
        // task would turn into a pin.
        copy.goal = match t.goal {
            Some(goal) => Some(ids.get(goal)?),
            None => None,
        };
        Some(copy)
    }));
}

/// The item ids a piece keeps as text: an IK chain's joints, and the rig
/// an Auto Rig piece belongs to (`<module>:<root>`, acs3_links.rs).
pub(crate) fn piece_names(piece: &mut Piece, ids: &NewIds) {
    for (key, value) in &mut piece.names {
        match key.as_str() {
            "mid" | "end" => {
                if let Some(new) = value.parse().ok().and_then(|old| ids.get(old)) {
                    *value = new.to_string();
                }
            }
            "ends" | "excluded" => {
                let kept: Vec<String> = value
                    .split(',')
                    .filter_map(|old| ids.get(old.parse().ok()?))
                    .map(|new| new.to_string())
                    .collect();
                *value = kept.join(",");
            }
            "acs3" => {
                if let Some((module, old)) = value.rsplit_once(':')
                    && let Some(new) = old.parse().ok().and_then(|old| ids.get(old))
                {
                    *value = crate::acs3_links::tag(module, new);
                }
            }
            _ => {}
        }
    }
}

/// `rig` with every item id renumbered; `None` when its root or its guides
/// didn't come along. Every field is named, so a new one that holds ids
/// can't be forgotten here.
fn character(rig: &CharacterRig, ids: &NewIds) -> Option<CharacterRig> {
    let CharacterRig {
        root,
        preset,
        context,
        symmetry,
        reference_size,
        options,
        guides_group,
        skeleton_group,
        guides,
        joints,
        controllers,
        controllers_group,
        spine_rig,
        bind_meshes,
        attachments,
        resolutions,
        resolution,
        retarget,
        modules,
        alternate_names,
        colour_scheme,
        item_colours,
        clay_regions,
    } = rig.clone();
    let parts = |mut list: Vec<Part>| {
        list.retain_mut(|p| relink(&mut p.item, ids));
        list
    };
    let meshes = |mut list: Vec<u64>| {
        ids.keep(&mut list);
        list
    };
    Some(CharacterRig {
        root: ids.get(root)?,
        preset,
        context,
        symmetry,
        reference_size,
        options,
        guides_group: ids.get(guides_group)?,
        skeleton_group: skeleton_group.and_then(|g| ids.get(g)),
        guides: parts(guides),
        joints: parts(joints),
        controllers: parts(controllers),
        controllers_group: controllers_group.and_then(|g| ids.get(g)),
        spine_rig: parts(spine_rig),
        bind_meshes: meshes(bind_meshes),
        attachments: attachments
            .into_iter()
            .filter_map(|mut a| {
                (relink(&mut a.item, ids) && relink(&mut a.joint, ids)).then_some(a)
            })
            .collect(),
        resolutions: resolutions
            .into_iter()
            .map(|mut r| {
                r.meshes = meshes(r.meshes);
                r
            })
            .collect(),
        resolution,
        retarget: retarget.and_then(|mut r| {
            r.links.retain_mut(|l| relink(&mut l.source, ids));
            relink(&mut r.source, ids).then_some(r)
        }),
        modules,
        alternate_names: alternate_names.map(|n| n.renumbered(ids)),
        colour_scheme,
        item_colours: item_colours
            .into_iter()
            .filter_map(|(id, colour)| Some((ids.get(id)?, colour)))
            .collect(),
        clay_regions: clay_regions.map(|regions| {
            let by_mesh: std::collections::BTreeMap<_, _> = regions
                .iter()
                .filter_map(|(mesh, polygons)| Some((ids.get(*mesh)?, polygons.clone())))
                .collect();
            by_mesh.into()
        }),
    })
}

/// Renumbers `id`; false when it names nothing any more.
fn relink(id: &mut u64, ids: &NewIds) -> bool {
    match ids.get(*id) {
        Some(new) => {
            *id = new;
            true
        }
        None => false,
    }
}
