//! Base root motion, adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt.
//!
//! In base_rootMotion.lxp the keyed controller's world transform drives
//! the bind locator. The Base socket moves under a sibling counter transform.
//! Cycle Mode feeds that transform the negative local translation and the
//! transposed local rotation, leaving the export joint free to travel.

use super::acs3_modules::{BASE, ModuleInstance};
use super::acs3_panels::{self, CYCLE_MODE};
use super::character_rig::{CharacterRig, JointPlan, Part, Side, add_locator, refuse_bound};
use super::character_rig_commands::{flag, setup_step, target_rig};
use super::{acs3_base, acs3_controllers, acs3_links as links, acs3_spaces};
use crate::item_delete::ChildrenOnDelete;
use crate::locator::LocatorKind;
use crate::rig::Piece;
use crate::{Command, Editor, Result, Scene};
use glam::{DMat4, DVec3};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

pub const ROLE: &str = "base.C.rootMotion";
pub(crate) const COUNTER: &str = "base.C.rootMotionCounter";
pub(crate) const KIND: &str = "rootMotionCounter";
const OPTION: &str = "rootMotion";
const BIND_NAME: &str = "Base_RootMotion";
const CONTROL_NAME: &str = "Base_RootMotion (Ctrl)";

fn is_base(module: &ModuleInstance) -> bool {
    module.kind == BASE && module.side == Side::Centre
}

fn enabled(modules: &[ModuleInstance]) -> bool {
    modules
        .iter()
        .any(|m| is_base(m) && m.options.iter().any(|o| o == OPTION))
}

fn enable(modules: &mut Vec<ModuleInstance>) {
    if let Some(base) = modules.iter_mut().find(|m| is_base(m)) {
        base.options.push(OPTION.into());
    } else {
        // Some built-in presets construct the Base outside the module list.
        modules.insert(
            0,
            ModuleInstance {
                name: "base".into(),
                kind: BASE.into(),
                side: Side::Centre,
                plug: None,
                owner: None,
                twin: None,
                options: vec![OPTION.into()],
                count: 0,
                tip: None,
                controller: false,
            },
        );
    }
}

/// The importer already collects the local names of each rig's bind locators.
pub(crate) fn import_option(modules: &mut Vec<ModuleInstance>, bind: &BTreeSet<String>) {
    if bind.contains(BIND_NAME) {
        enable(modules);
    }
}

pub fn run(e: &mut Editor, _: &str, args: &Map<String, Value>) -> Result<Option<Command>> {
    let on = flag(args, "on")?.ok_or("Set on to true or false")?;
    let root = target_rig(&e.scene, args)?;
    let rig = e.scene.character_rig(root).ok_or("No such rig")?;
    if !rig.is_acs3() || super::acs3_car::is_car(rig) {
        return Err("Root Motion needs an Auto Rig with a character Base".into());
    }
    let mut modules = rig.module_instances();
    if enabled(&modules) == on {
        return Ok(None);
    }
    if on {
        enable(&mut modules);
    } else {
        for base in modules.iter_mut().filter(|m| is_base(m)) {
            base.options.retain(|o| o != OPTION);
        }
        let template = (rig.acs3_template().expect("checked").modules)();
        // Drop the implicit Base entry if nothing else uses it.
        if !template.iter().any(is_base)
            && !modules.iter().any(|m| {
                m.plug.as_ref().is_some_and(|p| p.module == "base.C")
                    || m.owner.as_deref() == Some("base.C")
            })
        {
            modules.retain(|m| {
                !(is_base(m) && m.name == "base" && m.options.is_empty() && !m.controller)
            });
        }
    }
    let built = rig.skeleton_group.is_some();
    let template = (rig.acs3_template().expect("checked").modules)();
    setup_step(e, root, "Root Motion", |e| {
        e.scene
            .character_rig_mut(root)
            .ok_or("No such rig")?
            .modules = (modules != template).then_some(modules);
        // Never Build Skeleton here: it puts every controller back at rest
        // and every space back on Default, which would lose the pose.
        match (built, on) {
            (true, true) => add_to_built(&mut e.scene, root)?,
            (true, false) => remove_from_built(&mut e.scene, root)?,
            (false, _) => {}
        }
        Ok(true)
    })?;
    Ok(None)
}

/// Puts root motion into a rig that is already built, touching nothing the
/// animator set: poses, keys and spaces stay as they are.
fn add_to_built(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let group = rig.skeleton_group.ok_or("Build the skeleton first")?;
    let at = scene.world_matrix(root)?.w_axis.truncate();
    let bind = crate::skeleton::add_joint(scene, Some(group), at, BIND_NAME.into())?;
    let live = scene.character_rig_mut(root).expect("checked");
    live.joints.insert(
        0,
        Part {
            role: ROLE.into(),
            item: bind,
        },
    );
    wire(scene, root, bind)?;
    // The chains that hung from the skeleton group now hang from the joint,
    // at the same rest places.
    for joint in &rig.joints {
        if scene.item(joint.item).and_then(|i| i.parent) == Some(group) {
            scene.set_parent(joint.item, Some(bind), true)?;
        }
    }
    super::acs3_naming::refresh(scene, root);
    Ok(())
}

/// The reverse of [`add_to_built`], again leaving every pose alone.
fn remove_from_built(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let bind = rig.joint(ROLE);
    if let Some(bind) = bind {
        refuse_bound(scene, &[bind])?;
        for joint in &rig.joints {
            if scene.item(joint.item).and_then(|i| i.parent) == Some(bind) {
                scene.set_parent(joint.item, rig.skeleton_group, true)?;
            }
        }
        let live = scene.character_rig_mut(root).expect("checked");
        live.joints.retain(|p| p.item != bind);
    }
    unwire(scene, &rig, bind)
}

/// Insert the bind locator ahead of the chains plugged into the Base.
pub(super) fn plan(scene: &Scene, rig: &CharacterRig, joints: &mut Vec<JointPlan>) -> Result<()> {
    if enabled(&rig.module_instances()) {
        for joint in joints.iter_mut().filter(|p| p.parent.is_none()) {
            joint.parent = Some(ROLE.into());
        }
        joints.insert(
            0,
            JointPlan {
                role: ROLE.into(),
                name: BIND_NAME.into(),
                parent: None,
                at: scene.world_matrix(rig.root)?.w_axis.truncate(),
                leaf_aim: false,
            },
        );
    }
    Ok(())
}

pub(super) fn look(role: &str) -> Option<acs3_controllers::Look> {
    // Base piece preset size, relative to the rig's reference height.
    const SIZE: f64 = 0.075;
    (role == ROLE).then_some(acs3_controllers::Look {
        shape: acs3_controllers::Shape::Pyramid,
        size: DVec3::splat(SIZE),
        offset: DVec3::Z * (SIZE * 0.5),
    })
}

fn place(
    scene: &mut Scene,
    rig: &CharacterRig,
    role: &str,
    name: &str,
    parent: u64,
    kind: LocatorKind,
) -> Result<u64> {
    let at = scene.world_matrix(parent)?.w_axis.truncate();
    let id = match rig.controller(role).filter(|id| scene.item(*id).is_some()) {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != Some(parent) {
                scene.set_parent(id, Some(parent), true)?;
            }
            id
        }
        None => add_locator(scene, kind, name, Some(parent), at)?,
    };
    Ok(id)
}

/// Build Skeleton's part: the rig is at rest, with its spaces on Default.
pub(super) fn build(scene: &mut Scene, root: u64, old_bind: Option<u64>) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    match rig.joint(ROLE) {
        Some(bind) => wire(scene, root, bind)?,
        None => unwire(scene, &rig, old_bind)?,
    }
    acs3_spaces::reset(scene, root)
}

/// Makes the controller and the counter transform, and hangs what hung from
/// the Base from the counter instead. The counter sits exactly on the Base,
/// so each controller keeps its own values and stays where it is.
fn wire(scene: &mut Scene, root: u64, bind: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let group = rig
        .controllers_group
        .ok_or("Build the rig's controllers first")?;
    let master = rig.controller(acs3_base::ROLE).unwrap_or(group);
    let world = scene.world_matrix(master)?;
    let ctrl = place(
        scene,
        &rig,
        ROLE,
        CONTROL_NAME,
        master,
        LocatorKind::Controller,
    )?;
    let counter = place(
        scene,
        &rig,
        COUNTER,
        "Root Motion Counter",
        master,
        LocatorKind::Group,
    )?;
    acs3_controllers::set_world(scene, ctrl, world)?;
    acs3_controllers::set_world(scene, counter, world)?;
    // Skeleton alignment aims down the first child. The Base joint
    // instead matches its controller and has no skeletal orientation offset.
    // The Base may be posed, so the joint's rest comes from the rig's place.
    let rest = if master == group {
        world
    } else {
        acs3_base::rest(scene, root)?
    };
    super::skeleton::set_world_keep_children(scene, bind, rest)?;
    acs3_controllers::follow(scene, bind, ctrl, DMat4::IDENTITY)?;
    let tag = links::tag(OPTION, root);
    links::clear(scene, &tag);
    if let Some(panel) = acs3_panels::panel(&rig, "base", Side::Centre) {
        let id = links::new_id(scene)?;
        let mut p = Piece::new(id, KIND, counter, vec![master, ctrl]);
        p.names.insert("acs3".into(), tag.clone());
        scene.animation.rig.pieces.push(p);
        links::link(scene, &tag, (panel, CYCLE_MODE), (id, "enable"))?;
    }
    for part in &rig.controllers {
        if part.item == master
            || part.item == ctrl
            || part.item == counter
            || acs3_panels::is_role(&part.role)
        {
            continue;
        }
        if scene.item(part.item).and_then(|i| i.parent) == Some(master) {
            scene.set_parent(part.item, Some(counter), false)?;
        }
        redirect_space(scene, part.item, master, counter);
    }
    let live = scene.character_rig_mut(root).expect("checked");
    live.controllers
        .retain(|p| p.role != ROLE && p.role != COUNTER);
    live.controllers.extend([
        Part {
            role: ROLE.into(),
            item: ctrl,
        },
        Part {
            role: COUNTER.into(),
            item: counter,
        },
    ]);
    Ok(())
}

// Both a Default space and Isolate Orientation can read the Base socket.
fn redirect_space(scene: &mut Scene, item: u64, from: u64, to: u64) {
    for p in scene.animation.rig.pieces.iter_mut().filter(|p| {
        p.item == item
            && matches!(p.kind.as_str(), "dynamicParent" | super::acs3_isolate::KIND)
            && p.targets.first() == Some(&from)
    }) {
        p.targets[0] = to;
    }
}

fn unwire(scene: &mut Scene, rig: &CharacterRig, old_bind: Option<u64>) -> Result<()> {
    let counter = rig.controller(COUNTER);
    if let Some(counter) = counter
        && let Some(master) = scene.item(counter).and_then(|i| i.parent)
    {
        for p in &rig.controllers {
            if scene.item(p.item).and_then(|i| i.parent) == Some(counter) {
                scene.set_parent(p.item, Some(master), false)?;
            }
        }
        // Everything that followed the counter (Default spaces, a foot's
        // added space) follows the Base, which is in the same place.
        for piece in &mut scene.animation.rig.pieces {
            for target in piece.targets.iter_mut().filter(|t| **t == counter) {
                *target = master;
            }
        }
    }
    let mut stale: BTreeSet<_> = [rig.controller(ROLE), counter, old_bind]
        .into_iter()
        .flatten()
        .collect();
    if stale.is_empty() {
        return Ok(());
    }
    let items: Vec<_> = stale
        .iter()
        .copied()
        .filter(|id| scene.item(*id).is_some())
        .collect();
    if !items.is_empty() {
        scene.delete_items(&items, ChildrenOnDelete::MoveToRoot)?;
    }
    let tag = links::tag(OPTION, rig.root);
    let wiring: Vec<_> = scene
        .animation
        .rig
        .pieces
        .iter()
        .filter(|p| p.names.get("acs3") == Some(&tag) || stale.contains(&p.item))
        .map(|p| p.id)
        .collect();
    stale.extend(wiring);
    scene
        .animation
        .rig
        .pieces
        .retain(|p| !stale.contains(&p.id));
    scene
        .animation
        .channels
        .retain(|key, _| !stale.contains(&key.item));
    let live = scene.character_rig_mut(rig.root).expect("checked");
    live.controllers.retain(|p| !stale.contains(&p.item));
    Ok(())
}

pub(super) fn counter(piece: &Piece, world: DMat4, look: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let [master, ctrl] = piece.targets.as_slice() else {
        return world;
    };
    let base = look(*master);
    let local = base.inverse() * look(*ctrl);
    let (_, rotation, position) = local.to_scale_rotation_translation();
    base * DMat4::from_rotation_translation(rotation.inverse(), -position)
}
