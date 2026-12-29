//! `preset_save` and `preset_load`, for the bridge and for scripts.
use crate::bridge::Result;
use operandi_core::command_exec::{opt_bool, opt_u64, req_str};
use operandi_core::preset::{PresetKind, PresetSource};
use operandi_core::{Command, Editor, persistence};
use serde_json::{Map, Value, json};
use std::path::Path;

/// Saves items, an assembly, an environment, render settings or a material
/// as a preset.
pub(crate) fn save(e: &mut Editor, args: &Map<String, Value>) -> Result<Value> {
    let path = req_str(args, "path")?;
    let kind = PresetKind::from_script_name(req_str(args, "kind")?)
        .ok_or("kind must be item, assembly, environment, renderSettings or material")?;
    let lights = opt_bool(args, "lights")?.unwrap_or(true);
    let meshes = opt_bool(args, "meshes")?.unwrap_or(false);
    let cameras = opt_bool(args, "cameras")?.unwrap_or(false);
    let node = opt_u64(args, "node")?;
    let source = match kind {
        PresetKind::Item => PresetSource::Items,
        PresetKind::Assembly => PresetSource::Assembly,
        // Lights on unless lights:false; meshes only when asked.
        PresetKind::Environment => PresetSource::Environment {
            lights,
            meshes,
            cameras,
        },
        PresetKind::RenderSettings => PresetSource::RenderSettings,
        PresetKind::Material => {
            PresetSource::Material(node.ok_or("node is required for a material preset")?)
        }
    };
    let notes = e.save_preset(Path::new(path), source)?;
    Ok(json!({"saved": path, "kind": kind.script_name(), "notes": notes}))
}

/// Loads a preset into the scene; the caller stages it.
pub(crate) fn load(e: &mut Editor, args: &Map<String, Value>) -> Result<()> {
    let path = req_str(args, "path")?;
    let preset = persistence::load_preset(Path::new(path))?;
    let group = opt_u64(args, "group")?;
    e.dispatch(Command::LoadPreset {
        preset: Box::new(preset),
        group,
    })
}
