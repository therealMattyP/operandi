//! `scene.saveAs items:` and `local:`: export a chosen set of items
//! instead of the whole scene. Works on a copy; the document is untouched.
use crate::{Result, Scene};

/// The ids in an `items:` argument: whole numbers separated by commas.
pub fn parse_ids(text: &str) -> Result<Vec<u64>> {
    let ids: Vec<u64> = text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse()
                .map_err(|_| format!("items is a list of item ids, not \"{s}\""))
        })
        .collect::<Result<_>>()?;
    if ids.is_empty() {
        return Err("items needs at least one item id".into());
    }
    Ok(ids)
}

/// A copy of `scene` holding only `ids`, in that order, so formats that
/// write items in order (an LWO layer per mesh) follow the list.
///
/// An item whose parent isn't in the list moves to the top level and keeps
/// its world placement. With `local`, every listed item is written in its
/// own coordinates instead: no parent and no placement, so its points come
/// out exactly as the mesh stores them.
///
/// A listed group (or any other item that isn't a mesh) brings everything
/// inside it, right after itself.
pub fn only_items(scene: &Scene, ids: &[u64], local: bool) -> Result<Scene> {
    let ids = &with_group_contents(scene, ids);
    let mut seen = std::collections::BTreeSet::new();
    let mut world = Vec::with_capacity(ids.len());
    for &id in ids {
        if !seen.insert(id) {
            return Err(format!("items lists {id} twice"));
        }
        scene.item(id).ok_or_else(|| format!("No item {id}"))?;
        world.push(scene.world_matrix(id)?);
    }
    let mut copy = scene.clone();
    copy.items = ids
        .iter()
        .filter_map(|&id| scene.item(id).cloned())
        .collect();
    for (&id, world) in ids.iter().zip(world) {
        let item = copy.item_mut(id).ok_or("Missing item")?;
        let orphan = item.parent.is_some_and(|p| !seen.contains(&p));
        if local {
            item.parent = None;
            item.transform = Default::default();
            item.transform_stack = None;
        } else if orphan {
            item.parent = None;
            copy.set_local_transform(id, world, false)?;
        }
    }
    copy.select_item(None);
    Ok(copy)
}

/// `ids` with the contents of the groups among them, in the scene's order.
/// An item that is also listed itself stays where the list has it.
fn with_group_contents(scene: &Scene, ids: &[u64]) -> Vec<u64> {
    let mut out = Vec::with_capacity(ids.len());
    let mut brought = std::collections::BTreeSet::new();
    for &id in ids {
        out.push(id);
        if scene.item(id).is_none_or(|i| i.is_mesh()) {
            continue;
        }
        let inside = |i: &&crate::Item| scene.item_ancestors(i.id).contains(&id);
        for item in scene.items.iter().filter(inside) {
            if !ids.contains(&item.id) && brought.insert(item.id) {
                out.push(item.id);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn two_boxes() -> (Scene, u64, u64) {
        let mut scene = Scene::default();
        let mut ids = Vec::new();
        for x in [2., 5.] {
            scene.new_mesh().unwrap();
            let id = scene.selected_items()[0];
            let item = scene.item_mut(id).unwrap();
            item.mesh = crate::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1)
                .unwrap()
                .into();
            item.transform.translation.x = x;
            ids.push(id);
        }
        (scene, ids[0], ids[1])
    }

    #[test]
    fn keeps_only_the_listed_items_in_list_order() {
        let (scene, a, b) = two_boxes();
        let copy = only_items(&scene, &[b, a], false).unwrap();
        let order: Vec<u64> = copy.items.iter().map(|i| i.id).collect();
        assert_eq!(order, [b, a]);
        let copy = only_items(&scene, &[a], false).unwrap();
        assert_eq!(copy.items.len(), 1);
        assert_eq!(copy.item(a).unwrap().transform.translation.x, 2.);
    }

    #[test]
    fn an_orphaned_child_keeps_its_world_place_and_local_drops_it() {
        let (mut scene, a, b) = two_boxes();
        scene.item_mut(b).unwrap().parent = Some(a);
        let before = scene.world_matrix(b).unwrap();
        let copy = only_items(&scene, &[b], false).unwrap();
        assert_eq!(copy.item(b).unwrap().parent, None);
        assert!(copy.world_matrix(b).unwrap().abs_diff_eq(before, 1e-9));
        let copy = only_items(&scene, &[b], true).unwrap();
        assert_eq!(copy.world_matrix(b).unwrap(), glam::DMat4::IDENTITY);
    }

    /// Two groups, one in the other: a listed group brings what's inside,
    /// a listed mesh doesn't bring its children.
    #[test]
    fn a_group_brings_its_contents() {
        let (mut scene, a, b) = two_boxes();
        let outer = scene.add_locator().unwrap();
        let inner = scene.add_locator().unwrap();
        scene.item_mut(inner).unwrap().parent = Some(outer);
        scene.item_mut(a).unwrap().parent = Some(inner);
        scene.item_mut(b).unwrap().parent = Some(outer);
        let order = |list: &[u64]| -> Vec<u64> {
            let copy = only_items(&scene, list, false).unwrap();
            copy.items.iter().map(|i| i.id).collect()
        };
        assert_eq!(order(&[inner]), [inner, a]);
        let all = order(&[outer]);
        assert_eq!(all[0], outer);
        assert!([inner, a, b].iter().all(|i| all.contains(i)));
        assert_eq!(order(&[outer, b]).last(), Some(&b));
        scene.item_mut(b).unwrap().parent = Some(a);
        let copy = only_items(&scene, &[a], false).unwrap();
        assert_eq!(copy.items.len(), 1);
    }

    #[test]
    fn refuses_bad_lists() {
        let (scene, a, _) = two_boxes();
        assert!(only_items(&scene, &[a, a], false).is_err());
        assert!(only_items(&scene, &[999], false).is_err());
        assert!(parse_ids("").is_err());
        assert!(parse_ids("1,x").is_err());
        assert_eq!(parse_ids(" 3, 4 ").unwrap(), [3, 4]);
    }
}
