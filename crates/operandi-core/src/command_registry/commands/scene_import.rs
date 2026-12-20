//! Import into the open scene (`operandi.scene.import`), for scripts and
//! the MCP bridge; File > Import's reader without its dialog.
use super::*;

pub(super) const ENTRY: Entry = script("operandi.scene.import", Files, "Import: adds the meshes of an interchange file to the open scene as one undo step, without a dialog (scripts).")
        .on_editor(
            "Add the meshes of an interchange file (OBJ, STL, glTF/GLB, GEO, PLY, FBX, Alembic, 3MF, USD ...) to the open scene as one undo step \"Import <file>\", with the same reader as File > Import. The added items keep the file's hierarchy and become the item selection. A missing, unreadable or unsupported file is an error and nothing changes; .opscene files open with scene.open and .lxo needs File > Open.",
            &[jreq("filename", "string", "The file to import.")],
            crate::interchange::import_into::run,
        )
        .undo()
        .operandi()
        .example("operandi.scene.import filename:/tmp/part.obj");
