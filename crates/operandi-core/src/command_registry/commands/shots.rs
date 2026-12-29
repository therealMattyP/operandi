//! The shot list (shots/): one row per shot on top of render passes.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.shot.add", Render, "Add a shot to the shot list.")
        .on_editor(
            "Add a shot below the selected row, one undo step; it becomes the selected row. Takes the same fields as operandi.shot.set.",
            &[
                jopt("code", "string", "Its code (default the next free SH010, SH020 ...)."),
                jopt("name", "string", "Its name."),
                jopt("frames", "string", "First-last frame (1-120), or one frame for a still."),
                jopt("camera", "string", "Camera id or name."),
                jopt("note", "string", "Note."),
                jopt("status", "string", "Status text."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.add code:SH010 name:{Chair reveal} frames:1-120"),
    script("operandi.shot.delete", Render, "Delete a shot.")
        .on_editor(
            "Delete a shot, one undo step; an entered shot is left first.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.delete shot:SH010"),
    script("operandi.shot.duplicate", Render, "Duplicate a shot.")
        .on_editor(
            "Copy a shot below itself with a free code, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.duplicate shot:SH010"),
    script("operandi.shot.move", Render, "Move a shot to another row.")
        .on_editor(
            "Move a shot to row index (from 0), one undo step.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
                jreq("index", "integer", "The row it moves to, from 0."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.move shot:SH020 index:0"),
    script("operandi.shot.set", Render, "Change a shot: code, name, frames, camera, note, status, Render, its passes in a group, an actor's action, or a free column.")
        .on_editor(
            "Change shot fields, one undo step. group: with passes: picks passes in that pass group (several, split by |, render once per combination; empty picks none). actor: with action: picks the action that actor plays, and shows the actor as a column.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
                jopt("code", "string", "New code."),
                jopt("name", "string", "Name."),
                jopt("frames", "string", "First-last frame, one frame, or empty to keep the scene's range."),
                jopt("camera", "string", "Camera id or name (empty: the scene's render camera)."),
                jopt("note", "string", "Note."),
                jopt("status", "string", "Status text."),
                jopt("render", "boolean", "Ticked for Render Marked."),
                jopt("group", "string", "A pass group (id or name)."),
                jopt("passes", "string", "Its passes, split by | (Oak|Walnut)."),
                jopt("actor", "string", "An actor (id or name)."),
                jopt("action", "string", "The action it plays in the shot (id or name; none: the animation outside every action; empty: no pick)."),
                jopt("column", "string", "A free column (for name templates)."),
                jopt("value", "string", "The free column's value (empty removes it)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.set shot:PS100 group:Material passes:{Oak|Walnut}"),
    script("operandi.shot.current", Render, "Select a row in the shot list (view state).")
        .on_editor(
            "Pick the row the panel selects; not an undo step.",
            &[
                jopt("shot", "string", "Shot id or code, or none."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .operandi()
        .example("operandi.shot.current shot:SH010"),
    script("operandi.shot.enter", Render, "Enter a shot: its passes, actions, camera and frames.")
        .on_editor(
            "Activate the pass the shot picks in each shown group and the action it picks for each shown actor, make its camera the render camera and its frames the scene range, one undo step. The shot only picks: nothing else changes.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.enter shot:SH010"),
    script("operandi.shot.leave", Render, "Leave the entered shot.")
        .on_editor(
            "Put back the frame range, render camera and actions the scene had before the shot, one undo step; passes stay as they are.",
            &[],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.leave"),
    script("operandi.shot.skip", Render, "Leave a pass combination of a shot out of its renders (or back in).")
        .on_editor(
            "Skip one combination of the groups a shot picks several passes in, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
                jreq("combo", "string", "One pass per such group, in column order, split by |."),
                jopt("skip", "boolean", "false takes it back in (default true)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.skip shot:PS100 combo:{Walnut|Daylight}"),
    script("operandi.shot.template", Render, "Set the name template of shot renders.")
        .on_editor(
            "Set the template ({code}, {name}, {status}, {passes}, a pass group's or an actor's name, or a free CSV column), one undo step.",
            &[
                jopt("template", "string", "The template; empty uses {code}_{passes}."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.template template:{{code}_{Material}_v001}"),
    script("operandi.shot.showGroup", Render, "Show a pass group as a column of the shot list.")
        .on_editor(
            "Add a pass group column (each shot picks its passes there), one undo step.",
            &[
                jreq("group", "string", "Pass group id or name."),
                jopt("index", "integer", "Column place, from 0 (default the end)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.showGroup group:Material"),
    script("operandi.shot.hideGroup", Render, "Hide a pass group column of the shot list.")
        .on_editor(
            "Remove the column (the pass group stays), one undo step.",
            &[
                jreq("group", "string", "Pass group id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.hideGroup group:Material"),
    script("operandi.shot.showActor", Render, "Show an actor as a column of the shot list.")
        .on_editor(
            "Add an actor's column (each shot picks the action it plays there), one undo step.",
            &[
                jreq("actor", "string", "Actor id or name."),
                jopt("index", "integer", "Column place among the actors, from 0 (default the end)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.showActor actor:Robot"),
    script("operandi.shot.hideActor", Render, "Hide an actor's column of the shot list.")
        .on_editor(
            "Remove the column (the actor and the shots' picks stay, but hidden picks don't count), one undo step.",
            &[
                jreq("actor", "string", "Actor id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.hideActor actor:Robot"),
    script("operandi.shot.render", Render, "Render the ticked shots (each pass combination as its own render).")
        .on_editor(
            "Render shots one after another with Cycles, each frame of each shot to <name>_<frame>.<format>; the scene comes back as it was. The app runs it; cancel:true stops after the current picture.",
            &[
                jopt("shots", "string", "Shot ids or codes, split by | (default every ticked shot)."),
                jopt("marked", "boolean", "Only ticked shots (default true without shots)."),
                jopt("folder", "string", "Folder (default the project's renders folder)."),
                jopt("format", "string", "png or exr (default png)."),
                jopt("samples", "integer", "Samples per pixel."),
                jopt("width", "integer", "Picture width (with height)."),
                jopt("height", "integer", "Picture height (with width)."),
                jopt("cancel", "boolean", "Stop the running batch."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .side_effect()
        .operandi()
        .example("operandi.shot.render format:exr"),
    script("operandi.shot.exportCsv", Render, "Export the shot list as CSV.")
        .on_editor(
            "Write one row per shot: code, name, frames, camera, status, note, render, one column per shown pass group (several passes split by |), one per shown actor (action:Name) and the free columns.",
            &[
                jreq("path", "string", "The .csv file."),
                jopt("semicolon", "boolean", "Separate fields with ; for a spreadsheet set to German."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .operandi()
        .example("operandi.shot.exportCsv path:/tmp/shots.csv"),
    script("operandi.shot.importCsv", Render, "Import a shot list from CSV (rows are matched by code).")
        .on_editor(
            "Read a CSV into the shot list, one undo step; new codes make shots, create:true makes missing passes and group:Name columns; dryRun:true only reports.",
            &[
                jopt("path", "string", "The .csv file."),
                jopt("text", "string", "The CSV text instead of a file."),
                jopt("create", "boolean", "Make missing passes and pass groups."),
                jopt("dryRun", "boolean", "Only report what would change."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.importCsv path:/tmp/shots.csv create:true"),
];
