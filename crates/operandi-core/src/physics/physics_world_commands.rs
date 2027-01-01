//! The World item commands (core side): adding a simulation of any
//! registered kind and editing it. They run as `operandi.physics.world.*`
//! lines, like the other physics commands. A World item is removed like
//! any item, by deleting it.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md).
use serde_json::{Map, Value, json};

use crate::physics::physics_world::WorldEdit;
use crate::physics_commands::{PhysicsCommand, boolean, id_arg};
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable World item edit (`PhysicsCommand::World`).
#[derive(Clone, Debug, PartialEq)]
pub enum WorldCommand {
    /// Adds a World item of `kind` reading `links`, and selects it.
    Add {
        kind: String,
        links: Vec<u64>,
    },
    Edit {
        items: Vec<u64>,
        edit: WorldEdit,
    },
}

const NOT_WORLD: &str = "Select World simulation items";

impl Editor {
    pub(crate) fn physics_world(&mut self, cmd: WorldCommand) -> Result<()> {
        match cmd {
            WorldCommand::Add { kind, links } => {
                let before = self.scene.clone();
                let id = self.scene.add_world(&kind, links)?;
                let label = self
                    .scene
                    .item(id)
                    .map_or_else(String::new, |i| i.name.clone());
                self.scene.select_item(Some(id));
                self.record(format!("Add {label}"), before);
                Ok(())
            }
            WorldCommand::Edit { items, edit } => {
                self.check_world_edit(&edit)?;
                let items: Vec<u64> = (items.into_iter())
                    .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_world()))
                    .collect();
                if items.is_empty() {
                    return Err(NOT_WORLD.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(w) = self.scene.item_mut(id).and_then(|i| i.world_item_mut()) {
                        edit.apply(w);
                    }
                }
                self.record(edit.label(), before);
                Ok(())
            }
        }
    }

    fn check_world_edit(&self, edit: &WorldEdit) -> Result<()> {
        match edit {
            WorldEdit::Solver(Some(id))
                if !self
                    .scene
                    .item(*id)
                    .is_some_and(|i| i.dynamics_solver().is_some()) =>
            {
                Err(format!("Item {id} isn't a Dynamics Solver"))
            }
            WorldEdit::Links(links) => {
                match links.iter().find(|&&l| self.scene.item(l).is_none()) {
                    Some(l) => Err(format!("There is no item {l}")),
                    None => Ok(()),
                }
            }
            WorldEdit::Setting(key, _) if key.is_empty() => Err("attr names the setting".into()),
            _ => Ok(()),
        }
    }
}

fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

/// A command line's word as the JSON it spells (`0.25`, `true`, `[1,2]`,
/// `null`), else as the word itself. The line's tokenizer takes the outer
/// braces off a group (`value:{"maxX":true}` comes as `"maxX":true`), so
/// what reads as an object's inside is one.
fn parsed(value: Value) -> Value {
    match value {
        Value::String(s) => serde_json::from_str(&s)
            .or_else(|_| serde_json::from_str::<Value>(&format!("{{{s}}}")))
            .unwrap_or(Value::String(s)),
        v => v,
    }
}

/// Item ids from `value`: one, or a list.
fn ids(value: &Value) -> Result<Vec<u64>> {
    let value = &parsed(value.clone());
    let one = |v: &Value| {
        let id = match v {
            Value::String(s) => s.trim().parse::<u64>().ok(),
            v => v.as_u64().or_else(|| {
                v.as_f64()
                    .filter(|f| f.fract() == 0.0 && *f >= 0.0)
                    .map(|f| f as u64)
            }),
        };
        id.ok_or_else(|| "value is an item id or a list of them".to_string())
    };
    match value {
        Value::Array(list) => list.iter().map(one).collect(),
        Value::Null => Ok(Vec::new()),
        v => Ok(vec![one(v)?]),
    }
}

/// `operandi.physics.world.set attr:<name> value:<v>`'s edit. `enable`,
/// `solver` and `links` are the item's own; any other name is a key of
/// its kind's settings, whose value is taken as given (a number, a word,
/// a list); `null` removes it.
fn world_edit(a: &Args) -> Result<WorldEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    let value = parsed(a.get("value").cloned().unwrap_or(Value::Null));
    Ok(match attr {
        "enable" => WorldEdit::Enabled(boolean(a)?),
        "solver" => WorldEdit::Solver(match value {
            Value::Null => None,
            v => Some(*ids(&v)?.first().ok_or("value is a Dynamics Solver's id")?),
        }),
        "links" => WorldEdit::Links(ids(&value)?),
        key => WorldEdit::Setting(key.to_owned(), value),
    })
}

/// The handler of `operandi.physics.world.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.world.add" => WorldCommand::Add {
            kind: (a.get("kind").and_then(Value::as_str))
                .ok_or("kind names the simulation")?
                .to_owned(),
            links: match a.get("links") {
                Some(v) => ids(v)?,
                None => e.scene.picked_items(),
            },
        },
        "operandi.physics.world.set" => WorldCommand::Edit {
            items: items_arg(e, a)?,
            edit: world_edit(a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::World(cmd))))
}

/// The World items for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    (e.scene.world_items())
        .map(|item| {
            let w = item.world_item().expect("filtered");
            json!({
                "item": item.id,
                "name": item.name,
                "kind": w.kind,
                "enable": w.enabled,
                "solver": w.solver,
                "links": w.links,
                "settings": w.settings,
                "problem": e.scene.world_problem(item.id),
            })
        })
        .collect()
}
