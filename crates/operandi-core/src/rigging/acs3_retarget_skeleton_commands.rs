//! The Retarget Biped's skeleton Attach/Detach commands (ACS3 port,
//! acs3_retarget_skeleton.rs, spec RB-06): each a named command the MCP
//! bridge reaches, one undo step (UIC-224), run in the Form context
//! (Setup mode) so Attach measures from the rest pose.
//!
//! Ported from Auto Character System 3 by Lukasz Pazera, MIT; see
//! acs3_retarget_skeleton.rs for the sources.
use crate::character_rig_commands::{NO_RIG, target_rig};
use crate::rigging::acs3_bind_commands::form_step;
use crate::rigging::acs3_modules::BIPED_RETARGET;
use crate::rigging::acs3_retarget_skeleton as skeleton;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The handler for `operandi.acs.retargetSkeletonAttach` and `retargetSkeletonDetach`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or(NO_RIG)?;
    if rig.modules_of_kind(BIPED_RETARGET).is_empty() {
        return Err("This rig has no retarget skeleton: add a Retarget Biped rig".into());
    }
    match name {
        "operandi.acs.retargetSkeletonAttach" => {
            form_step(e, root, "Attach Retarget Skeleton", |e| {
                if skeleton::attach(&mut e.scene, root)? == 0 {
                    return Err("Build the rig's controllers first (Build Skeleton)".into());
                }
                Ok(true)
            })?
        }
        _ => {
            if !skeleton::is_attached(&e.scene, root) {
                return Err("The retarget skeleton isn't attached".into());
            }
            form_step(e, root, "Detach Retarget Skeleton", |e| {
                Ok(skeleton::detach(&mut e.scene, root))
            })?
        }
    }
    Ok(None)
}
