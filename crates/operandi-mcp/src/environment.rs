//! `environment_set`: the scene's environment (what a ray sees when it
//! misses every object) from the bridge, in one call and one undo step:
//! its type, sky colours, intensity, visibility, fog and an image (an
//! HDRI) on it.
//!
//! Every field goes through the same `item.channel` channels the
//! Properties panel uses (`environment_channels.rs`), so ranges and
//! refusals are the panel's; the image goes through Load Image's own
//! command (`Command::SetEnvironmentImage`). The answer is the
//! environment as `item_get` reports it.
use crate::bridge::Result;
use operandi_core::command_exec::{self, fold_steps};
use operandi_core::environment::Environment;
use operandi_core::item_list::AddItemKind;
use operandi_core::{Command, Editor};
use serde_json::{Map, Value, json};
use std::path::Path;

/// Where a field's channel lives: on the Environment item, or on its
/// Environment Material layer.
#[derive(Clone, Copy, PartialEq)]
enum On {
    Item,
    Material,
}

/// Every field `environment_set` takes besides `environment` and
/// `image`: (field, channel, where, unit / values).
const FIELDS: &[(&str, &str, On, &str)] = &[
    (
        "intensity",
        "intensity",
        On::Item,
        "factor (1 = as the colours say)",
    ),
    (
        "visible_to_camera",
        "visCamera",
        On::Item,
        "true / false: the camera sees the sky behind the objects",
    ),
    (
        "visible_to_indirect",
        "visIndirect",
        On::Item,
        "true / false: it lights the scene",
    ),
    (
        "visible_to_reflection",
        "visReflection",
        On::Item,
        "true / false",
    ),
    (
        "visible_to_refraction",
        "visRefraction",
        On::Item,
        "true / false",
    ),
    (
        "type",
        "type",
        On::Material,
        "Constant, 2 Color Gradient, 4 Color Gradient, Overcast or Physically-based Daylight",
    ),
    (
        "zenith_color",
        "zenColor",
        On::Material,
        "[r, g, b] 0-1, the top of the sky (Constant uses it alone)",
    ),
    (
        "sky_color",
        "skyColor",
        On::Material,
        "[r, g, b] 0-1, the sky at the horizon",
    ),
    (
        "ground_color",
        "gndColor",
        On::Material,
        "[r, g, b] 0-1, the ground at the horizon",
    ),
    (
        "nadir_color",
        "nadColor",
        On::Material,
        "[r, g, b] 0-1, straight down",
    ),
    (
        "sky_exponent",
        "skyExp",
        On::Material,
        "how the sky blends from horizon to zenith",
    ),
    (
        "ground_exponent",
        "gndExp",
        On::Material,
        "how the ground blends from horizon to nadir",
    ),
    (
        "haze",
        "haze",
        On::Material,
        "Physically-based Daylight's haze",
    ),
    (
        "fog_type",
        "fogType",
        On::Material,
        "None, Linear, Exponential, Underwater or Layered (stored; renders don't show fog yet)",
    ),
    ("fog_start", "fogStart", On::Material, "m"),
    ("fog_end", "fogEnd", On::Material, "m"),
    ("fog_density", "fogDensity", On::Material, "fraction 0-1"),
    (
        "fog_altitude",
        "fogAltitude",
        On::Material,
        "m, Layered fog's base",
    ),
    (
        "fog_falloff",
        "fogFalloff",
        On::Material,
        "Layered fog's falloff with height",
    ),
    (
        "mist_start",
        "mistStart",
        On::Item,
        "m, where the Mist output starts",
    ),
    (
        "mist_depth",
        "mistDepth",
        On::Item,
        "m past Mist Start to full mist",
    ),
    (
        "mist_falloff",
        "mistFalloff",
        On::Item,
        "power the mist rises by (1 even)",
    ),
];

/// The `tools/list` entry.
pub fn definition() -> Value {
    let mut props: Map<String, Value> = FIELDS
        .iter()
        .map(|(k, _, _, unit)| (k.to_string(), json!({"description": unit})))
        .collect();
    props.insert(
        "environment".into(),
        json!({"type": "integer", "description": "The environment item's id; default the top environment, made when the scene has none."}),
    );
    props.insert(
        "image".into(),
        json!({"type": "string", "description": "A picture file (HDR, EXR, PNG, JPEG ...) that becomes the environment's image (an HDRI), as Load Image… does: it replaces the picture of the environment's image layer, keeping its rotation and opacity, or adds an Image Map layer above the Environment Material."}),
    );
    json!({
        "name": "environment_set",
        "description": "Set the scene's environment (the Shader Tree's Environments section: what a ray sees when it misses every object), as one undo step \"Environment Properties\": type, sky colours, intensity, visibility, fog and an image (HDRI). Fields left out keep their values. Same channels as the Properties panel (command_run item.channel reaches each one too); answers the environment as item_get reports it. Colours are [r, g, b] 0-1, distances metres.",
        "inputSchema": {"type": "object", "properties": props, "additionalProperties": false}
    })
}

/// The environment item `args` names, or the top one; `None` when the
/// scene has none and none was named.
fn target(e: &Editor, args: &Map<String, Value>) -> Result<Option<u64>> {
    match args.get("environment").filter(|v| !v.is_null()) {
        Some(v) => {
            let id = v.as_u64().ok_or("environment is an item id")?;
            match e.scene.item(id) {
                Some(i) if i.environment.is_some() => Ok(Some(id)),
                Some(_) => Err(format!("Item {id} is not an environment")),
                None => Err(format!("No item {id}")),
            }
        }
        None => Ok(e.scene.environments().next().map(|i| i.id)),
    }
}

/// A field's value as `item.channel` takes it: colours as "r,g,b".
fn channel_value(key: &str, v: &Value) -> Result<Value> {
    if !key.ends_with("_color") {
        return Ok(v.clone());
    }
    let c = v
        .as_array()
        .filter(|c| c.len() == 3 && c.iter().all(Value::is_number))
        .ok_or_else(|| format!("{key} is [r, g, b]"))?;
    let parts: Vec<String> = c.iter().map(|x| x.to_string()).collect();
    Ok(json!(parts.join(",")))
}

/// Makes the image at `path` environment `env`'s image.
fn set_image(e: &mut Editor, env: u64, path: &str) -> Result<()> {
    let (width, height) = operandi_core::node_graph::picture_size(Path::new(path))
        .map_err(|why| format!("image: can't read {path} as a picture ({why})"))?;
    e.dispatch(Command::SetEnvironmentImage {
        path: path.into(),
        width,
        height,
        item: Some(env),
    })
}

/// Runs `environment_set` on the (staged) editor and returns the
/// environment's id.
pub fn environment_set(e: &mut Editor, args: &Map<String, Value>) -> Result<u64> {
    let known: Vec<&str> = FIELDS
        .iter()
        .map(|f| f.0)
        .chain(["environment", "image"])
        .collect();
    crate::commands::check_keys("environment_set", args, &known)?;
    let start = e.history_mark();
    let env = match target(e, args)? {
        Some(id) => id,
        None => {
            // Create Environment (ENV §6), keeping the item selection.
            let selected = e.scene.selected_items();
            e.dispatch(Command::AddItem(AddItemKind::Environment))?;
            e.dispatch(Command::SelectItems(selected))?;
            e.scene
                .environments()
                .next()
                .map(|i| i.id)
                .ok_or("Couldn't make an environment")?
        }
    };
    let material = environment(e, env)?.material.id;
    for (key, channel, on, _) in FIELDS {
        let Some(v) = args.get(*key).filter(|v| !v.is_null()) else {
            continue;
        };
        let mut a = Map::new();
        match on {
            On::Item => a.insert("item".into(), json!(env)),
            On::Material => a.insert("layer".into(), json!(material)),
        };
        a.insert("name".into(), json!(channel));
        a.insert("value".into(), channel_value(key, v)?);
        command_exec::run(e, "item.channel", &a).map_err(|why| format!("{key}: {why}"))?;
    }
    if let Some(path) = args.get("image").filter(|v| !v.is_null()) {
        let path = path.as_str().ok_or("image is a file path")?;
        set_image(e, env, path)?;
    }
    if e.steps_since(start) > 0 {
        fold_steps(e, start, "Environment Properties");
    }
    Ok(env)
}

fn environment(e: &Editor, id: u64) -> Result<&Environment> {
    e.scene
        .item(id)
        .and_then(|i| i.environment.as_deref())
        .ok_or_else(|| format!("Item {id} is not an environment"))
}

/// The environment `id` as `item_get` and `environment_set` report it.
pub fn environment_json(e: &Editor, id: u64) -> Result<Value> {
    let env = environment(e, id)?;
    let s = &env.material.settings;
    Ok(json!({
        "intensity": env.intensity,
        "visible_to_camera": env.visible_to_camera,
        "visible_to_indirect": env.visible_to_indirect,
        "visible_to_reflection": env.visible_to_reflection,
        "visible_to_refraction": env.visible_to_refraction,
        "material_layer": env.material.id,
        "type": s.kind.label(),
        "zenith_color": s.zenith,
        "sky_color": s.sky,
        "ground_color": s.ground,
        "nadir_color": s.nadir,
        "sky_exponent": s.sky_exponent,
        "ground_exponent": s.ground_exponent,
        "haze": s.daylight.haze,
        "fog_type": s.fog.fog_type.label(),
        "fog_start": s.fog.start,
        "fog_end": s.fog.end,
        "fog_density": s.fog.density,
        "fog_altitude": s.fog.base_altitude,
        "fog_falloff": s.fog.altitude_falloff,
        "image": e.scene.environment_image(id).map(|i| i.path.clone()),
        "layers": env.layers.iter().map(|n| json!({"id": n.id, "name": n.name})).collect::<Vec<_>>(),
    }))
}
