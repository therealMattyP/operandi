//! Falloffs from kits as typed lines, history lines and script arguments:
//! `tool.set falloff.kit.loom.box on|off|?` and
//! `falloff.kit.loom.box size:0.5 world:true mix:add`, as Operandi's own
//! falloffs have them.
use crate::command_line::{SculptLine, tokens};
use crate::kits::kit_falloffs::{KitFalloff, is_name, named, seen};
use crate::kits::kit_manifest::MeshOpField;
use crate::{Falloff, MixMode, Result};
use serde_json::{Map, Value, json};

/// The falloff `name` of a kit that is on, with the values of `arguments`:
/// JSON, or text as it is typed. `type` and `mix` are the caller's.
pub fn kit_falloff(name: &str, arguments: &Map<String, Value>) -> Result<KitFalloff> {
    let kind = named(name).ok_or_else(|| format!("No kit that is on has a falloff {name}"))?;
    let mut falloff = kind.falloff();
    for (key, value) in arguments {
        match key.as_str() {
            "type" | "mix" => {}
            _ if value.is_null() => {}
            "world" => {
                let world = switch(value).ok_or("world is true or false")?;
                if !falloff.reads_places() {
                    return Err(format!(
                        "{} reads no places, so it has no world",
                        kind.info().title
                    ));
                }
                falloff.set_world(world);
            }
            key => {
                let field = falloff.info().decl.fields.iter().find(|f| f.key == key);
                let value = field.map_or_else(|| value.clone(), |field| typed(field, value));
                falloff.set(key, &value)?;
            }
        }
    }
    Ok(falloff)
}

fn switch(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(on) => Some(*on),
        Value::String(text) => match text.to_ascii_lowercase().as_str() {
            "true" | "on" | "1" => Some(true),
            "false" | "off" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Typed text as the value it stands for; what doesn't fit is refused where
/// it is set.
fn typed(field: &MeshOpField, value: &Value) -> Value {
    let Value::String(text) = value else {
        return value.clone();
    };
    let read = match field.kind.as_str() {
        "check" => switch(value).map(Value::Bool),
        "choice" => {
            let mut choices = field.choices.iter();
            choices
                .position(|choice| choice.eq_ignore_ascii_case(text))
                .map(|index| json!(index))
                .or_else(|| text.parse::<u64>().ok().map(Value::from))
        }
        "count" => text.parse::<u64>().ok().map(Value::from),
        _ => text.parse::<f64>().ok().map(Value::from),
    };
    read.unwrap_or_else(|| value.clone())
}

fn mix(word: &str) -> Result<MixMode> {
    MixMode::ALL
        .into_iter()
        .find(|mix| mix.label().eq_ignore_ascii_case(word))
        .ok_or_else(|| "mix is multiply, add, subtract, max or min".into())
}

/// The line `text` when it is about a kit's falloff, else `None`.
pub fn kit_falloff_line(text: &str) -> Option<SculptLine> {
    let words =
        tokens(text).unwrap_or_else(|_| text.split_whitespace().map(str::to_owned).collect());
    let first = words.first()?;
    let read = if first.eq_ignore_ascii_case("tool.set") {
        let name = words.get(1).filter(|name| is_name(name))?;
        tool_set(name, words.get(2).map(String::as_str))
    } else if is_name(first) {
        with_values(first, &words[1..])
    } else {
        return None;
    };
    Some(read.unwrap_or_else(SculptLine::Usage))
}

fn tool_set(name: &str, mode: Option<&str>) -> Result<SculptLine> {
    let on = match mode {
        Some("?") => None,
        Some(word) => match switch(&json!(word)) {
            Some(on) => Some(on),
            None => return Err("Unsupported tool.set mode; use on, off or ?".into()),
        },
        None => Some(true),
    };
    let falloff = match seen(name) {
        // One whose kit is off can still be taken away.
        Some(kind) if on != Some(true) => kind.falloff(),
        _ => kit_falloff(name, &Map::new())?,
    };
    Ok(SculptLine::Falloff {
        falloff: Falloff::Kit(falloff),
        mix: MixMode::Multiply,
        on,
    })
}

fn with_values(name: &str, words: &[String]) -> Result<SculptLine> {
    let mut arguments = Map::new();
    for word in words {
        let (key, value) = word
            .split_once(':')
            .ok_or_else(|| format!("Name the values of {name}, as key:value ({word})"))?;
        arguments.insert(key.to_owned(), json!(value));
    }
    let mix = match arguments.get("mix").and_then(Value::as_str) {
        Some(word) => mix(word)?,
        None => MixMode::Multiply,
    };
    Ok(SculptLine::Falloff {
        falloff: Falloff::Kit(kit_falloff(name, &arguments)?),
        mix,
        on: Some(true),
    })
}
