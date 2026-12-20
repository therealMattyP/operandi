//! `select.item`'s mode argument (the map's Select Item, PD-Q12): set
//! (the default) makes the item the only selected one; add, remove and
//! toggle change the item selection around it, so a script selects several
//! items for Merge Meshes, Parent to Group Locator or Delete one command
//! at a time. The map types mode as an integer; Operandi takes the words,
//! and 0-3 in the same order (set, add, remove, toggle), provisional
//! (docs/SPECIFICATION_QUESTIONS.md, "select.item mode numbers"). mask is
//! accepted, not used yet.
use crate::command_exec::opt_u64;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

/// How `select.item` changes the item selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Set,
    Add,
    Remove,
    Toggle,
}

const MODES: [(&str, Mode); 4] = [
    ("set", Mode::Set),
    ("add", Mode::Add),
    ("remove", Mode::Remove),
    ("toggle", Mode::Toggle),
];

fn mode(a: &Map<String, Value>) -> Result<Mode> {
    let bad = |v: &Value| format!("mode is set, add, remove or toggle (or 0-3), not {v}");
    match a.get("mode") {
        None | Some(Value::Null) => Ok(Mode::Set),
        Some(v @ Value::String(s)) => {
            let s = s.trim();
            MODES
                .iter()
                .enumerate()
                .find(|(n, (name, _))| name.eq_ignore_ascii_case(s) || s == n.to_string())
                .map(|(_, (_, m))| *m)
                .ok_or_else(|| bad(v))
        }
        Some(v) => v
            .as_u64()
            .and_then(|n| MODES.get(n as usize))
            .map(|(_, m)| *m)
            .ok_or_else(|| bad(v)),
    }
}

/// The command `select.item item? mode? mask?` runs.
pub(crate) fn command(e: &Editor, a: &Map<String, Value>) -> Result<Command> {
    let item = opt_u64(a, "item")?;
    let mode = mode(a)?;
    let Some(id) = item else {
        return match mode {
            Mode::Set => Ok(Command::SelectItem(None)),
            _ => Err("select.item add, remove and toggle need an item".into()),
        };
    };
    if e.scene.item(id).is_none() {
        return Err(format!("No item {id}"));
    }
    let selected = e.scene.selected_items();
    Ok(match mode {
        Mode::Set => Command::SelectItem(Some(id)),
        Mode::Toggle => Command::ToggleItemSelection(id),
        // The added item becomes the primary (last picked) one, as a
        // Shift-click makes it.
        Mode::Add => Command::SelectItems(
            std::iter::once(id)
                .chain(selected.into_iter().filter(|&s| s != id))
                .collect(),
        ),
        Mode::Remove => {
            let rest: Vec<u64> = selected.into_iter().filter(|&s| s != id).collect();
            if rest.is_empty() {
                Command::SelectItem(None)
            } else {
                Command::SelectItems(rest)
            }
        }
    })
}
