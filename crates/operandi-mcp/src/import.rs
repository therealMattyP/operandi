//! `scene_import`: add the meshes of an interchange file (OBJ, STL, glTF/GLB,
//! VideoScape GEO, PLY, FBX, Alembic, 3MF, USD) to the open scene as one
//! undo step.
//!
//! The work is core's `Editor::import_into`
//! (`operandi_core::interchange::import_into`), which scripts reach as
//! `operandi.scene.import`; this file only adds the tool's schema and
//! answer. Nothing here opens a dialog; every problem is an error result
//! and the scene is left as it was.
use operandi_core::Editor;
use operandi_core::command_exec::req_str;
use operandi_core::interchange;
use serde_json::{Map, Value, json};
use std::path::Path;

type Result<T> = std::result::Result<T, String>;

/// The `tools/list` entry.
pub fn definition() -> Value {
    json!({
        "name": "scene_import",
        "description": format!(
            "Add the meshes of an interchange file ({}) to the open scene, as one undo step (\"Import <file>\"). Same reader and File I/O preferences as File > Import, but the scene is kept: the file's meshes are added as separate items with no hierarchy, each item's transform baked into its points (its materials join the shader tree when the scene has none of the same tag), and become the item selection. USD files (.usd, .usda, .usdc, .usdz) are the exception: their Xform hierarchy comes in as parented items with local transforms, quads and n-gons, UV sets, colour maps, creases and bound materials as Material Groups, with the USD import dialog's defaults (units and up axis from the file; instances arrive as copies; cameras and lights are not imported yet). Never opens a dialog: a missing, unreadable or unsupported file is an error and nothing changes. .opscene files open with scene_load; .lxo needs File > Open in the app. To write an interchange file, command_run scene.saveAs {{filename, format?}}.",
            interchange::IMPORT_EXTENSIONS.join(", ")
        ),
        "inputSchema": {"type": "object", "properties": {
            "path": {"type": "string", "description": "The file to import."}
        }, "required": ["path"], "additionalProperties": false}
    })
}

/// Run `scene_import` on the (staged) editor (`Editor::import_into`, the
/// same step as `operandi.scene.import`). Returns the added items (id,
/// name, parent) and the reader's notes on what didn't come across.
pub fn scene_import(e: &mut Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("scene_import", args, &["path"])?;
    let given = req_str(args, "path")?;
    let report = e.import_into(Path::new(given)).map_err(|why| {
        // Name the bridge's own tools in core's refusals.
        let why = why.replace("scene.open (MCP scene_load)", "scene_load");
        match why.strip_prefix("Import ") {
            Some(rest) => format!("scene_import {rest}"),
            None => why,
        }
    })?;
    Ok(json!({"imported": report.items, "notes": report.notes}))
}
