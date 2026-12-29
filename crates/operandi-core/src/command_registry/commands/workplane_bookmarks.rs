//! Work plane bookmark commands (GS-42).
use super::*;
use crate::workplane_bookmarks::run;

const NAME: JsonArg = jreq("name", "string", "The bookmark's name.");

pub(super) const COMMANDS: &[Entry] = &[
    script(
        "operandi.workPlane.addBookmark",
        Items,
        "Bookmarks the selected polygons for the work plane, or the whole mesh with none selected.",
    )
    .on_editor(
        "Give the selected polygons a work plane bookmark, or every polygon of the active mesh when none is selected. A bookmark is only a name on polygons: it holds no position.",
        &[NAME],
        run,
    )
    .args(&[arg("name", TEXT, N)])
    .operandi()
    .undo()
    .example("operandi.workPlane.addBookmark Roof"),
    script(
        "operandi.workPlane.useBookmark",
        Items,
        "Selects a bookmark's polygons and aligns the work plane to them again.",
    )
    .on_editor(
        "Select the polygons carrying a work plane bookmark and align the work plane to them where they are now. Switches to Polygons mode.",
        &[
            NAME,
            jopt(
                "plane",
                "integer",
                "The plane to take when the polygons face every way, as a closed mesh's do: 0 XZ (default), 1 YZ, 2 XY.",
            ),
        ],
        run,
    )
    .args(&[arg("name", TEXT, N), opt("plane", INT, N, Some("0"))])
    .operandi()
    .undo()
    .example("operandi.workPlane.useBookmark Roof"),
    script(
        "operandi.workPlane.renameBookmark",
        Items,
        "Renames a work plane bookmark on the selected polygons, or everywhere with none selected.",
    )
    .on_editor(
        "Rename a work plane bookmark on the selected polygons that carry it, or on all of them when none is selected.",
        &[NAME, jreq("to", "string", "The new name.")],
        run,
    )
    .args(&[arg("name", TEXT, N), arg("to", TEXT, N)])
    .operandi()
    .undo()
    .example("operandi.workPlane.renameBookmark Roof Lid"),
    script(
        "operandi.workPlane.removeBookmark",
        Items,
        "Takes a work plane bookmark off the whole mesh.",
    )
    .on_editor(
        "Remove a work plane bookmark from the whole active mesh, whatever is selected.",
        &[NAME],
        run,
    )
    .args(&[arg("name", TEXT, N)])
    .operandi()
    .undo()
    .example("operandi.workPlane.removeBookmark Roof"),
];
