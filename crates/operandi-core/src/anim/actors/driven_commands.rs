//! The typed `operandi.drivenAction.*` commands (spec DA-01..17).
use super::commands::{Args, action_id, actor_id, flag};
use crate::{Command, Editor, Result};

/// The handler of every `operandi.drivenAction.*` line.
pub fn run_driven(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.drivenAction.set" => e.set_driven(action_id(e, a)?)?,
        "operandi.drivenAction.remove" => e.remove_driven(action_id(e, a)?)?,
        "operandi.drivenAction.keyForward" => e.key_driven(action_id(e, a)?, false)?,
        "operandi.drivenAction.keyReverse" => e.key_driven(action_id(e, a)?, true)?,
        "operandi.drivenAction.enable" => {
            let id = action_id(e, a)?;
            let was = e.scene.action_or_active(Some(id))?.1.driven;
            let on = flag(a, "on")?.unwrap_or_else(|| was.is_some_and(|d| d.off));
            e.enable_driven(id, on)?;
        }
        "operandi.drivenAction.disableAll" => {
            let id = actor_id(e, a)?;
            let was = e.scene.actor_or_current(Some(id))?.driving_off;
            e.disable_driving(id, flag(a, "on")?.unwrap_or(!was))?;
        }
        "operandi.drivenAction.selectDrivers" => {
            let id = action_id(e, a)?;
            let keys: Vec<_> = e.scene.animation.drivers(id).collect();
            if keys.is_empty() {
                return Err("The action has no drivers; use Set Driven Action first".into());
            }
            e.select_channels(&keys, false);
        }
        _ => return Err(format!("Unknown driven action command {name}")),
    }
    Ok(None)
}
