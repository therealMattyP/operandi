//! `operandi.command.query` (UIC-163): the commands there are, as JSON, so
//! a script or kit can look one up instead of guessing its arguments.
use crate::command_registry::{self, ArgType, COMMANDS, Entry, Unit};
use serde_json::{Map, Value, json};

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

/// `operandi.command.query [name:<command>] [filter:<word>]`: one command
/// in full, or the names of those that match.
pub fn answer(
    e: &crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Option<Result<String, String>> {
    if name != "operandi.command.query" {
        return None;
    }
    let text = |key: &str| a.get(key).and_then(Value::as_str).map(str::trim);
    if let Some(wanted) = text("name") {
        let kit = crate::kit_commands::find(e, wanted);
        let entry = match &kit {
            Some(kit) => Some(&kit.entry),
            None => command_registry::find(wanted),
        };
        return Some(
            entry
                .map(|entry| describe(entry).to_string())
                .ok_or_else(|| format!("No command {wanted}")),
        );
    }
    let kits = crate::kit_commands::kit_commands(e);
    let entries = COMMANDS.iter().chain(kits.iter().map(|k| &k.entry));
    let names: Vec<&str> = command_registry::matching_in(entries, text("filter").unwrap_or(""))
        .into_iter()
        .map(|e| e.name)
        .collect();
    Some(Ok(json!(names).to_string()))
}

/// `args` are the ones a typed line takes and `json_args` the ones a
/// command that needs no window takes; a command may have either or both.
fn describe(entry: &Entry) -> Value {
    let args: Vec<Value> = entry
        .args
        .iter()
        .map(|arg| {
            json!({
                "name": arg.name,
                "type": format!("{:?}", arg.ty).split('(').next().map(str::to_lowercase),
                "choices": match arg.ty {
                    ArgType::Choice(names) => Some(names),
                    _ => None,
                },
                "unit": (arg.unit != Unit::None).then(|| format!("{:?}", arg.unit).to_lowercase()),
                "default": arg.default,
                "required": !arg.optional,
            })
        })
        .collect();
    let json_args: Vec<Value> = entry
        .json
        .iter()
        .flat_map(|json| json.args)
        .map(|arg| {
            json!({
                "name": arg.name,
                "type": arg.kind,
                "required": arg.required,
                "help": arg.about,
            })
        })
        .collect();
    json!({
        "name": entry.name,
        "area": entry.area.label(),
        "help": entry.help,
        "about": entry.json.map(|json| json.about),
        "usage": entry.usage(),
        "example": entry.example,
        "aliases": entry.aliases,
        "args": args,
        "json_args": json_args,
        "class": entry.class().map(|c| c.label()),
        "query": entry.flags.query,
        "headless": entry.flags.headless,
    })
}
