//! Actors and actions (anim/actors): versions of a character's animation.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.actor.new", Items, "New Actor (AA-01): items or channels that are animated together.")
        .on_editor(
            "Make an actor from the selected items or channels, or an empty one, one undo step; it becomes the current actor and has no actions yet.",
            &[
                jopt("name", "string", "Its name (default Actor)."),
                jopt("from", "string", "items or channels, or empty for none (default items, or channels when channels: is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.new name:Hero items:3,4"),
    script("operandi.actor.current", Items, "Make an actor the current one (AA-05), or none.")
        .on_editor(
            "Pick the actor the panel shows and edits go to, one undo step. What plays doesn't change.",
            &[
                jreq("actor", "string", "Actor id, or none."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.current actor:7"),
    script("operandi.actor.rename", Items, "Rename an actor.")
        .on_editor(
            "Rename an actor, one undo step; a name in use gets (2).",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
                jreq("name", "string", "New name."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.rename name:Hero"),
    script("operandi.actor.delete", Items, "Delete an actor and its actions (AA-07); its items stay.")
        .on_editor(
            "Delete an actor with all its actions, one undo step. Its items stay and go back to their scene or setup values.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.delete actor:7"),
    script("operandi.actor.add", Items, "Add items or channels to an actor (AA-03).")
        .on_editor(
            "Add the selected (or given) items or channels to an actor, one undo step.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
                jopt("from", "string", "items or channels (default items, or channels when channels: is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.add items:5"),
    script("operandi.actor.remove", Items, "Remove items or channels from an actor (AA-06), with their animation in its actions.")
        .on_editor(
            "Take items or channels out of an actor, one undo step. Their values in every action of the actor are deleted; adding them back doesn't bring them back.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
                jopt("from", "string", "items or channels (default items, or channels when channels: is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.remove items:5"),
    script("operandi.actor.key", Items, "Key Actor (AA-11): a key on every channel of the actor that has keys.")
        .on_editor(
            "Key every already animated channel of an actor's items at the key time, whatever is selected, one undo step. Channels with no keys stay unkeyed.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.key"),
    script("operandi.actor.selectItems", Items, "Select an actor's items (AA-03).")
        .on_editor(
            "Select every item of an actor.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .undo()
        .operandi()
        .example("operandi.actor.selectItems"),
    script("operandi.actor.selectChannels", Items, "Select an actor's animated channels (AA-03).")
        .on_editor(
            "Select every channel of an actor that has keys now. Not an undo step.",
            &[
                jopt("actor", "integer", "Actor id (default the current actor)."),
            ],
            crate::anim::actors::commands::run_actor,
        )
        .ui()
        .operandi()
        .example("operandi.actor.selectChannels"),
    script("operandi.actor.query", Items, "Every actor with its actions and poses, as JSON.")
        .on_editor(
            "Answers with every actor, its items, channels and actions, the active action of each and the channels it holds, and its poses, as JSON. Changes nothing.",
            &[],
            crate::anim::actors::commands::run_actor,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.actor.query"),
    script("operandi.action.query", Items, "An action's keys and values, whether it plays or not, as JSON.")
        .on_editor(
            "Answers with one action's channels, each with its keys (frame, value, slopes) and its values at frames, as the action plays them, without making it active. action:none answers the actor's animation outside every action. With action layers the values are what all of them play and the keys are the active layer's, as in operandi.anim.query; layer:none answers the action without its layers and layer:<id> what one layer holds. A row's from says where it comes from: action, layer, scene (outside every action), setup or none; value is what a channel with no keys holds. Without channels or item it lists what the action holds; a channel named in channels is always listed. Changes nothing.",
            &[
                jopt("action", "string", "Action id, or none (default the current actor's active action)."),
                jopt("actor", "integer", "With action:none: the actor (default the current one)."),
                jopt("channels", "string", "item:name,... of the actor (default every channel the action holds)."),
                jopt("layer", "string", "Layer id, or none for the action without its layers (default what plays)."),
                jopt("item", "integer", "Only the channels of this item."),
                jopt("frames", "string", "Frames to evaluate each channel at, 0,12,24."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.action.query action:9 frames:0,12,24"),
    script("operandi.action.new", Items, "New Action (AA-20): another version of the current actor's animation.")
        .on_editor(
            "Make an action of the current actor and make it active, one undo step. With transfer:true the scene-level keys of the actor move into it; otherwise it starts empty and they show through.",
            &[
                jopt("name", "string", "Its name (default Action)."),
                jopt("transfer", "boolean", "Move the scene-level keys into it (default false)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.new name:Walk transfer:true"),
    script("operandi.action.activate", Items, "Make an action the active one of its actor (AA-26), or none.")
        .on_editor(
            "Switch the action an actor plays, one undo step. none shows the scene-level animation; edits then show in every action with no value of its own (AA-25).",
            &[
                jreq("action", "string", "Action id, or none."),
                jopt("actor", "integer", "With action:none: the actor (default the current one)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.activate action:9"),
    script("operandi.action.rename", Items, "Rename an action.")
        .on_editor(
            "Rename an action, one undo step; a name in use gets (2).",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jreq("name", "string", "New name."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.rename name:Run"),
    script("operandi.action.duplicate", Items, "Duplicate an action (AA-29); the copy is independent.")
        .on_editor(
            "Copy an action with its interpolation, one undo step; a name in use gets (2).",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jopt("name", "string", "The copy's name (default the action's own)."),
                jopt("activate", "boolean", "Make the copy active (default false)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.duplicate name:Run activate:true"),
    script("operandi.action.import", Items, "Import an action from another actor (AA-32), matched by place in the hierarchy.")
        .on_editor(
            "Make a new action from another actor's action, one undo step; it becomes the active one. Items are matched by their place in the two parent-child trees, which must have the same shape; names don't matter. Only the actor's own items get values.",
            &[
                jreq("from", "integer", "The other actor's action id."),
                jopt("actor", "integer", "Actor id to import into (default the current actor)."),
                jopt("name", "string", "The new action's name (default the source's)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.import from:9 name:Walk"),
    script("operandi.action.clear", Items, "Clear an action (AA-29): its keys and values go, the empty action stays.")
        .on_editor(
            "Remove every key and value of an action, one undo step.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.clear"),
    script("operandi.action.delete", Items, "Delete an action; its actor then has no active one (AA-29).")
        .on_editor(
            "Delete an action, one undo step.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.delete action:9"),
    script("operandi.action.interpolation", Items, "Play a whole action as Curve, Linear or Stepped (AA-29).")
        .on_editor(
            "Set how an action plays between its keys, one undo step. The keys keep their own slopes, so curve brings the original back.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jreq("type", "string", "curve, linear or stepped."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.interpolation type:stepped"),
    script("operandi.action.offset", Items, "Move every key of an action in time (AA-31).")
        .on_editor(
            "Move all keys of an action by a number of frames, one undo step.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jreq("frames", "number", "Frames to move by; negative is earlier."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.offset frames:12"),
    script("operandi.action.move", Items, "Move an action up or down its actor's list (DA-05).")
        .on_editor(
            "Change the place of an action in the list, one undo step. Where two driven actions overlap, the higher one plays.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jreq("by", "number", "Places to move down; negative moves up."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .undo()
        .operandi()
        .example("operandi.action.move by:-1"),
    script("operandi.action.autoFit", Items, "Auto Fit (AA-30): an action made active sets the current range to its keys.")
        .on_editor(
            "Turn Auto Fit on or off, for every actor and scene (a preference, not saved in the scene). While on, making an action active sets the current time range to its first and last key.",
            &[
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::commands::run_action,
        )
        .ui()
        .operandi()
        .example("operandi.action.autoFit on:true"),
    script("operandi.actorPose.store", Items, "Store Pose (PO-01): the current actor's values now, to key anywhere later.")
        .on_editor(
            "Store the values showing at the current time as a pose of the current actor, one undo step; it becomes the active pose and nothing moves. A pose that would be empty is refused.",
            &[
                jopt("name", "string", "Its name (default Pose)."),
                jopt("from", "string", "actor for all of it, or items (default actor, or items when items: is given)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "edited (not at the setup value), animated (with keys) or all (default edited)."),
                jopt("transformsOnly", "boolean", "Only position, rotation and scale (default false)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.store name:Wave channels:all"),
    script("operandi.actorPose.activate", Items, "Make a pose the active one of its actor, or none.")
        .on_editor(
            "Pick the pose Set applies, one undo step. Nothing moves.",
            &[
                jreq("pose", "string", "Pose id, or none."),
                jopt("actor", "integer", "With pose:none: the actor (default the current one)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.activate pose:9"),
    script("operandi.actorPose.set", Items, "Set Pose (PO-04): key the pose at the current time.")
        .on_editor(
            "Put a key at the key time on every channel the pose holds, in the actor's active action or at scene level, one undo step. Other channels are left alone.",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.set"),
    script("operandi.actorPose.update", Items, "Update Pose (PO-06): the pose takes the values showing now.")
        .on_editor(
            "Read the values of the channels the pose already holds again, one undo step.",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.update"),
    script("operandi.actorPose.add", Items, "Add items to a pose (PO-06).")
        .on_editor(
            "Add the values the selected (or given) items of the actor show now to a pose, one undo step.",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
                jopt("from", "string", "items, or actor for all of it (default items)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
                jopt("channels", "string", "edited (not at the setup value), animated (with keys) or all (default edited)."),
                jopt("transformsOnly", "boolean", "Only position, rotation and scale (default false)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.add items:5 channels:all"),
    script("operandi.actorPose.remove", Items, "Take items out of a pose (PO-06).")
        .on_editor(
            "Take the selected (or given) items' values out of a pose, one undo step.",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.remove items:5"),
    script("operandi.actorPose.rename", Items, "Rename a pose.")
        .on_editor(
            "Rename a pose, one undo step; a name in use gets (2).",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
                jreq("name", "string", "New name."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.rename name:Wave"),
    script("operandi.actorPose.duplicate", Items, "Duplicate a pose (PO-07); the copy becomes the active one.")
        .on_editor(
            "Copy a pose, one undo step; a name in use gets (2).",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
                jopt("name", "string", "The copy's name (default the pose's own)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.duplicate name:Point"),
    script("operandi.actorPose.delete", Items, "Delete a pose; its actor then has no active one (PO-07).")
        .on_editor(
            "Delete a pose, one undo step.",
            &[
                jopt("pose", "integer", "Pose id (default the current actor's active pose)."),
            ],
            crate::anim::actors::commands::run_pose,
        )
        .undo()
        .operandi()
        .example("operandi.actorPose.delete pose:9"),
];
