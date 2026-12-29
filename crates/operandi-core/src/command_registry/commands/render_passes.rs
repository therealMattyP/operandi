//! Render pass groups and passes (render_passes.rs; one section of `COMMANDS`).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.passGroup.create", Render, "Create Pass Group: a render pass group from the named or selected channels; it becomes current.")
        .on_editor(
            "Create a render pass group, one undo step; it becomes the group the pass table shows.",
            &[
                jopt("name", "string", "Its name (default Passes)."),
                jopt("channels", "string", "item:name, layer:id:name or scene:name, comma separated (default the channel selection)."),
                jopt("items", "string", "Item ids or names for the group's Items (default none)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.create name:Looks channels:3:visible,layer:7:diffuse_color"),
    script("operandi.passGroup.delete", Render, "Delete a pass group (its active pass is deactivated first).")
        .on_editor(
            "Delete a pass group, one undo step; the scene gets the base values back.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.delete group:Looks"),
    script("operandi.passGroup.rename", Render, "Rename a pass group.")
        .on_editor(
            "Rename a pass group, one undo step.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jreq("name", "string", "New name."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.rename name:Lighting"),
    script("operandi.passGroup.current", Render, "Picks the pass group the pass table shows; none shows none.")
        .on_editor(
            "Pick the group the pass table shows; view state, not an undo step.",
            &[
                jopt("group", "string", "Group id or name, or none."),
            ],
            crate::render_passes::run,
        )
        .ui()
        .operandi()
        .example("operandi.passGroup.current group:Looks"),
    script("operandi.passGroup.addChannels", Render, "Add channels to a pass group, so its passes can override them.")
        .on_editor(
            "Add channels to a pass group, one undo step; ones already in it stay.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("channels", "string", "item:name, layer:id:name or scene:name (default the channel selection)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.addChannels channels:3:pos.Y"),
    script("operandi.passGroup.removeChannels", Render, "Remove channels from a pass group; their pass values go too.")
        .on_editor(
            "Remove channels from a pass group (all:true empties it), one undo step; their overrides are dropped and the base comes back.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("channels", "string", "The channels (default the channel selection)."),
                jopt("all", "boolean", "Remove every channel."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.removeChannels channels:3:pos.Y"),
    script("operandi.passGroup.addItems", Render, "Add items to a pass group (channels:visible also adds those channels of each).")
        .on_editor(
            "Add items to a pass group's item list, one undo step; ones already in it stay. channels: names channels of each item to add as well.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("items", "string", "Item ids or names, comma separated (default the selected items)."),
                jopt("channels", "string", "Channel names to add for each item too, e.g. visible,pos.X (default none)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.addItems items:Cube,Sphere channels:visible"),
    script("operandi.passGroup.removeItems", Render, "Remove items from a pass group (channels:true takes their channels out too).")
        .on_editor(
            "Remove items from a pass group's item list (all:true empties it), one undo step. channels:true also removes the group's channels of those items, as removeChannels does.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("items", "string", "Item ids or names (default the selected items)."),
                jopt("channels", "boolean", "Also remove the group's channels of these items."),
                jopt("all", "boolean", "Remove every item."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.removeItems items:Cube channels:true"),
    script("operandi.pass.create", Render, "Create a render pass in a pass group (activate:true makes it active).")
        .on_editor(
            "Create a pass that stores nothing yet (it shows the base), one undo step.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("name", "string", "Its name (default Pass)."),
                jopt("activate", "boolean", "Activate it too."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.create name:Red activate:true"),
    script("operandi.pass.duplicate", Render, "Duplicate a render pass with its values.")
        .on_editor(
            "Duplicate a pass after itself, one undo step.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.duplicate pass:Red"),
    script("operandi.pass.delete", Render, "Delete a render pass (deactivated first when active).")
        .on_editor(
            "Delete a pass, one undo step.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.delete pass:Red"),
    script("operandi.pass.rename", Render, "Rename a render pass.")
        .on_editor(
            "Rename a pass, one undo step; names are unique in their group.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
                jreq("name", "string", "New name."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.rename pass:Red name:Crimson"),
    script("operandi.pass.uniqueNames", Render, "Make pass names unique in a pass group (combinations go by name).")
        .on_editor(
            "Rename passes that share a name, one undo step.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.uniqueNames"),
    script("operandi.pass.move", Render, "Move a render pass in its group's order.")
        .on_editor(
            "Move a pass to to: (0 is first) or by: places, one undo step.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
                jopt("to", "integer", "New place, 0 = first."),
                jopt("by", "integer", "Places to move, negative = earlier."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.move pass:Red by:-1"),
    script("operandi.pass.sort", Render, "Sort a pass group's passes by name (numbers in order).")
        .on_editor(
            "Sort the passes A to Z, one undo step.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.sort"),
    script("operandi.pass.activate", Render, "Activate a render pass (pass:none deactivates the group).")
        .on_editor(
            "Activate a pass: its values go into the scene and edits to the group's channels go into it; one undo step.",
            &[
                jopt("pass", "string", "Pass id, name with group, or none."),
                jopt("group", "string", "Group (for a name, or none)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.activate pass:Red"),
    script("operandi.pass.setRender", Render, "Turn a render pass on or off for batch renders.")
        .on_editor(
            "Set whether batch renders include a pass (no value toggles), one undo step.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
                jopt("value", "boolean", "On or off."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.setRender pass:Red value:false"),
    script("operandi.pass.setValue", Render, "Store a channel value in a render pass (it needn't be active).")
        .on_editor(
            "Set what a pass stores for one of its group's channels, one undo step; an active pass's value reaches the scene, an inactive one's is only stored.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
                jreq("channel", "string", "item:name, layer:id:name or scene:name."),
                jreq("value", "string", "The value, as item.channel takes it."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.setValue pass:Red channel:layer:7:diffuse_color value:0.8,0.1,0.1"),
    script("operandi.pass.clearValue", Render, "Clear a render pass's value for a channel, so it inherits the base.")
        .on_editor(
            "Drop what a pass stores for a channel, one undo step.",
            &[
                jreq("pass", "string", "Pass id, or name with group."),
                jopt("group", "string", "Group for a pass name."),
                jreq("channel", "string", "item:name, layer:id:name or scene:name."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.clearValue pass:Red channel:3:visible"),
    script("operandi.pass.render", Render, "Batch render: one picture per pass whose Render is on (or the ticked combinations).")
        .on_editor(
            "Render passes one after another with Cycles, each to <name>_<pass>.<format>; the passes active before come back at the end. The app runs it; cancel:true stops after the current picture.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("passes", "string", "Pass ids or names (default every pass whose Render is on)."),
                jopt("all", "boolean", "Every pass of the group."),
                jopt("combinations", "boolean", "Render the ticked combinations instead."),
                jopt("folder", "string", "Folder (default the project's renders folder)."),
                jopt("name", "string", "File name before the pass (default Render)."),
                jopt("format", "string", "png or exr (default png)."),
                jopt("samples", "integer", "Samples per pixel."),
                jopt("width", "integer", "Picture width (with height)."),
                jopt("height", "integer", "Picture height (with width)."),
                jopt("camera", "integer", "Camera item id."),
                jopt("frames", "boolean", "Render every pass over the current frame range, <name>_<pass>_<frame>.<format> (default false: one picture at the current time)."),
                jopt("start", "number", "First frame (renders frames; default the current range's)."),
                jopt("end", "number", "Last frame (renders frames; default the current range's)."),
                jopt("cancel", "boolean", "Stop the running batch."),
            ],
            crate::render_passes::run,
        )
        .ui()
        .side_effect()
        .operandi()
        .example("operandi.pass.render group:Looks format:exr"),
    script("operandi.passCombo.categories", Render, "Pick the pass groups combinations choose from (all: every group that isn't an output).")
        .on_editor(
            "Set the combination categories, in order, one undo step.",
            &[
                jopt("groups", "string", "Group ids or names, comma separated, or all."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.categories groups:Body,Look,Light"),
    script("operandi.passCombo.add", Render, "Add a combination: one pass from each of several groups.")
        .on_editor(
            "Add one combination to the list, one undo step; one already in it isn't added twice.",
            &[
                jreq("passes", "string", "Pass ids or names, comma separated, one per group."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.add passes:Red,Studio"),
    script("operandi.passCombo.addCross", Render, "Add every combination of the categories' passes (the cross product).")
        .on_editor(
            "Add the cross product of the category groups' passes to the list, one undo step.",
            &[
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.addCross"),
    script("operandi.passCombo.remove", Render, "Remove a combination from the list (all:true empties it).")
        .on_editor(
            "Remove combinations, one undo step.",
            &[
                jopt("index", "integer", "Its place in the list, from 0."),
                jopt("all", "boolean", "Remove every combination."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.remove index:0"),
    script("operandi.passCombo.setRender", Render, "Tick or untick a combination for rendering.")
        .on_editor(
            "Set whether a batch render includes a combination (no value toggles; all:true sets every one), one undo step.",
            &[
                jopt("index", "integer", "Its place in the list, from 0."),
                jopt("all", "boolean", "Every combination."),
                jopt("value", "boolean", "On or off."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.setRender index:2 value:false"),
    script("operandi.passCombo.toGroup", Render, "Write the ticked combinations as passes of an output pass group.")
        .on_editor(
            "Make one pass per ticked combination in a pass group (made when missing, kept out of the categories); each holds what its chosen passes hold, else the base. Passes of the same name are replaced. One undo step.",
            &[
                jopt("name", "string", "The group (default Combinations)."),
                jopt("all", "boolean", "Every combination, ticked or not."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passCombo.toGroup name:Variants"),
    script("operandi.pass.record", Render, "Rec: every channel you change joins the pass group (enable:false stops).")
        .on_editor(
            "Start or stop recording channels into a pass group: while on, every item or layer channel an undo step changes becomes a member (with a pass active, its old value stays the base and the new one goes into the pass). Session state, not saved, not an undo step.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jopt("enable", "boolean", "On or off (default toggles)."),
            ],
            crate::render_passes::run,
        )
        .ui()
        .operandi()
        .example("operandi.pass.record enable:true"),
    script("operandi.pass.fromItems", Render, "Passes From Selected Items: one pass per item, showing it and hiding the others.")
        .on_editor(
            "Make one pass per item, named after it, in which that item shows and the other given items are hidden; existing passes of the group hide them too, and a pass with an item's name is reused. One undo step.",
            &[
                jopt("group", "string", "Group name or id (default the current group; a new name makes one)."),
                jopt("items", "string", "Item ids, comma separated (default the selected items)."),
                jopt("shown", "string", "The pass's own item: default or on."),
                jopt("hidden", "string", "The other items: allOff (with children) or off."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.fromItems group:Products hidden:off"),
    script("operandi.pass.snapshot", Render, "Snapshot: freeze the current values into a new pass.")
        .on_editor(
            "Make a pass holding the current values of the selected channels and the selected items' transforms (or channels:), in a group (default Snapshots, made when missing). One undo step.",
            &[
                jopt("group", "string", "Group name (default Snapshots)."),
                jopt("name", "string", "Pass name (default Snapshot)."),
                jopt("channels", "string", "The channels (default the channel and item selection)."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.pass.snapshot name:Pose"),
    script("operandi.passGroup.exportCsv", Render, "Export a pass group as CSV (one row per channel, one column per pass).")
        .on_editor(
            "Write the group's stored values as CSV; an empty cell means the pass inherits the base.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jreq("path", "string", "The .csv file."),
                jopt("semicolon", "boolean", "Separate fields with ; and write numbers with a decimal comma, for a spreadsheet set to German or another comma-decimal language."),
            ],
            crate::render_passes::run,
        )
        .ui()
        .operandi()
        .example("operandi.passGroup.exportCsv path:/tmp/looks.csv"),
    script("operandi.passGroup.importCsv", Render, "Import pass values from CSV as a patch (empty or ~ leaves a value, ! clears it).")
        .on_editor(
            "Read a CSV written by Export CSV (or a spreadsheet) back into the group, one undo step; dryRun:true only reports what would change, create:true makes missing passes. Commas or semicolons (with decimal commas) both work; a channel whose item id is not in this scene is found by the item's name.",
            &[
                jopt("group", "string", "Group id or name (default the current group)."),
                jreq("path", "string", "The .csv file."),
                jopt("create", "boolean", "Make passes the file names but the group lacks."),
                jopt("dryRun", "boolean", "Only report the changes."),
            ],
            crate::render_passes::run,
        )
        .undo()
        .operandi()
        .example("operandi.passGroup.importCsv path:/tmp/looks.csv dryRun:true"),
];
