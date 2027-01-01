//! What DForm's current ring changes, as a weight on each point the tool
//! moves. An end ring says where the bend starts or stops, so it shows the
//! bend: 0 at the start to 1 at the far end. A ring in between, or an end
//! ring that sizes or twists, shows its own reach: 1 level with the ring,
//! fading to 0 at the rings beside it. The views shade the mesh with it
//! (Jason, 2026-12-30).

use super::*;
use crate::BendBoxOptions;
use crate::symmetry_sides::{WorldMirror, split_points};

/// What the reach was worked out from. Amounts don't matter: the
/// shading shows where a ring acts, not how much.
#[derive(Clone, PartialEq)]
pub struct RingReachKey {
    item: u64,
    mesh: crate::Shared<crate::Mesh>,
    world: glam::DMat4,
    selection: crate::Selection,
    elements: crate::ElementState,
    symmetry: crate::Symmetry,
    primary: crate::Side,
    /// With nothing but the settings that count.
    options: BendBoxOptions,
}

impl RingReachKey {
    pub fn item(&self) -> u64 {
        self.item
    }
    /// How many points the mesh has.
    pub fn points(&self) -> usize {
        self.mesh.vertices.len()
    }
}

impl Editor {
    /// What the current ring's reach on the active mesh depends on; `None`
    /// while DForm isn't live. The points are those of the mesh the tool
    /// started from, so the shading holds still while the mesh bends.
    pub fn ring_reach_key(&self) -> Option<RingReachKey> {
        let live = self.session.live.as_ref()?;
        if live.tool != Tool::BendBox || self.is_armed() {
            return None;
        }
        let symmetry = self.active_symmetry();
        let item = live.base.item(self.scene.active()?.id)?;
        Some(RingReachKey {
            item: item.id,
            mesh: item.mesh.shared().clone(),
            world: live.base.world_matrix(item.id).ok()?,
            selection: live.base.selection.clone(),
            elements: item.elements.clone(),
            symmetry,
            // Finding the side goes over the points: only when it counts.
            primary: if symmetry.axis.is_some() {
                self.symmetry_primary(&live.base)
            } else {
                crate::Side::Negative
            },
            options: live.params.bend_box.for_reach(),
        })
    }

    /// The weights `key` stands for, by point number.
    pub fn ring_reach(&self, key: &RingReachKey) -> Vec<f32> {
        use rayon::prelude::*;
        let mesh = &key.mesh;
        let mut weights = vec![0.; mesh.vertices.len()];
        let Some(live) = &self.session.live else {
            return weights;
        };
        let Ok(points) = live.base.mesh_transform_vertices(key.item) else {
            return weights;
        };
        let list: Vec<u32> = points.into_iter().collect();
        let reach = key.options.reach();
        let mut weigh = |points: &[u32], mirror: Option<WorldMirror>| {
            let at = |&v: &u32| {
                let p = key.world.transform_point3(*mesh.vertices.get(v as usize)?);
                let p = mirror.map_or(p, |m| m.point(p));
                Some((v, reach.at(p) as f32))
            };
            let found: Vec<(u32, f32)> = points.par_iter().filter_map(at).collect();
            for (v, w) in found {
                weights[v as usize] = w;
            }
        };
        // As the bend does it (`preview_bend_box`): the other side is the
        // mirror image.
        let sides = split_points(mesh, key.symmetry, &list, key.primary);
        weigh(&sides.primary, None);
        weigh(&sides.other, WorldMirror::new(key.symmetry, key.world));
        weights
    }
}
