//! Stitch Mesh commands (STM-13), one section of `COMMANDS`.
use super::*;
use crate::duplication::stitch_item::run;

const ITEM: JsonArg = jopt(
    "item",
    "integer",
    "The Stitch Generator's item id, or its Instancer's (default the active item).",
);
const ONE: &[JsonArg] = &[ITEM];

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.stitch.shape", Items, "Gives a Stitch Generator one of the built-in stitch shapes.")
        .on_editor(
            "Adds the shape as a hidden mesh under the Stitch Generator and lays copies of it; the mesh can be edited like any other.",
            &[ITEM, jreq("shape", "string", "thread, twisted or flat.")],
            run,
        )
        .operandi()
        .undo()
        .example("operandi.stitch.shape shape:twisted"),
    script("operandi.stitch.setup", Items, "Stitch Mesh Setup: asks for the stitch and where its curves come from, then runs stitchPtGen.addNew.")
        .operandi()
        .ui(),
    script("stitchPtGen.addBBall", Items, "Baseball stitches: a line on each side of the curve, leaning towards each other.")
        .on_editor("Turns Baseball on; refused with Double, Cross or V.", ONE, run)
        .undo()
        .example("stitchPtGen.addBBall"),
    script("stitchPtGen.addCross", Items, "Cross stitches: two sets on the same places, turned either way.")
        .on_editor("Turns Cross on; refused with V or Baseball.", ONE, run)
        .undo()
        .example("stitchPtGen.addCross"),
    script("stitchPtGen.addDouble", Items, "Double stitches: a line on each side of the curve.")
        .on_editor("Turns Double on; refused with Baseball.", ONE, run)
        .undo()
        .example("stitchPtGen.addDouble"),
    script("stitchPtGen.addEyes", Items, "Stitch Holes: a small soft dot pressed into the surface at both ends of every stitch.")
        .on_editor(
            "Adds a Stitch Holes texture layer above the Base Material; its Opacity, Effect and Hole Size are the layer's. Refused when the stitches have holes already.",
            ONE,
            run,
        )
        .undo()
        .example("stitchPtGen.addEyes"),
    script("stitchPtGen.addNew", Items, "Stitch Mesh: lays copies of a small stitch along curves or selected edges, resting on another mesh.")
        .on_editor(
            "Makes a Stitch Generator with an Instancer under it, selected, in one undo step. What isn't given comes from the selection: in Edge mode the selected edges on the active mesh, otherwise a mesh of curves, then the alignment mesh, then the stitch mesh in the order picked. With no stitch mesh, a built-in shape is added. Says what is missing.",
            &[
                jopt("along", "string", "curves; edges (the selected edges, followed live); unlinked (one smooth curve made from them); or new (an empty mesh, selected, to draw curves in)."),
                jopt("source", "integer", "The mesh with the curves."),
                jopt("surface", "integer", "The alignment mesh the stitches rest on."),
                jopt("stitch", "integer", "The stitch mesh."),
                jopt("shape", "string", "A built-in stitch instead: thread, twisted or flat."),
                jopt("name", "string", "The new item's name (default the alignment mesh's name with _StitchItem)."),
            ],
            run,
        )
        .undo()
        .example("stitchPtGen.addNew shape:thread"),
    script("stitchPtGen.addV", Items, "V stitches: two sets turned either way, the second half a step on.")
        .on_editor("Turns V on; refused with Cross or Baseball.", ONE, run)
        .undo()
        .example("stitchPtGen.addV"),
    script("stitchPtGen.freeze", Items, "Freeze Stitches: makes one mesh of the stitches and hides the live ones.")
        .on_editor(
            "One new mesh with every stitch where it shows, its materials kept; the Stitch Generator and its Instancer are hidden, not removed. One undo step.",
            &[ITEM, jopt("name", "string", "The mesh's name (default Stitches_ and the alignment mesh's name).")],
            run,
        )
        .undo()
        .example("stitchPtGen.freeze"),
    script("stitchPtGen.remBBall", Items, "Turns Baseball stitches off.")
        .on_editor("The stitches go back to one straight line.", ONE, run)
        .undo()
        .example("stitchPtGen.remBBall"),
    script("stitchPtGen.remCross", Items, "Turns Cross stitches off.")
        .on_editor("The stitches turn back to straight.", ONE, run)
        .undo()
        .example("stitchPtGen.remCross"),
    script("stitchPtGen.remDouble", Items, "Turns Double stitches off.")
        .on_editor("The stitches go back onto the curve.", ONE, run)
        .undo()
        .example("stitchPtGen.remDouble"),
    script("stitchPtGen.remEyes", Items, "Takes the Stitch Holes off again.")
        .on_editor("Removes the stitches' Stitch Holes layers.", ONE, run)
        .undo()
        .example("stitchPtGen.remEyes"),
    script("stitchPtGen.remV", Items, "Turns V stitches off.")
        .on_editor("The stitches turn back to straight.", ONE, run)
        .undo()
        .example("stitchPtGen.remV"),
];
