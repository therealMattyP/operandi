//! Poses (spec PO-01..07): one stored set of an actor's values that Set
//! keys at the current time. They belong to the actor, not to an action
//! (PO-05). Storing one changes nothing that plays.
use super::edits::{checked, free_name};
use super::{Actor, Pose};
use crate::anim_curve::Curve;
use crate::animation::{self, AnimChannel, ChannelKey};
use crate::{Editor, Result, Scene};
use std::collections::BTreeMap;

/// Which of the items' channels a pose takes (PO-01).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PoseSource {
    /// Those whose value differs from the setup value (PO-03, ours).
    #[default]
    Edited,
    /// Those with keys (PO-02).
    Animated,
    All,
}

impl PoseSource {
    pub const NAMES: [(&'static str, PoseSource); 3] = [
        ("edited", PoseSource::Edited),
        ("animated", PoseSource::Animated),
        ("all", PoseSource::All),
    ];
    pub fn parse(word: &str) -> Option<Self> {
        let named = Self::NAMES.iter().find(|n| n.0 == word)?;
        Some(named.1)
    }
}

/// What Store Pose and Add Selected Items read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseChoice {
    /// Only these of the actor's items; `None` for all of the actor.
    pub items: Option<Vec<u64>>,
    pub source: PoseSource,
    pub transforms_only: bool,
}

impl Actor {
    pub fn pose(&self, id: u64) -> Option<&Pose> {
        self.poses.iter().find(|p| p.id == id)
    }
    fn free_pose_name(&self, base: &str, but: Option<u64>) -> String {
        let used = |n: &str| {
            let mut others = self.poses.iter().filter(|p| Some(p.id) != but);
            others.any(|p| p.name == n)
        };
        free_name(base, used)
    }
}

impl Scene {
    /// The pose called `id`, or the current actor's active one.
    pub fn pose_or_active(&self, id: Option<u64>) -> Result<(&Actor, &Pose)> {
        if let Some(id) = id {
            let mut actors = self.animation.actors.list.iter();
            return actors
                .find_map(|a| a.pose(id).map(|p| (a, p)))
                .ok_or_else(|| format!("No pose {id}"));
        }
        let actor = self.actor_or_current(None)?;
        let pose = actor.active_pose.and_then(|id| actor.pose(id));
        pose.map(|p| (actor, p))
            .ok_or_else(|| format!("{} has no active pose", actor.name))
    }

    /// The values `choice` takes from `actor` now.
    fn pose_values(&self, actor: &Actor, choice: &PoseChoice) -> BTreeMap<ChannelKey, f64> {
        let chosen = |item: u64| match &choice.items {
            Some(list) => list.contains(&item),
            None => true,
        };
        let whole = actor.items.iter().flat_map(|&id| {
            let names = animation::keyable_channels(self, id);
            names.into_iter().map(move |n| ChannelKey::new(id, &n))
        });
        whole
            .chain(actor.channels.iter().cloned())
            .filter(|k| chosen(k.item))
            .filter(|k| !choice.transforms_only || k.transform_part().is_some())
            // A link sets it, so it couldn't be keyed.
            .filter(|k| crate::rig::driven_by(self, k.item, &k.channel).is_none())
            .filter_map(|k| animation::read(self, &k).map(|v| (k, v)))
            .filter(|(k, v)| {
                let channel = self.animation.channels.get(k);
                match choice.source {
                    PoseSource::All => true,
                    PoseSource::Animated => channel.is_some_and(|c| !c.curve.is_empty()),
                    PoseSource::Edited => channel.is_some_and(|c| animation::differs(*v, c.rest)),
                }
            })
            .collect()
    }
}

/// PO-03 [ours]: a pose with nothing in it is refused, with the reason.
fn not_empty(
    values: BTreeMap<ChannelKey, f64>,
    source: PoseSource,
) -> Result<BTreeMap<ChannelKey, f64>> {
    if !values.is_empty() {
        return Ok(values);
    }
    Err(match source {
        PoseSource::Edited => "Nothing to store: every channel is at its setup value",
        PoseSource::Animated => "Nothing to store: no channel has keys",
        PoseSource::All => "Nothing to store: no items or channels",
    }
    .into())
}

impl Editor {
    /// PO-01: a new pose of the current actor, made its active one.
    pub fn store_pose(&mut self, name: &str, choice: &PoseChoice) -> Result<u64> {
        let name = checked(name)?.to_owned();
        let actor = self.scene.actor_or_current(None)?;
        let values = not_empty(self.scene.pose_values(actor, choice), choice.source)?;
        let (actor, name) = (actor.id, actor.free_pose_name(&name, None));
        self.actor_step("Store Pose", |s| {
            let id = s.take_id()?;
            let actor = s.animation.actors.actor_mut(actor)?;
            actor.poses.push(Pose { id, name, values });
            actor.active_pose = Some(id);
            Ok(id)
        })
    }

    /// Picks the pose of `actor` that Set applies. Nothing moves.
    pub fn activate_pose(&mut self, actor: u64, pose: Option<u64>) -> Result<()> {
        let known = self.scene.actor_or_current(Some(actor))?;
        if let Some(id) = pose.filter(|id| known.pose(*id).is_none()) {
            return Err(format!("{} has no pose {id}", known.name));
        }
        self.actor_step("Active Pose", |s| {
            s.animation.actors.actor_mut(actor)?.active_pose = pose;
            Ok(())
        })
    }

    /// PO-04, PO-05: a key at the key time on every channel the pose holds,
    /// in the actor's active action or at scene level. Returns how many.
    pub fn set_pose(&mut self, id: u64) -> Result<usize> {
        let (_, pose) = self.scene.pose_or_active(Some(id))?;
        let scene = &self.scene;
        let keyed: Vec<(ChannelKey, f64)> = pose
            .values
            .iter()
            .filter(|(k, _)| animation::read(scene, k).is_some())
            .filter(|(k, _)| crate::rig::driven_by(scene, k.item, &k.channel).is_none())
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        if keyed.is_empty() {
            return Err(format!("{} has nothing to set", pose.name));
        }
        let count = keyed.len();
        self.anim_step("Set Pose", move |e| {
            let at = e.key_time();
            let before = e.scene.clone();
            let shown = at == e.scene.time.current;
            for (key, value) in keyed {
                let stepped = animation::is_stepped(&e.scene, &key);
                let rest = animation::read(&e.scene, &key).unwrap_or(value);
                let channels = &mut e.scene.animation.channels;
                let c = channels.entry(key.clone()).or_insert_with(|| AnimChannel {
                    curve: Curve {
                        stepped,
                        ..Default::default()
                    },
                    rest,
                });
                c.curve.set(at, value);
                if shown {
                    animation::write(&mut e.scene, &key, value)?;
                }
            }
            Ok(e.scene != before)
        })?;
        Ok(count)
    }

    /// PO-06: the pose's channels take the values they have now.
    pub fn update_pose(&mut self, id: u64) -> Result<()> {
        self.edit_pose("Update Pose", id, |s, _, pose| {
            for (key, value) in &mut pose.values {
                if let Some(now) = animation::read(s, key) {
                    *value = now;
                }
            }
            Ok(())
        })
    }

    /// PO-06: the pose takes in what `choice` reads.
    pub fn add_to_pose(&mut self, id: u64, choice: &PoseChoice) -> Result<()> {
        self.edit_pose("Add to Pose", id, |s, actor, pose| {
            let values = not_empty(s.pose_values(actor, choice), choice.source)?;
            pose.values.extend(values);
            Ok(())
        })
    }

    /// PO-06: the pose lets go of `items`.
    pub fn remove_from_pose(&mut self, id: u64, items: &[u64]) -> Result<()> {
        self.edit_pose("Remove From Pose", id, |_, _, pose| {
            pose.values.retain(|k, _| !items.contains(&k.item));
            Ok(())
        })
    }

    pub fn rename_pose(&mut self, id: u64, name: &str) -> Result<()> {
        let name = checked(name)?.to_owned();
        self.edit_pose("Rename Pose", id, |_, actor, pose| {
            pose.name = actor.free_pose_name(&name, Some(id));
            Ok(())
        })
    }

    /// PO-07: the copy, right after its source, becomes the active one.
    pub fn duplicate_pose(&mut self, id: u64, name: &str) -> Result<u64> {
        let name = checked(name)?.to_owned();
        let (actor, pose) = self.scene.pose_or_active(Some(id))?;
        let (actor, mut copy) = (actor.id, pose.clone());
        self.actor_step("Duplicate Pose", |s| {
            copy.id = s.take_id()?;
            let new = copy.id;
            let actor = s.animation.actors.actor_mut(actor)?;
            copy.name = actor.free_pose_name(&name, None);
            let at = actor.poses.iter().position(|p| p.id == id);
            actor
                .poses
                .insert(at.map_or(actor.poses.len(), |i| i + 1), copy);
            actor.active_pose = Some(new);
            Ok(new)
        })
    }

    /// PO-07: no pose is active afterwards, when it was the active one.
    pub fn delete_pose(&mut self, id: u64) -> Result<()> {
        let actor = self.scene.pose_or_active(Some(id))?.0.id;
        self.actor_step("Delete Pose", |s| {
            let actor = s.animation.actors.actor_mut(actor)?;
            actor.poses.retain(|p| p.id != id);
            actor.active_pose = actor.active_pose.filter(|p| *p != id);
            Ok(())
        })
    }

    fn edit_pose(
        &mut self,
        label: &str,
        id: u64,
        edit: impl FnOnce(&Scene, &Actor, &mut Pose) -> Result<()>,
    ) -> Result<()> {
        let (actor, pose) = self.scene.pose_or_active(Some(id))?;
        let (actor_id, mut pose) = (actor.id, pose.clone());
        edit(&self.scene, actor, &mut pose)?;
        self.actor_step(label, |s| {
            let actor = s.animation.actors.actor_mut(actor_id)?;
            if let Some(slot) = actor.poses.iter_mut().find(|p| p.id == id) {
                *slot = pose;
            }
            Ok(())
        })
    }
}
