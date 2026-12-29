//! Mesh Paint Instancer: which Instancer a stroke's copies go into (#2228,
//! MPR-01..11). Each source has one Instancer with one point cloud, and a
//! later stroke with that source adds its points to the cloud. What isn't
//! measured is in docs/questions/mesh-paint-instancer.md.
use super::duplicate_items::{Ids, local_transform};
use super::replicator::{
    ID_MAP, MAX_COPIES, MEMBER_MAP, REPLICA_ID_LIMIT, Replicator, blank, cloud, id_map, point_ids,
    with_ids,
};
use crate::{Mesh, Result, Scene, TypedMap};
use glam::{DMat3, DMat4};
use std::collections::BTreeSet;

const NO_SOURCE: &str = "Mesh Paint Instancer: the mesh to copy is gone";

/// Adds a stroke's copies (`placed`: the background mesh each copy shows
/// and its world matrix) to the Instancer that already copies `sources`,
/// or to a new one. Symmetry adds each copy's mirror.
pub(crate) fn add_painted(
    scene: &mut Scene,
    sources: &[u64],
    placed: &[(u64, DMat4)],
    symmetry: crate::Symmetry,
    target: u64,
    ids: &mut Ids,
) -> Result<()> {
    let places = with_mirrors(placed, symmetry, scene.world_matrix(target)?);
    match instancer_of(scene, sources) {
        Some(rep) => extend(scene, rep, &places),
        None => make(scene, sources, &places, ids),
    }
}

/// The copies, each followed by its mirror when Symmetry is on.
fn with_mirrors(
    placed: &[(u64, DMat4)],
    symmetry: crate::Symmetry,
    target_world: DMat4,
) -> Vec<(u64, DMat4)> {
    let mirror = symmetry.normal().map(|n| {
        let outer = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        let reflect = DMat4::from_mat3(DMat3::IDENTITY - 2. * outer);
        let shift = DMat4::from_translation(n * (2. * symmetry.offset));
        target_world * shift * reflect * target_world.inverse()
    });
    let mut places = Vec::with_capacity(placed.len() * 2);
    for &(source, m) in placed {
        places.push((source, m));
        if let Some(r) = mirror {
            places.push((source, r * m));
        }
    }
    places
}

/// The meshes Instancer `rep` copies.
fn sources_of(rep: &Replicator) -> BTreeSet<u64> {
    if rep.members.is_empty() {
        [rep.prototype].into()
    } else {
        rep.members.iter().copied().collect()
    }
}

/// The Instancer to add to: the one that copies exactly `sources`, whatever
/// it is called (MPR-03, MPR-05, MPR-08). Of several, the
/// one that got its source first, wherever it is in the list (MPR-09): the
/// one made first, so the lowest id.
fn instancer_of(scene: &Scene, sources: &[u64]) -> Option<u64> {
    let wanted: BTreeSet<u64> = sources.iter().copied().collect();
    let matching = scene.items.iter().filter(|item| {
        item.replicator.as_deref().is_some_and(|rep| {
            rep.variants.is_empty()
                && sources_of(rep) == wanted
                && takes_points(scene, item.id, rep.point_source)
        })
    });
    matching.map(|item| item.id).min()
}

/// Whether points can be added to `cloud_id` for Instancer `rep` alone: it
/// is a points-only mesh that nothing else takes its points from. A mesh
/// with polygons is a model of the user's, not a cloud to paint into.
fn takes_points(scene: &Scene, rep: u64, cloud_id: u64) -> bool {
    let is_cloud = scene.item(cloud_id).is_some_and(|c| {
        c.is_mesh() && c.instance_of.is_none() && c.mesh_stack.is_none() && c.mesh.faces.is_empty()
    });
    is_cloud
        && !scene.items.iter().any(|other| {
            other.instance_of == Some(cloud_id)
                || (other.push_apart.as_ref()).is_some_and(|p| p.input == cloud_id)
                || (other.id != rep
                    && (other.replicator.as_ref()).is_some_and(|r| r.point_source == cloud_id))
        })
}

/// Which of `sources` each new point shows, for an Instancer of several:
/// point numbers start at 0.
fn member_map(sources: &[u64], places: &[(u64, DMat4)]) -> TypedMap {
    let index = |source| sources.iter().position(|s| *s == source).unwrap_or(0);
    id_map(
        (0u32..)
            .zip(places)
            .map(|(v, (source, _))| (v, vec![index(*source) as f64]))
            .collect(),
    )
}

/// A cloud with a point per copy, in the space `world`, numbered from
/// `first_id`.
fn points(sources: &[u64], places: &[(u64, DMat4)], world: DMat4, first_id: u64) -> Result<Mesh> {
    let transforms = places
        .iter()
        .map(|(_, m)| local_transform(world, *m))
        .collect::<Result<Vec<_>>>()?;
    let mut mesh = cloud(&transforms);
    let maps = &mut mesh.attributes.typed_maps;
    let ids = (0u32..places.len() as u32).map(|v| (v, vec![(first_id + u64::from(v)) as f64]));
    maps.insert(ID_MAP.into(), id_map(ids.collect()));
    if sources.len() > 1 {
        maps.insert(MEMBER_MAP.into(), member_map(sources, places));
    }
    Ok(mesh)
}

/// Adds `places` to Instancer `rep_id`'s cloud (MPR-02, MPR-04). The copies
/// already there keep their points and their ids.
fn extend(scene: &mut Scene, rep_id: u64, places: &[(u64, DMat4)]) -> Result<()> {
    let rep = (scene.item(rep_id).and_then(|i| i.replicator.as_deref())).ok_or("No Instancer")?;
    let cloud_id = rep.point_source;
    let old = &scene.item(cloud_id).ok_or("No point cloud")?.mesh;
    let count = old.vertices.len().saturating_add(places.len());
    if count > MAX_COPIES {
        return Err(format!("Too many copies ({count})"));
    }
    // Past the overrides too: a new point never takes up the override of a
    // copy that was deleted.
    let next = point_ids(old)
        .into_iter()
        .chain(rep.overrides.keys().copied())
        .max()
        .map_or(0, |id| id.saturating_add(1));
    if next.saturating_add(places.len() as u64) > REPLICA_ID_LIMIT {
        return Err("The Instancer has no free copy numbers left".into());
    }
    let world = super::replica_carry::points_world(scene, rep_id, scene.world_matrix(cloud_id)?);
    let new = points(&rep.members, places, world, next)?;
    let mut all = with_ids(old).unwrap_or_else(|| (**old).clone());
    crate::append_mesh(&mut all, new)?;
    scene.item_mut(cloud_id).ok_or("No point cloud")?.mesh = all.into();
    Ok(())
}

/// A new group with an Instancer of `sources` and its hidden cloud
/// (MPR-01), named after the first source.
fn make(scene: &mut Scene, sources: &[u64], places: &[(u64, DMat4)], ids: &mut Ids) -> Result<()> {
    let first = *sources.first().ok_or(NO_SOURCE)?;
    let proto = scene.item(first).ok_or(NO_SOURCE)?.clone();
    if places.len() > MAX_COPIES {
        return Err(format!("Too many copies ({})", places.len()));
    }
    let cloud_mesh = points(sources, places, DMat4::IDENTITY, 0)?;
    let (group_id, cloud_id, rep_id) = (ids.take()?, ids.take()?, ids.take()?);
    let group_name = scene.free_name(&format!("{} Instancer", proto.name));
    let mut group = blank(&proto, group_id, group_name);
    group.locator = Some(crate::locator::LocatorKind::Group);
    let cloud_name = scene.free_name(&format!("{} (Point Cloud)", proto.name));
    let mut cloud_item = blank(&proto, cloud_id, cloud_name);
    cloud_item.mesh = cloud_mesh.into();
    cloud_item.parent = Some(group_id);
    cloud_item.visible = false;
    let rep_name = scene.free_name(&format!("{} (Instancer)", proto.name));
    let mut rep = blank(&proto, rep_id, rep_name);
    rep.parent = Some(group_id);
    rep.replicator = Some(Box::new(Replicator {
        point_source: cloud_id,
        prototype: first,
        members: match sources {
            [_] => Vec::new(),
            several => several.to_vec(),
        },
        ..Default::default()
    }));
    scene.items.extend([group, cloud_item, rep]);
    Ok(())
}
