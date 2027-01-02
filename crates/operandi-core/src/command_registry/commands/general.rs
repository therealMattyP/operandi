//! Help, Command History and tool commands (one section of `COMMANDS`, in table order).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    // ---------------------------------------------------------- help
    script(
        "cmds.showHelp",
        Help,
        "Lists help topics, or shows one command's arguments and help.",
    )
    .spelled("help")
    .args(&[opt("command", TEXT, N, None)])
    .query()
    .example("cmds.showHelp poly.flip"),
    script(
        "command.list",
        Help,
        "Lists every command (optionally those whose name or area contains a word) in the log.",
    )
        .operandi()
    .args(&[opt("filter", TEXT, N, None)])
    .query(),
    script("operandi.command.query", Help, "Reads the commands as JSON: every name, those a filter: matches, or everything about one name:.")
        .on_editor(
            "Read the commands as JSON. With name, one command in full: name, area, help, usage, example, aliases, args (what a typed line takes: name, type, choices, unit, default, required), json_args (what it takes without a window: name, type, required, help), class (undoable, UI, side effect or quiet), query and headless. Otherwise a list of names; filter keeps the ones in that area or with that word in their name. Commands a kit writes as [[command]] are in it; its [[python.command]] ones are not.",
            &[jopt("name", "string", "One command, by name or alias."), jopt("filter", "string", "An area (command.list shows them) or part of a name.")],
            crate::command_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.command.query name:poly.flip"),
    // ---------------------------------------------------------- history
    // Command History (HIS-11, HIS-22, HIS-50, CMD-40). Argument names
    // are provisional (CH-Q03).
    script("cmds.batch", Help, "Runs up to 9 command lines (c1:..c9:) as one undo step named label:, its lines kept as sub-commands.")
        .args(&[
            opt("label", TEXT, N, Some("Batch")),
            opt("c1", TEXT, N, None),
            opt("c2", TEXT, N, None),
            opt("c3", TEXT, N, None),
            opt("c4", TEXT, N, None),
            opt("c5", TEXT, N, None),
            opt("c6", TEXT, N, None),
            opt("c7", TEXT, N, None),
            opt("c8", TEXT, N, None),
            opt("c9", TEXT, N, None),
        ])
        .undo()
        .example("cmds.batch label:Two c1:poly.flip c2:poly.flip"),
    script("cmds.undoTo", Help, "Undoes or redoes until index: steps are done (0 undoes everything the undo list holds); the Undos tab's drag row runs it.")
        .args(&[arg("index", INT, N)])
        .quiet()
        .example("cmds.undoTo 0"),
    script("history.clear", Help, "Empties the Command History's History tab (results:true empties the Results tab instead).")
        .args(&[opt("results", BOOL, N, Some("false"))])
        .side_effect(),
    script("history.max", Help, "Sets or asks (?) how many lines the History tab keeps; the oldest go first.")
        .args(&[arg("count", TEXT, N)])
        .ui()
        .query()
        .example("history.max 1000"),
    script("history.resultsMax", Help, "Sets or asks (?) how many lines the Results tab keeps.")
        .args(&[arg("count", TEXT, N)])
        .ui()
        .query()
        .example("history.resultsMax 200"),
    // ---------------------------------------------------------- tools
    script("tool.set", Tools, "Starts (on), stops (off) or queries (?) a tool by id.")
        .args(&[
            arg("preset", ArgType::Choice(TOOL_IDS), N),
            arg("mode", ON_OFF_QUERY, N),
        ])
        .tool()
        .query()
        .example("tool.set prim.cube ?"),
    script("tool.attr", Tools, "Sets or queries (?) one setting of the live tool. For a live transform in Vertex mode, duplicateSelection true starts a copy of the selected loose points. falloff.linear (or falloff.2, the second falloff) in place of the tool sets a falloff, with or without a tool on.")
        .args(&[arg("tool", TEXT, N), arg("attr", TEXT, N), arg("value", TEXT, N)])
        .query()
        .example("tool.attr poly.spikey factor ?").undo(),
    crate::commands::kit_event_command::ENTRY,
    script("tool.reset", Tools, "Resets the active tool's settings.")
        .args(&[opt("tool", TEXT, N, None)]).undo(),
    // MN-05: Edit > Reset Tool Attributes and its key (SC-083).
    action("Reset Tool Attributes", Tools, "Puts the active tool's values back to the factory ones; the tool stays active.")
        .modo("tool.reset").undo(),
    script("operandi.tool.query", Tools, "Reads the open tool as JSON: its name, values, falloffs, Action Center and Symmetry; null with no tool.")
        .on_editor(
            "Read the open tool as JSON, or null with no tool: name (stays the same when the label is reworded), label, preset (the tool preset's id, or null), armed (waiting for its first click), error (why there is no preview, or null), values (as its Properties hold them; null for a tool with none), falloffs [{type, mix, values}], action_center and symmetry (as operandi.actionCenter.query and operandi.symmetry.query answer).",
            &[],
            crate::state_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.tool.query"),
    script("operandi.actionCenter.query", Tools, "Reads the Action Center as JSON: its name, and the centre and axes it gives on this selection.")
        .on_editor(
            "Read the Action Center as JSON: name (the menu's name, or null for a mixed pair), center_mode, axis_mode, center [x, y, z] in world metres, axes (the X, Y and Z axes as world directions), and groups [{item, center, axes}], one per piece that moves about its own centre (Local) or per item in Items mode. With a transform tool open these are that tool's; otherwise the ones Move would start with. With nothing to act on, center and axes are null and reason says why.",
            &[],
            crate::state_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.actionCenter.query"),
    script("operandi.actionCenter.place", Tools, "Puts the open tool's centre at the point at:, as a click in a view does.")
        .args(&[arg("at", TEXT, N)])
        .example("operandi.actionCenter.place at:{0 1 0}")
        .operandi()
        .undo(),
    script("operandi.falloff.weights", Tools, "Reads the active falloff's weight for every point of a mesh as JSON; null with no falloff.")
        .on_editor(
            "Read the whole falloff stack's weight for every point of a mesh, in point order, or null with no falloff.",
            &[jopt("item", "integer", "The mesh; the active one when left out.")],
            crate::state_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.falloff.weights"),
    script("operandi.symmetry.query", Tools, "Reads the Symmetry setting as JSON.")
        .on_editor(
            "Read Symmetry as JSON: on, axis (x, y, z, arbitrary, or null when off), normal and offset (metres; the plane is normal . p = offset in the mesh's own space), work_plane (the plane runs through the work plane's centre), topology and join_at_center (dragged pairs join at the plane).",
            &[],
            crate::state_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.symmetry.query"),
    script("tool.apply", Tools, "Applies the active tool and keeps it active.")
        .aliases(&["tool.doApply"])
        .undo(),
    script("operandi.tool.nextDrag", Tools, "Keeps what the open Move, Rotate, Scale or Transform tool did so far; the next values start again from there, as a second drag does.")
        .operandi()
        .undo(),
    script("tool.drop", Tools, "Drops the active tool, keeping its edit.").undo(),
    // MP-01: opens a form as a pop-over; Space runs it for Mini Properties.
    script("attr.formPopover", View, "Shows a form in a floating panel (form:MiniProps is Mini Properties, the floating Tool Properties); again hides it.")
        .args(&[
            arg("form", TEXT, N),
            opt("proficiency", TEXT, N, None),
            opt("pin", BOOL, N, Some("true")),
            opt("lockProficiency", BOOL, N, Some("false")),
            opt("focusFirstField", BOOL, N, Some("false")),
            opt("open", BOOL, N, None),
        ])
        .example("attr.formPopover form:MiniProps proficiency:mini lockProficiency:true pin:true")
        .ui(),
];
