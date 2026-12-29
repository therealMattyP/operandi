//! Action layers (anim/actors/layers.rs): changes laid over an action.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.actionLayer.new", Items, "New Layer (AL-01): changes laid over the active action.")
        .on_editor(
            "Add a layer to the active action, right above the active layer, and make it active, one undo step. An additive layer adds to what is below it; an override layer replaces it, for every channel of the actor until it has a mask.",
            &[
                jopt("type", "string", "additive or override (default additive)."),
                jopt("name", "string", "Its name (default Additive or Override)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.new type:additive name:Limp"),
    script("operandi.actionLayer.activate", Items, "Make a layer the active one (AL-07): edits go to it.")
        .on_editor(
            "Pick the layer that edits go to and that the timeline shows, one undo step.",
            &[
                jreq("layer", "integer", "Layer id."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.activate layer:12"),
    script("operandi.actionLayer.rename", Items, "Rename a layer.")
        .on_editor(
            "Rename a layer, one undo step; a name in use gets (2).",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jreq("name", "string", "New name."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.rename name:Limp"),
    script("operandi.actionLayer.duplicate", Items, "Duplicate a layer (AL-10) and mute the original.")
        .on_editor(
            "Copy a layer to right above it, one undo step. The copy becomes active and the original is muted, so nothing moves.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.duplicate"),
    script("operandi.actionLayer.delete", Items, "Delete a layer (AL-10).")
        .on_editor(
            "Delete a layer with its keys, one undo step. When it was the active one, the lowest layer left becomes active.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.delete layer:12"),
    script("operandi.actionLayer.mute", Items, "Mute a layer (AL-09): it stops playing.")
        .on_editor(
            "Turn a layer's Mute on or off, one undo step. A muted layer plays nothing and takes no edits.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.mute on:true"),
    script("operandi.actionLayer.lock", Items, "Lock a layer (AL-09): it plays but takes no edits.")
        .on_editor(
            "Turn a layer's Lock on or off, one undo step.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.lock on:true"),
    script("operandi.actionLayer.solo", Items, "Solo a layer (AL-09): only it plays over the action.")
        .on_editor(
            "Turn a layer's Solo on or off, one undo step. One layer can be soloed at a time; a muted layer stays silent.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.solo on:true"),
    script("operandi.actionLayer.enable", Items, "Layers Enabled (AL-07): play and edit an action with or without its layers.")
        .on_editor(
            "Turn all layers of an action on or off, one undo step. While they are off, edits go into the action itself.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.enable on:false"),
    script("operandi.actionLayer.mask", Items, "Mask items or channels in an override layer (AL-05).")
        .on_editor(
            "Limit an override layer to the selected (or given) items or channels, one undo step; more can be added later. The rest shows what is below and takes no edits in the layer.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("from", "string", "items or channels (default items, or channels when channels: is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
                jopt("edited", "string", "For the first mask: keep edits outside it by masking them too, or clear them (default keep)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.mask items:5"),
    script("operandi.actionLayer.clearMask", Items, "Clear Mask (AL-05): the layer replaces every channel again.")
        .on_editor(
            "Remove an override layer's mask, one undo step.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.clearMask"),
    script("operandi.actionLayer.clear", Items, "Clear a layer's keys and values (AL-11).")
        .on_editor(
            "Remove everything a layer holds, or only what it holds for some items or channels, one undo step.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("from", "string", "all, items or channels (default all, or items or channels when one is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.clear from:items"),
    script("operandi.actionLayer.selectEdited", Items, "Select what a layer changes (AL-11).")
        .on_editor(
            "Select the items, or the channels, a layer holds values for.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("as", "string", "items or channels (default items)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.selectEdited as:channels"),
    script("operandi.actionLayer.selectMasked", Items, "Select what a layer's mask holds (AL-11).")
        .on_editor(
            "Select the items, or the animated channels, in an override layer's mask.",
            &[
                jopt("layer", "integer", "Layer id (default the active action's active layer)."),
                jopt("as", "string", "items or channels (default items)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.selectMasked"),
    script("operandi.actionLayer.bake", Items, "Bake Layers (AL-12): what plays goes into the action itself.")
        .on_editor(
            "Write what the active action and its layers play into the action for the selected (or given) items, a key on every frame of the scene range, and take those items out of the layers, one undo step. Channels that don't move stay without keys.",
            &[
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
            ],
            crate::anim::actors::layer_commands::run_layer,
        )
        .undo()
        .operandi()
        .example("operandi.actionLayer.bake"),
];
