//! Transform stack commands (#1074, ITS-30..33), one section of `COMMANDS`.
use super::*;

use crate::camera_props::TransformReset;
use crate::command_exec::{opt_str, opt_u64, req_str, req_u32, vec3};
use crate::scene_items::transform_stack::StackKind;
use crate::scene_items::transform_stack_commands::StackEdit;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};
fn parse_kind(word: &str) -> Result<StackKind> {
    StackKind::ALL
        .into_iter()
        .find(|k| k.label().eq_ignore_ascii_case(word))
        .ok_or_else(|| format!("kind is position, rotation or scale, not {word}"))
}

fn row_arg(a: &Map<String, Value>, key: &str) -> Result<usize> {
    Ok(req_u32(a, key)? as usize)
}

/// The script entry point for every `operandi.transform.*Entry` command.
fn script_command(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    let item = match opt_u64(a, "item")? {
        Some(id) => id,
        None => e.scene.selection.item.ok_or("No active item")?,
    };
    let entry = || req_u32(a, "entry");
    let edit = match name.rsplit('.').next().unwrap_or(name) {
        "addEntry" => StackEdit::Add {
            kind: parse_kind(req_str(a, "kind")?)?,
            row: match a.get("row") {
                None | Some(Value::Null) => 0,
                Some(_) => row_arg(a, "row")?,
            },
            name: opt_str(a, "name")?.map(str::to_owned),
        },
        "deleteEntry" => StackEdit::Delete { entry: entry()? },
        "moveEntry" => StackEdit::Move {
            from: row_arg(a, "from")?,
            to: row_arg(a, "to")?,
        },
        "resetEntry" => StackEdit::Reset { entry: entry()? },
        "renameEntry" => StackEdit::Rename {
            entry: entry()?,
            name: req_str(a, "name")?.to_owned(),
        },
        "setEntry" => StackEdit::SetValue {
            entry: entry()?,
            value: vec3(a.get("value").ok_or("value is required")?)?,
        },
        other => return Err(format!("{other} isn't a transform stack command")),
    };
    Ok(Some(Command::TransformStackEdit { item, edit }))
}

/// `operandi.transform.zero` on the selected items.
fn zero_command(e: &mut Editor, _: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    let word = opt_str(a, "type")?.unwrap_or("all");
    let part = TransformReset::parse(word)
        .filter(|p| *p != TransformReset::Shear)
        .ok_or_else(|| format!("type is translation, rotation, scale or all, not {word}"))?;
    let items = e.scene.selected_items();
    Ok(Some(Command::ZeroTransform { items, part }))
}

const ENTRY_ARG: JsonArg = jreq(
    "entry",
    "integer",
    "The entry's id, as `operandi.transform.addEntry` made it. Rows can move; the id stays.",
);

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.transform.addEntry", Items, "Adds a Position, Rotation or Scale entry to an item's transform stack, at a row (0 = top).")
        .operandi()
        .undo()
        .on_editor(
            "Add a transform entry of kind position, rotation or scale at row (0 = top, default), starting at no move, no turn or 100%. One undo step.",
            &[
                jreq("kind", "string", "position, rotation or scale."),
                jopt("row", "integer", "Where it goes, counted from the top; default 0."),
                jopt("name", "string", "The entry's name; default `<Kind> (<item>)`."),
                JSON_ITEM,
            ],
            script_command,
        )
        .example("operandi.transform.addEntry kind:position row:0"),
    script("operandi.transform.deleteEntry", Items, "Deletes an added entry from an item's transform stack.")
        .operandi()
        .undo()
        .on_editor(
            "Delete an added transform entry. The item's own Position, Rotation and Scale can't be deleted. One undo step.",
            &[ENTRY_ARG, JSON_ITEM],
            script_command,
        )
        .example("operandi.transform.deleteEntry entry:0"),
    script("operandi.transform.moveEntry", Items, "Moves one row of an item's transform stack to another row; the item moves with it.")
        .operandi()
        .undo()
        .on_editor(
            "Move the row at from to row to (0 = top). Nothing compensates: the item's placement changes with the order. One undo step.",
            &[
                jreq("from", "integer", "The row to move, counted from the top."),
                jreq("to", "integer", "Where it goes."),
                JSON_ITEM,
            ],
            script_command,
        )
        .example("operandi.transform.moveEntry from:0 to:1"),
    script("operandi.transform.resetEntry", Items, "Puts an added transform entry back to no move, no turn or 100%.")
        .operandi()
        .undo()
        .on_editor(
            "Reset an added transform entry to its default value. The item's own entries reset with transform.reset. One undo step.",
            &[ENTRY_ARG, JSON_ITEM],
            script_command,
        )
        .example("operandi.transform.resetEntry entry:0"),
    script("operandi.transform.renameEntry", Items, "Renames an added transform entry.")
        .operandi()
        .undo()
        .on_editor(
            "Rename an added transform entry. One undo step.",
            &[ENTRY_ARG, jreq("name", "string", "The new name."), JSON_ITEM],
            script_command,
        )
        .example("operandi.transform.renameEntry entry:0 name:Offset"),
    script("operandi.transform.setEntry", Items, "Sets an added transform entry's X, Y and Z value.")
        .operandi()
        .undo()
        .on_editor(
            "Set an added entry's value as [x, y, z]: metres for position, radians for rotation, factors for scale. One undo step.",
            &[ENTRY_ARG, jreq("value", "array", "[x, y, z]."), JSON_ITEM],
            script_command,
        )
        .example("operandi.transform.setEntry entry:0 value:[1,0,0]"),
    script("operandi.transform.zero", Items, "Moves the selected items' translation, rotation, scale or all three into new transform entries, so their own values read zero; nothing moves.")
        .operandi()
        .undo()
        .on_editor(
            "Move part of every selected item's transform into a new entry of its transform stack, named Position Zero, Rotation Zero or Scale Zero, and set the item's own value to 0 (100% for scale), so nothing moves on screen. Locked items are skipped. One undo step, none when nothing changes.",
            &[jopt(
                "type",
                "string",
                "translation, rotation, scale or all; default all.",
            )],
            zero_command,
        )
        .example("operandi.transform.zero rotation"),
];
