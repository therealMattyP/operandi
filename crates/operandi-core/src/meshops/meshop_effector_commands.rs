//! Script commands for effector items (meshop_effector.rs, MFP-05):
//! `operandi.effector.setRest` (the effector's rest pose becomes where it
//! is now) and `operandi.effector.mode` (its Deformation Mode). Operandi's
//! own names; each is one undo step (UIC-224).
use crate::meshops::meshop_effector::{DeformationMode, EffectorEdit};
use crate::muscle_commands::id_arg;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The effector a command acts on: `item`, else the active item.
fn effector_arg(e: &Editor, a: &Args) -> Result<u64> {
    let id = match id_arg(a, "item")? {
        Some(id) => id,
        None => e.scene.active().ok_or("Select an effector item")?.id,
    };
    if !e.scene.item(id).is_some_and(|i| i.is_effector()) {
        return Err("That item isn't an effector".into());
    }
    Ok(id)
}

/// The handler for `operandi.effector.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let item = effector_arg(e, a)?;
    let edit = match name {
        "operandi.effector.setRest" => EffectorEdit::SetRest,
        "operandi.effector.mode" => {
            let word = crate::command_exec::req_str(a, "mode")?;
            EffectorEdit::Mode(DeformationMode::parse(word).ok_or_else(|| {
                format!("“{word}” isn't a Deformation Mode: use world, local, localYZ, localXZ or localXY")
            })?)
        }
        _ => return Err(format!("Unknown effector command {name}")),
    };
    Ok(Some(Command::EditEffector { item, edit }))
}
