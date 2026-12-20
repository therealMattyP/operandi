//! Render outputs through the bridge: `render_outputs_get` lists the
//! Shader Tree's Render Output layers with their settings, and
//! `render_output_set` adds one (Add Layer ▸ Special ▸ Render Output) or
//! changes one, as one undo step.
//!
//! Settings are the output's Properties rows as `OutputSettings` saves
//! them (snake_case: `filename`, `format`, `max_depth`, `cryptomatte_type`
//! ...); a call changes only the keys it names. Edits go through the
//! panel's own edits (`ShaderTreeEdit::Add`, `Replace`, `SetOutput`), so
//! the scene, undo and save agree with the panel.
use crate::bridge::Result;
use operandi_core::render_outputs::OutputSettings;
use operandi_core::shader_tree::{NewLayer, NodeId, NodeKind, OutputEffect, ShaderTreeEdit};
use operandi_core::{Command, Editor};
use serde_json::{Map, Value, json};

/// Lower case letters and digits only: "Segment ID", "segment_id" and
/// "segmentId" all match.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// An effect's bridge name: "Segment ID" is `segment_id`.
fn effect_key(effect: OutputEffect) -> String {
    crate::shading::snake(effect.label())
}

/// The effect `name` names, or an error listing them all.
fn effect_named(name: &str) -> Result<OutputEffect> {
    let key = norm(name);
    OutputEffect::ALL
        .iter()
        .copied()
        .find(|e| norm(e.label()) == key)
        .ok_or_else(|| {
            let all: Vec<String> = OutputEffect::ALL.iter().map(|&e| effect_key(e)).collect();
            format!(
                "Unknown output effect {name}; use one of {}",
                all.join(", ")
            )
        })
}

/// One output as `render_outputs_get` reports it.
fn output_json(e: &Editor, id: NodeId) -> Result<Value> {
    let tree = &e.scene.shader_tree;
    let node = tree.get(id).ok_or_else(|| format!("No layer {id}"))?;
    let NodeKind::RenderOutput(effect) = node.kind else {
        return Err(format!(
            "Layer {id} ({}) is not a Render Output; render_outputs_get lists them",
            node.name
        ));
    };
    let settings = settings_json(&tree.output_settings(id))?;
    Ok(json!({
        "output": id,
        "name": node.name,
        "effect": effect_key(effect),
        "enable": node.layer.enable,
        "settings": settings,
    }))
}

/// `render_outputs_get`: every Render Output, top to bottom, and the
/// effects `render_output_set` can add.
pub fn outputs_get(e: &Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("render_outputs_get", args, &[])?;
    let tree = &e.scene.shader_tree;
    let outputs = tree
        .rows(&|_| false)
        .into_iter()
        .filter(|(n, _)| matches!(n.kind, NodeKind::RenderOutput(_)))
        .map(|(n, _)| output_json(e, n.id))
        .collect::<Result<Vec<_>>>()?;
    let effects: Vec<String> = OutputEffect::ALL.iter().map(|&x| effect_key(x)).collect();
    Ok(json!({"outputs": outputs, "effects": effects}))
}

/// Every setting a call can change, by its saved name. Files leave a few
/// out at their starting values (colour space, Cryptomatte, LPE); the
/// bridge lists them anyway so a script sees every key. Unbacked
/// settings (never saved) stay out.
fn settings_json(s: &OutputSettings) -> Result<Value> {
    let text = |e: serde_json::Error| e.to_string();
    let mut v = serde_json::to_value(s).map_err(text)?;
    let fields = v.as_object_mut().ok_or("settings didn't serialise")?;
    let always = [
        (
            "colorspace",
            serde_json::to_value(s.colorspace).map_err(text)?,
        ),
        (
            "cryptomatte_type",
            serde_json::to_value(s.cryptomatte_type).map_err(text)?,
        ),
        ("cryptomatte_levels", json!(s.cryptomatte_levels)),
        ("lpe", json!(s.lpe)),
    ];
    for (k, x) in always {
        fields.entry(k).or_insert(x);
    }
    Ok(v)
}

/// `settings` merged over `old`: only the keys given change; an unknown
/// key or a wrong type is an error naming it.
fn merged(old: &OutputSettings, given: &Map<String, Value>) -> Result<OutputSettings> {
    let mut all = settings_json(old)?;
    let fields = all.as_object_mut().ok_or("settings didn't serialise")?;
    for (k, v) in given {
        if !fields.contains_key(k) {
            let mut known: Vec<&String> = fields.keys().collect();
            known.sort();
            let known: Vec<&str> = known.iter().map(|s| s.as_str()).collect();
            return Err(format!(
                "Unknown output setting {k}; use {}",
                known.join(", ")
            ));
        }
        fields.insert(k.clone(), v.clone());
    }
    serde_json::from_value(all).map_err(|e| format!("Output settings: {e}"))
}

/// Adds a Render Output of `effect` at the top of the tree; returns its id.
fn add_output(e: &mut Editor, effect: OutputEffect) -> Result<NodeId> {
    let before: Vec<NodeId> = e.scene.shader_tree.nodes.iter().map(|n| n.id).collect();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::RenderOutput(effect),
        selected: None,
    }))?;
    e.scene
        .shader_tree
        .nodes
        .iter()
        .map(|n| n.id)
        .find(|id| !before.contains(id))
        .ok_or_else(|| "The output wasn't added".into())
}

/// Which output a `render_output_set` call edits: `output`, or a new
/// one of `effect`.
fn target(e: &mut Editor, args: &Map<String, Value>) -> Result<NodeId> {
    let given = |k: &str| args.get(k).filter(|v| !v.is_null());
    match (given("output"), given("effect")) {
        (Some(_), Some(_)) => {
            Err("Give output (to change one) or effect (to add one), not both".into())
        }
        (None, None) => {
            Err("Give output (a Render Output's layer id) or effect (to add one)".into())
        }
        (Some(id), None) => {
            let id = id.as_u64().ok_or("output is a layer id")?;
            output_json(e, id)?;
            Ok(id)
        }
        (None, Some(effect)) => {
            let effect = effect_named(effect.as_str().ok_or("effect is a name")?)?;
            add_output(e, effect)
        }
    }
}

/// `render_output_set`: adds or changes a Render Output (name, enable,
/// settings) in one undo step; returns its id.
pub fn output_set(e: &mut Editor, args: &Map<String, Value>) -> Result<NodeId> {
    crate::commands::check_keys(
        "render_output_set",
        args,
        &["output", "effect", "name", "enable", "settings"],
    )?;
    let start = e.history_mark();
    let id = target(e, args)?;
    let mut node = e.scene.shader_tree.get(id).cloned().ok_or("No output")?;
    let label = format!("Edit {}", node.name);
    let renamed = args.get("name").filter(|v| !v.is_null());
    let enable = args.get("enable").filter(|v| !v.is_null());
    if renamed.is_some() || enable.is_some() {
        if let Some(v) = renamed {
            node.name = v.as_str().ok_or("name is text")?.into();
        }
        if let Some(v) = enable {
            node.layer.enable = v.as_bool().ok_or("enable is true or false")?;
        }
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }))?;
    }
    match args.get("settings").filter(|v| !v.is_null()) {
        None => {}
        Some(Value::Object(given)) => {
            let settings = merged(&e.scene.shader_tree.output_settings(id), given)?;
            e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetOutput {
                node: id,
                settings: Box::new(settings),
                continuing: false,
            }))?;
        }
        Some(_) => return Err("settings is an object of setting: value".into()),
    }
    crate::properties::fold_steps(e, start, &label);
    Ok(id)
}

/// The two `tools/list` entries.
pub fn definitions() -> Vec<Value> {
    let effects: Vec<String> = OutputEffect::ALL.iter().map(|&x| effect_key(x)).collect();
    vec![
        json!({
            "name": "render_outputs_get",
            "description": "List the Shader Tree's Render Output layers, top to bottom: each one's layer id (output), name, effect, enable and settings (the output's Properties rows: filename, format, antialiasing, max_depth, normalize, cryptomatte_type, cryptomatte_levels, lpe ...), and the effects render_output_set can add.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }),
        json!({
            "name": "render_output_set",
            "description": "Add a Render Output (effect: depth, shading_normal, segment_id, cryptomatte, ambient_occlusion ...; it goes to the top of the Shader Tree, as Add Layer does) or change one (output: its layer id), as one undo step. settings changes only the keys it names, with the names render_outputs_get reports (for example {\"filename\": \"/renders/depth\", \"format\": \"OpenEXR (float)\", \"max_depth\": 20}; format is \"\" (as the render), \"PNG (8-bit)\", \"PNG (16-bit)\", \"JPEG\", \"TIFF (8-bit)\", \"TIFF (16-bit)\", \"OpenEXR (float)\", \"Radiance HDR\", \"Targa\" or \"BMP\" or {\"cryptomatte_type\": \"Material\"}; choices are spelled as render_outputs_get reports them). Normals are world space. Answers the output as render_outputs_get reports it.",
            "inputSchema": {"type": "object", "properties": {
                "output": {"type": "integer", "description": "The Render Output's layer id, to change it."},
                "effect": {"type": "string", "enum": effects, "description": "Add a new output of this effect."},
                "name": {"type": "string"},
                "enable": {"type": "boolean"},
                "settings": {"type": "object", "description": "Output settings to change; the rest keep their values."}
            }, "additionalProperties": false}
        }),
    ]
}

/// The output `id` as `render_outputs_get` reports it, for the answer.
pub fn answer(e: &Editor, id: NodeId) -> Result<Value> {
    output_json(e, id)
}
