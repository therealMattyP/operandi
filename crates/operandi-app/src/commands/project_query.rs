//! `operandi.project.paths` (kit API 2): where the active project and its
//! standard folders are, read-only, so a kit (a renderer bridge, a cache
//! writer) saves renders, caches and exports where the project keeps them
//! (docs/PROJECT_SYSTEM.md). Kits can't make, set or change a project
//! through it. The project is the app's, so the app answers it; a script
//! outside the app gets "isn't a query".
//!
//! `operandi.scene.file`, likewise read-only: where the open scene is
//! saved, so a kit names what it writes after the scene (an exporter's
//! `<project>/cache/usd/<scene>.usdc`).
use crate::command_handlers::Commands;
use crate::*;
use operandi_core::command_registry::{self as table, Area};
use serde_json::{Map, Value, json};

pub(crate) const PROJECT_PATHS: &str = "operandi.project.paths";
pub(crate) const SCENE_FILE: &str = "operandi.scene.file";

/// `null` without a project; else its name, root and every standard
/// folder by kind (`renders`, `cache`, `sourceimages`, ...), as full
/// paths. Folders are listed even when missing on disk: a kit makes the
/// one it writes to.
pub(crate) fn project_paths(project: Option<&operandi_core::Project>) -> Value {
    let Some(project) = project else {
        return Value::Null;
    };
    let folders: Map<String, Value> = operandi_core::project::FOLDERS
        .iter()
        .map(|kind| {
            let folder = project
                .folder(kind)
                .unwrap_or_else(|| project.root().join(kind));
            (kind.to_string(), json!(folder.to_string_lossy()))
        })
        .collect();
    json!({
        "name": project.name(),
        "root": project.root().to_string_lossy(),
        "folders": folders,
    })
}

impl Operandi {
    /// The answer to [`PROJECT_PATHS`] for the active project.
    pub(crate) fn project_paths_answer(&self) -> String {
        project_paths(self.project.as_ref()).to_string()
    }

    /// The answer to [`SCENE_FILE`]: the open scene's `path` and file
    /// `name` (both `null` before its first save) and whether it has
    /// changes not saved yet (`modified`), as the MCP bridge's scene_info
    /// gives its document.
    pub(crate) fn scene_file_answer(&self) -> String {
        json!({
            "path": self.path.as_ref().map(|p| p.to_string_lossy()),
            "name": self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy()),
            "modified": self.dirty_exactly(),
        })
        .to_string()
    }
}

/// Registers the command, so it is listed and typing it shows the answer.
pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            PROJECT_PATHS,
            Area::Files,
            "Reads the active project as JSON: name, root and folders (renders, cache, sourceimages, exports...) as full paths, or null without a project. Read-only: for kits that save into the project.",
        )
        .operandi()
        .query(),
        |a, _| a.status = a.project_paths_answer(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    r.add_host_command(
        table::script(
            SCENE_FILE,
            Area::Files,
            "Reads where the open scene is saved as JSON: path and name (null before its first save) and modified (unsaved changes). Read-only: for kits that name their files after the scene.",
        )
        .operandi()
        .query(),
        |a, _| a.status = a.scene_file_answer(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kit_reads_the_project_folders_or_null() {
        let mut app = crate::tests::box_app();
        assert_eq!(app.app_query(PROJECT_PATHS).as_deref(), Some("null"));
        let root =
            std::env::temp_dir().join(format!("operandi-project-query-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        app.set_project(operandi_core::Project::create(&root, "Shots").unwrap());
        let text = app.app_query(PROJECT_PATHS).expect("the app answers it");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["name"], "Shots");
        assert_eq!(v["root"], json!(root.to_string_lossy()));
        for kind in ["renders", "cache", "sourceimages", "exports", "scripts"] {
            assert_eq!(
                v["folders"][kind],
                json!(root.join(kind).to_string_lossy()),
                "{kind}"
            );
        }
        // Read-only: asking doesn't change the project.
        assert_eq!(app.project.as_ref().map(|p| p.root()), Some(root.as_path()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_kit_reads_where_the_scene_is_saved() {
        let mut app = crate::tests::box_app();
        let read = |app: &crate::Operandi| -> Value {
            serde_json::from_str(&app.app_query(SCENE_FILE).expect("the app answers it")).unwrap()
        };
        let v = read(&app);
        assert_eq!((&v["path"], &v["name"]), (&Value::Null, &Value::Null));
        let dir = std::env::temp_dir().join(format!("operandi-scene-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("chair_v003.opscene");
        assert!(app.save(path.clone()));
        let v = read(&app);
        assert_eq!(v["path"], json!(path.to_string_lossy()));
        assert_eq!(v["name"], "chair_v003.opscene");
        assert_eq!(v["modified"], false);
        app.run(Command::NewMesh);
        assert_eq!(read(&app)["modified"], true);
        // Typed, it answers on the status line, and changes nothing.
        app.execute(SCENE_FILE);
        assert!(app.status.contains("chair_v003.opscene"), "{}", app.status);
        assert_eq!(app.path.as_deref(), Some(path.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
