//! Single-instance overrides and Detach (Replicators 2.0, RP2-Q10,
//! provisional): one copy of an Instancer can be hidden, moved, turned or
//! scaled on its own, or show another variant, without touching the
//! others; Detach turns picked copies into real items and hides them in
//! the Instancer.
//!
//! Overrides are keyed by instance id, so they stay on their copy when
//! points elsewhere come and go (with stable ids: a generator's, or a
//! cloud with Assign Instance Ids). An override's offset is applied in
//! the point's own frame, before the Instancer's random values.
use crate::{Result, Scene, Transform};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What one copy does differently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstanceOverride {
    /// The copy isn't shown (Detach sets it).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Metres, in the point's frame.
    pub offset: DVec3,
    /// Degrees per axis.
    pub rotation: DVec3,
    /// Factor per axis.
    pub scale: DVec3,
    /// Show this item instead of the picked variant (it must be one the
    /// Instancer can pick).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<u64>,
}

impl Default for InstanceOverride {
    fn default() -> Self {
        Self {
            hidden: false,
            offset: DVec3::ZERO,
            rotation: DVec3::ZERO,
            scale: DVec3::ONE,
            variant: None,
        }
    }
}

impl InstanceOverride {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.offset.is_finite() && self.rotation.is_finite() && self.scale.is_finite()) {
            return Err("Copy overrides must be finite".into());
        }
        // Nearly singular transforms cannot be decomposed reliably.
        const MIN_ABS_SCALE: f64 = 1e-9;
        if self.scale.abs().min_element() < MIN_ABS_SCALE {
            return Err("A copy's scale can't be 0".into());
        }
        Ok(())
    }

    /// The offset as a matrix in the point's frame.
    pub fn matrix(&self) -> DMat4 {
        Transform {
            translation: self.offset,
            rotation: DVec3::new(
                self.rotation.x.to_radians(),
                self.rotation.y.to_radians(),
                self.rotation.z.to_radians(),
            ),
            scale: self.scale,
            ..Default::default()
        }
        .matrix()
    }
}

/// Turns Instancer `rep`'s copies with instance ids `ids` into real items
/// (Mesh Instances for meshes, copies for other items) beside the
/// Instancer, and hides them in it. Returns the new items' ids.
pub(crate) fn detach(
    scene: &mut Scene,
    evaluated: &Scene,
    rep: u64,
    ids: &[u64],
    new_ids: &mut crate::duplicate_items::Ids,
) -> Result<Vec<u64>> {
    let item = scene
        .item(rep)
        .filter(|item| {
            evaluated
                .item(item.id)
                .is_some_and(|item| evaluated.shows(item))
        })
        .ok_or("Select a visible Instancer")?;
    let settings = item.replicator.as_deref().ok_or("Select an Instancer")?;
    let requested: BTreeSet<_> = ids.iter().copied().collect();
    let (visible, poses, times) = super::replicator::timed_copies(evaluated, rep, true);
    let made: Vec<_> = visible
        .iter()
        .enumerate()
        .filter(|(_, copy)| requested.contains(&copy.id))
        .collect();
    if made.is_empty() || made.len() != requested.len() {
        return Err("Pick one or more of the Instancer's current viewport copies to detach".into());
    }
    let capacity = crate::MAX_SCENE_ITEMS.saturating_sub(scene.items.len());
    if made.len() > capacity {
        return Err("Too many items to detach".into());
    }
    let parent = item.parent;
    let parent_world = match parent {
        Some(id) => evaluated.world_matrix(id)?,
        None => DMat4::IDENTITY,
    };
    let mut roots = Vec::with_capacity(made.len());
    let mut items = Vec::with_capacity(made.len());
    for &(index, copy) in &made {
        let posed = times.get(index).map_or(evaluated, |time| poses.at(*time));
        let source = posed.item(copy.source).ok_or("The prototype is gone")?;
        if items.len() >= capacity {
            return Err("Too many items to detach".into());
        }
        let root = new_ids.take()?;
        let mut detached = super::replicator::virtual_copy(posed, source, root);
        detached.parent = parent;
        detached.place_whole(crate::duplicate_items::local_transform(
            parent_world,
            copy.world,
        )?);
        items.push(detached);
        roots.push(root);
        if settings.hierarchy {
            super::replicator::copy_children(posed, source.id, root, |mut child, parent| {
                if items.len() >= capacity {
                    return Err("Too many items to detach".to_owned());
                }
                let id = new_ids.take()?;
                child.id = id;
                child.parent = Some(parent);
                items.push(child);
                Ok::<_, String>(id)
            })?;
        }
    }
    // Each name is picked once the ones before it have landed, so two
    // detached copies don't share one.
    for mut c in items {
        c.name = scene.free_name(&c.name);
        scene.items.push(c);
    }
    let settings = scene
        .item_mut(rep)
        .and_then(|i| i.replicator.as_deref_mut())
        .ok_or("Select an Instancer")?;
    for (_, copy) in made {
        settings.overrides.entry(copy.id).or_default().hidden = true;
    }
    scene.sync_instances(None);
    Ok(roots)
}

impl crate::Editor {
    /// Detach Selected: Instancer `rep`'s copies `ids` become real items,
    /// selected; one undo step.
    pub(crate) fn detach_instances(&mut self, rep: u64, ids: Vec<u64>) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let mut new_ids =
            crate::duplicate_items::Ids::starting(scene.next_id.max(self.next_item_id));
        let evaluated = self.before_replicators(crate::evaluate::Purpose::Final);
        let made = detach(&mut scene, &evaluated, rep, &ids, &mut new_ids)?;
        scene.next_id = new_ids.next();
        scene.select_item(made.first().copied());
        scene.selection.also = made.iter().skip(1).copied().collect::<Vec<_>>().into();
        self.commit_replicator_edit(scene, before, "Detach Instances")
    }
}
