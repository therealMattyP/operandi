//! Import into the open scene (`operandi.scene.import`, Python
//! `operandi.import_file`, MCP `scene_import`): the meshes of an
//! interchange file (OBJ, STL, glTF/GLB, VideoScape GEO, PLY, FBX,
//! Alembic, 3MF, USD ...) join the open scene as one undo step.
//!
//! The file is read by the same reader as File > Import ([`super::import`]),
//! but the result joins the open scene instead of replacing it: the items
//! go in through the Item/Assembly preset load (`Command::LoadPreset`),
//! which adds items, their material groups and material tags in one step.
//! Nothing here opens a dialog; every problem is an error and the scene is
//! left as it was. Moved here from the MCP bridge so scripts reach it too.
use crate::preset::{Preset, PresetHeader, PresetKind};
use crate::{Command, Editor, Result};
use serde_json::{Map, Value, json};
use std::path::Path;

/// What an import added: each new item's id, name and parent, and the
/// reader's notes on what didn't come across.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub items: Vec<Value>,
    pub notes: Vec<String>,
}

/// Why `path` can't be imported into the open scene, or `None`.
fn refusal(path: &Path, given: &str) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "opscene" => Some("Import adds interchange files; open .opscene files with scene.open (MCP scene_load)".into()),
        "lxo" => Some("Import can't read .lxo files (their import asks which groups to bring in); use File > Open in the app".into()),
        _ if !super::is_importable(path) => Some(format!(
            "Import reads {} files, not {given}",
            super::IMPORT_EXTENSIONS.join(", ")
        )),
        _ if !path.is_file() => Some(format!("No file at {given}")),
        _ => None,
    }
}

impl Editor {
    /// Adds the meshes of the interchange file at `path` to the open scene
    /// as one undo step labelled "Import <file>". The added items become
    /// the item selection, as MCP `scene_import` always made them (the
    /// Item/Assembly preset load selects what it adds).
    pub fn import_into(&mut self, path: &Path) -> Result<ImportReport> {
        let given = path.display().to_string();
        if let Some(why) = refusal(path, &given) {
            return Err(why);
        }
        let imported = super::import(path)?;
        if imported.scene.items.iter().all(|i| i.is_texture_item()) {
            return Err(format!("{given} holds no meshes to import"));
        }
        let before: Vec<u64> = self.scene.items.iter().map(|i| i.id).collect();
        self.dispatch(Command::LoadPreset {
            preset: Box::new(Preset {
                header: PresetHeader {
                    // Assembly keeps the file's hierarchy and item transforms.
                    kind: PresetKind::Assembly,
                    thumbnail: None,
                    source: None,
                },
                scene: imported.scene,
            }),
            group: None,
        })?;
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(step) = self.history.undo.last_mut().map(std::sync::Arc::make_mut) {
            step.label = format!("Import {file}");
        }
        let items = self
            .scene
            .items
            .iter()
            .filter(|i| !before.contains(&i.id))
            .map(|i| json!({"id": i.id, "name": i.name, "parent": i.parent}))
            .collect();
        Ok(ImportReport {
            items,
            notes: imported.notes,
        })
    }
}

/// `operandi.scene.import filename:` (registry handler).
pub fn run(e: &mut Editor, _name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    let given = a
        .get("filename")
        .and_then(Value::as_str)
        .ok_or("filename is required")?;
    e.import_into(Path::new(given))?;
    Ok(None)
}
