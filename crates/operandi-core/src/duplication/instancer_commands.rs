//! Headless arguments for edits made in the Instancer Properties panels.
use crate::{Command, Editor, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub(crate) fn command(
    e: &mut Editor,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Option<Command>> {
    let item = crate::command_exec::opt_u64(args, "item")?.ok_or("item is required")?;
    Ok(Some(match name {
        "operandi.generator.set" => Command::SetGenerator {
            item,
            settings: settings(
                args,
                e.scene.item(item).and_then(|i| i.generator.as_deref()),
            )?,
        },
        "operandi.pushApart.set" => Command::SetPushApart {
            item,
            settings: settings(
                args,
                e.scene.item(item).and_then(|i| i.push_apart.as_deref()),
            )?,
        },
        "operandi.pointOp.set" => Command::SetPointOp {
            item,
            settings: settings(args, e.scene.item(item).and_then(|i| i.point_op.as_deref()))?,
        },
        "operandi.pointOp.remove" => Command::RemovePointOp { item },
        "operandi.pointOp.move" => Command::MovePointOp {
            item,
            instancer: crate::command_exec::opt_u64(args, "instancer")?
                .ok_or("instancer is required")?,
            to: match args.get("direction").and_then(Value::as_str) {
                Some("up") => crate::duplication::point_op::StackMove::Up,
                Some("down") => crate::duplication::point_op::StackMove::Down,
                _ => return Err("direction is up or down".into()),
            },
        },
        "operandi.generator.freeze" => Command::FreezePoints { item },
        "operandi.replicator.addOperator" => Command::AddInstancerOperator {
            item,
            kind: Box::new(
                args.get("type")
                    .and_then(Value::as_str)
                    .and_then(crate::duplication::point_op::OpKind::parse)
                    .ok_or("type is transform or shade")?,
            ),
        },
        "operandi.replicator.set" => Command::SetReplicator {
            item,
            settings: settings(
                args,
                e.scene.item(item).and_then(|i| i.replicator.as_deref()),
            )?,
        },
        "operandi.replicator.detach" => Command::DetachInstances {
            item,
            ids: serde_json::from_value(args.get("ids").ok_or("ids is required")?.clone())
                .map_err(|err| format!("ids: {err}"))?,
        },
        "operandi.replicator.pickCopies" => Command::PickInstanceCopies {
            item,
            ids: serde_json::from_value(args.get("ids").ok_or("ids is required")?.clone())
                .map_err(|err| format!("ids: {err}"))?,
            add: crate::command_exec::opt_bool(args, "add")?.unwrap_or(false),
        },
        _ => return Err(format!("Unknown Instancer command {name}")),
    }))
}

/// The command's new settings: `settings` as given (omitted fields take
/// their defaults), or with `merge:true` laid over the item's `current`
/// ones, so a script can change one value and keep the rest.
fn settings<T: DeserializeOwned + Serialize>(
    args: &Map<String, Value>,
    current: Option<&T>,
) -> Result<Box<T>> {
    let value = args.get("settings").ok_or("settings is required")?;
    let given = match value {
        // The typed command line passes its grouped JSON argument as text.
        Value::String(text) => serde_json::from_str(text),
        value => Ok(value.clone()),
    }
    .map_err(|err| format!("settings: {err}"))?;
    let merged = if crate::command_exec::opt_bool(args, "merge")?.unwrap_or(false) {
        let current =
            current.ok_or("merge:true needs an item with these settings to merge into")?;
        let mut base = serde_json::to_value(current).map_err(|err| format!("settings: {err}"))?;
        merge(&mut base, given);
        base
    } else {
        given
    };
    serde_json::from_value(merged).map_err(|err| format!("settings: {err}"))
}

/// Lays `over` onto `base`: objects merge key by key, anything else
/// (numbers, lists, null) replaces.
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                match base.get_mut(&key) {
                    Some(slot) => merge(slot, value),
                    None => {
                        base.insert(key, value);
                    }
                }
            }
        }
        (base, over) => *base = over,
    }
}

#[cfg(test)]
mod tests {
    use super::merge;
    use serde_json::json;

    #[test]
    fn merge_keeps_what_is_not_given() {
        let mut base =
            json!({"seed": 3, "time": {"offset": 1.0, "speed": 100.0}, "variants": [1, 2]});
        merge(&mut base, json!({"time": {"offset": 2.0}, "variants": [5]}));
        assert_eq!(
            base,
            json!({"seed": 3, "time": {"offset": 2.0, "speed": 100.0}, "variants": [5]})
        );
    }
}
