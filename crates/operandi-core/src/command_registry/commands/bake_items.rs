//! Bake item commands (render/bake_items/commands.rs; one section of `COMMANDS`).
use super::*;

/// One bake item, for the commands that change one.
const ITEM: JsonArg = jopt(
    "item",
    "string",
    "Bake item id or name (default the only one).",
);

const NAME: JsonArg = jopt("name", "string", "Its name (default Bake Item).");
const KIND: JsonArg = jopt(
    "kind",
    "string",
    "outputs (default: render outputs into pictures) or textures (into the images of Image Map textures; it has no uvMap, outputs, size, file or UDIM settings).",
);
const UV_MAP: JsonArg = jopt("uvMap", "string", "The UV map baked into.");
const CAGE: JsonArg = jopt(
    "cage",
    "string",
    "A morph map of the targets that says how far to look for sources, instead of distance.",
);
const DISTANCE: JsonArg = jopt(
    "distance",
    "number",
    "How far to look for sources on both sides, in metres (default 0).",
);
const FROM_SOURCE: JsonArg = jopt(
    "fromSource",
    "boolean",
    "Bake the sources' look instead of the targets' own (default false).",
);
const HIDDEN_TARGETS: JsonArg = jopt(
    "hiddenTargets",
    "boolean",
    "Bake hidden targets too (default false).",
);
const HIDDEN_SOURCES: JsonArg = jopt(
    "hiddenSources",
    "boolean",
    "Bake from hidden sources too (default false).",
);
const HIDDEN_OUTPUTS: JsonArg = jopt(
    "hiddenOutputs",
    "boolean",
    "Bake listed render outputs that are switched off too (default false).",
);
const TANGENT_NORMAL: JsonArg = jopt(
    "tangentNormal",
    "boolean",
    "Bake a tangent space normal map too, green up (default false). With an empty outputs list it is the only picture.",
);
const SAVE: JsonArg = jopt(
    "save",
    "boolean",
    "Write files (default false: the pictures only go to the Render window).",
);
const WIDTH: JsonArg = jopt("width", "integer", "Picture width, 1-16384 (default 1024).");
const HEIGHT: JsonArg = jopt(
    "height",
    "integer",
    "Picture height, 1-16384 (default 1024).",
);
const PATTERN: JsonArg = jopt(
    "pattern",
    "string",
    "File name without its extension; <output>, <FFFF> (frame), <pass> and [parts left out when they don't apply].",
);
const FOLDER: JsonArg = jopt("folder", "string", "The folder files go to.");
const FORMAT: JsonArg = jopt(
    "format",
    "string",
    "PNG (8-bit), PNG (16-bit), JPEG, TIFF (8-bit), TIFF (16-bit), OpenEXR (float), OpenEXR Multilayer, Radiance HDR, Targa or BMP (default PNG (8-bit)).",
);
const UDIM: JsonArg = jopt(
    "udim",
    "boolean",
    "One set of pictures per UDIM tile (default false).",
);
const UDIM_START: JsonArg = jopt("udimStart", "integer", "First UDIM tile (default 1001).");
const UDIM_END: JsonArg = jopt("udimEnd", "integer", "Last UDIM tile (default 1001).");

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.bake.item.add", Render, "Add a bake item: a bake of render outputs into pictures, or into textures of the Shader Tree, with settings the scene keeps.")
        .on_editor(
            "Add a bake item, one undo step. Its lists start empty: every mesh with the UV map is a target and every enabled render output is baked (none of them with tangentNormal:true).",
            &[
                KIND, NAME, UV_MAP, CAGE, DISTANCE, FROM_SOURCE, HIDDEN_TARGETS, HIDDEN_SOURCES,
                HIDDEN_OUTPUTS, TANGENT_NORMAL, SAVE, WIDTH, HEIGHT, PATTERN, FOLDER, FORMAT,
                UDIM, UDIM_START, UDIM_END,
            ],
            crate::bake_items::commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.bake.item.add uvMap:Texture width:2048 height:2048"),
    script("operandi.bake.item.delete", Render, "Delete bake items.")
        .on_editor(
            "Delete bake items, one undo step.",
            &[jreq("items", "string", "Bake item ids or names, comma separated.")],
            crate::bake_items::commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.bake.item.delete items:{Bake Item}"),
    script("operandi.bake.item.set", Render, "Change a bake item's settings.")
        .on_editor(
            "Change the given settings of a bake item, one undo step; the others stay.",
            &[
                ITEM, NAME, UV_MAP, CAGE, DISTANCE, FROM_SOURCE, HIDDEN_TARGETS, HIDDEN_SOURCES,
                HIDDEN_OUTPUTS, TANGENT_NORMAL, SAVE, WIDTH, HEIGHT, PATTERN, FOLDER, FORMAT,
                UDIM, UDIM_START, UDIM_END,
            ],
            crate::bake_items::commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.bake.item.set fromSource:true distance:0.05"),
    script("operandi.bake.item.link", Render, "Add meshes, render outputs or textures to a bake item's lists, replace a list, or take them out.")
        .on_editor(
            "Change one of a bake item's lists, one undo step.",
            &[
                ITEM,
                jreq("list", "string", "targets (meshes baked into), sources (meshes whose look is baked), outputs, or for a texture bake item textures (Image Map layers with the Effect Normal, Object Normal or Displacement)."),
                jopt("mode", "string", "add (default), set or remove."),
                jopt("from", "string", "Which meshes: selected (default), active or inactive."),
                jopt("ids", "string", "These meshes, render outputs or textures instead, ids or names, comma separated."),
            ],
            crate::bake_items::commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.bake.item.link list:targets mode:set from:selected"),
    script("operandi.bake.item.query", Render, "Reads the bake items with their settings, lists and what is wrong with them, as JSON.")
        .on_editor(
            "Read every bake item as JSON: id, name, kind, settings, targets, sources, outputs, textures, and problems (stops: the bake wouldn't start).",
            &[],
            crate::bake_items::commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.bake.item.query"),
    script("operandi.bake.item.bake", Render, "Bake bake items with Cycles: all of them, or the ones named.")
        .on_editor(
            "Bake with Cycles, one bake item after another. The app runs it; an item with a problem that stops it is skipped and reported. cancel:true stops.",
            &[
                jopt("items", "string", "Bake item ids or names, comma separated, baked in this order (default all)."),
                jopt("index", "integer", "The bake item at this place instead, counted from 0."),
                jopt("createFolder", "boolean", "Make the folders the items save in when they aren't there (default false: such an item is skipped)."),
                jopt("cancel", "boolean", "Stop the running bake."),
            ],
            crate::bake_items::commands::run,
        )
        .ui()
        .side_effect()
        .operandi()
        .example("operandi.bake.item.bake"),
];
