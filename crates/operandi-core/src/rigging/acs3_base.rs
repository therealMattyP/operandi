//! The Auto Rig's Base controller (ACS3 port, leftovers batch 2b): the
//! ring on the floor that carries the whole rig. The Root hangs from it,
//! the Base panel rides on it, and it is the "rig space" that Isolate
//! Orientation and the head's target follow.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From the Biped preset (`Presets/Rigs/Biped.lxp`):
//! `Base_Main (Ctrl)` is the top controller (in the Base module's Rigging
//! folder, Animation Space `dynamic`); `Root_Main` follows the Base's
//! socket through its space locator, and the modules' `RigSpace` plugs
//! (the Head's target among them) follow the same socket.
//!
//! PROVISIONAL (ACSF-Q54 in docs/SPECIFICATION_QUESTIONS.md): it is drawn
//! as a ring (the preset's arrow and ring sizes are drawn at a scale this
//! port doesn't copy) and starts at the rig's place on the floor.
use crate::Result;
use crate::acs3_controllers::{Look, Shape, set_world};
use crate::character_rig::{Part, add_locator};
use crate::locator::LocatorKind;
use crate::scene::Scene;
use glam::{DMat4, DVec3};

/// The Base controller's role.
pub const ROLE: &str = "base.C.main";

/// Its name (ACS3's).
pub const NAME: &str = "Base_Main (Ctrl)";

/// The Root controller's role (it hangs from the Base).
const ROOT_ROLE: &str = "root.C.main";

/// The ring's radius, in reference sizes: wider than the Root's box so
/// both can be picked.
const RADIUS: f64 = 0.15;

/// Whether `role` is the Base controller's.
pub fn is_role(role: &str) -> bool {
    role == ROLE
}

/// How the Base is drawn.
pub const fn look() -> Look {
    Look {
        shape: Shape::Circle,
        size: DVec3::new(RADIUS, RADIUS, RADIUS),
        offset: DVec3::ZERO,
    }
}

/// The Base's rest place: the rig's, turned like it, without its scale.
pub(super) fn rest(scene: &Scene, root: u64) -> Result<DMat4> {
    let (_, q, t) = scene.world_matrix(root)?.to_scale_rotation_translation();
    Ok(DMat4::from_rotation_translation(q, t))
}

/// Makes (or, rebuilding, moves back to rest) the Base controller of an
/// ACS3 rig whose FK controllers are built, and hangs the Root from it.
/// Keeps its id and keys.
pub fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let (Some(group), Some(main)) = (rig.controllers_group, rig.controller(ROOT_ROLE)) else {
        return Ok(());
    };
    let rest = rest(scene, root)?;
    let id = match rig.controller(ROLE).filter(|id| scene.item(*id).is_some()) {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != Some(group) {
                scene.set_parent(id, Some(group), true)?;
            }
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Controller,
            NAME,
            Some(group),
            rest.w_axis.truncate(),
        )?,
    };
    set_world(scene, id, rest)?;
    if scene.item(main).and_then(|i| i.parent) != Some(id) {
        scene.set_parent(main, Some(id), true)?;
    }
    let c = scene.character_rig_mut(root).expect("checked");
    c.controllers.retain(|p| !is_role(&p.role));
    c.controllers.push(Part {
        role: ROLE.into(),
        item: id,
    });
    Ok(())
}

/// The item that stands for the rig's space: the Base controller, or the
/// rig's root before it is built.
pub fn rig_space(scene: &Scene, root: u64) -> u64 {
    scene
        .character_rig(root)
        .and_then(|r| r.controller(ROLE))
        .filter(|id| scene.item(*id).is_some())
        .unwrap_or(root)
}
