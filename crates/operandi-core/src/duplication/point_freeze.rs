//! Freeze Points (Particles & Replicator concept step 2; our own design,
//! as the reference can't freeze an array to a mesh): a generator's or
//! point operator's points become a points-only mesh. Each point keeps
//! its position, and its rotation, scale, id and variant go into the
//! Replica maps an Instancer reads; every other attribute becomes a vertex map of its own
//! name (one or three values a point), so a later operator reads it again.
//!
//! The frozen item is new, hidden like the Replica tools' clouds, placed
//! where the points were (in the frozen item's parent), and every
//! Instancer and operator that read the frozen item reads the mesh
//! instead, so the copies stay where they were. The generator or operator
//! itself stays, unread. One undo step.
use super::point_set::{Column, PointSet};
use crate::{Mesh, Result, TypedMap};
use std::collections::BTreeMap;

/// The frozen mesh's name after its source's.
const FROZEN_SUFFIX: &str = " Points";

fn map(dimension: u8, points: BTreeMap<u32, Vec<f64>>) -> TypedMap {
    TypedMap {
        kind: if dimension == 1 { "weight1" } else { "vector3" }.into(),
        dimension,
        zero_default: false,
        points,
        corners: Vec::new(),
    }
}

/// `set` as a points-only mesh in the set's own space, with its
/// attributes as vertex maps.
pub fn frozen_mesh(set: &PointSet) -> Mesh {
    use crate::replicator::{ID_MAP, MEMBER_MAP, ROTATION_MAP, SCALE_MAP};
    let mut mesh = Mesh {
        vertices: set.positions.clone(),
        ..Default::default()
    };
    let each = |f: &dyn Fn(usize) -> Option<Vec<f64>>| -> BTreeMap<u32, Vec<f64>> {
        (0..set.len())
            .filter_map(|i| f(i).map(|v| (i as u32, v)))
            .collect()
    };
    let maps = &mut mesh.attributes.typed_maps;
    maps.insert(
        ID_MAP.into(),
        map(1, each(&|i| Some(vec![set.ids[i] as f64]))),
    );
    maps.insert(
        ROTATION_MAP.into(),
        map(
            3,
            each(&|i| {
                let a = super::point_op::rotation_angles(set.orientations[i]);
                Some(a.to_array().to_vec())
            }),
        ),
    );
    maps.insert(
        SCALE_MAP.into(),
        map(3, each(&|i| Some(set.scales[i].to_array().to_vec()))),
    );
    let members = each(&|i| {
        set.member_rows
            .get(i)
            .copied()
            .flatten()
            .map(|r| vec![r as f64])
    });
    if !members.is_empty() {
        maps.insert(MEMBER_MAP.into(), map(1, members));
    }
    for (name, column) in &set.attributes {
        let values = each(&|i| match column {
            Column::Number(v) => v.get(i).map(|x| vec![*x]),
            Column::Vector(v) => v.get(i).map(|x| x.to_array().to_vec()),
        });
        maps.insert(name.clone(), map(column.width() as u8, values));
    }
    mesh
}

impl crate::Editor {
    /// Freeze Points on item `item` (a generator or a point operator): see
    /// the module notes. Returns the new mesh's id.
    pub(crate) fn freeze_points(&mut self, item: u64) -> Result<u64> {
        self.require_idle()?;
        let source = self
            .scene
            .item(item)
            .filter(|i| i.makes_points())
            .ok_or("Freeze Points works on a generator or a point operator")?;
        let parent = source.parent;
        let name = format!("{}{FROZEN_SUFFIX}", source.name);
        let set = super::point_set::of_item(&self.scene, item, super::replicator::MAX_COPIES)
            .ok_or("It makes no points yet: pick its source or input first")?;
        let parent_world = match parent {
            Some(p) => self.scene.world_matrix(p)?,
            None => glam::DMat4::IDENTITY,
        };
        let transform = super::duplicate_items::local_transform(parent_world, set.world)?;
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        if scene.next_id >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let id = scene.next_id;
        scene.next_id += 1;
        let mut frozen = super::generator::blank_item(id, scene.free_name(&name));
        frozen.mesh = frozen_mesh(&set).into();
        frozen.transform = transform;
        frozen.parent = parent;
        frozen.visible = false;
        scene.items.push(crate::Item::from(frozen));
        for reader in super::point_op::readers(&scene, item) {
            super::point_op::set_reader_input(&mut scene, reader, id);
        }
        self.commit_replicator_edit(scene, before, "Freeze Points")?;
        Ok(id)
    }
}
