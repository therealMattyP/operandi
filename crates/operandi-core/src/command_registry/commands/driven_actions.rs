//! `operandi.drivenAction.*`: actions played by percentage channels.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.drivenAction.set", Items, "Set Driven Action (DA-01): a percentage channel plays the action.")
        .on_editor(
            "Give an action a channel named Driver that plays it, one undo step: 0 is its first key and 1 its last. Nothing changes until the driver has two keys. Refused on an action that is driven already.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.set"),
    script("operandi.drivenAction.remove", Items, "Remove Driven Action (DA-06): its drivers go, and it plays as an ordinary action.")
        .on_editor(
            "Delete every driver of an action with its keys, one undo step.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.remove"),
    script("operandi.drivenAction.keyForward", Items, "Key Forward (DA-02): play a driven action once from the current time on.")
        .on_editor(
            "Key a driver from 0 at the current time to 1 after the length of the action, one undo step. A driver without keys is used; else a new one is added, so the action plays again.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.keyForward"),
    script("operandi.drivenAction.keyReverse", Items, "Key Reverse (DA-02): play a driven action once backwards from the current time on.")
        .on_editor(
            "Like keyForward, from 1 to 0.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.keyReverse"),
    script("operandi.drivenAction.enable", Items, "Turn the driving of one action on or off (DA-06); its keys stay.")
        .on_editor(
            "Let the drivers of an action play it or not, one undo step.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
                jopt("on", "boolean", "On or off (default the other)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.enable on:false"),
    script("operandi.drivenAction.disableAll", Items, "Turn every driven action of an actor off or back on (DA-06).")
        .on_editor(
            "With on:true no driven action of the actor plays, and its active action does, one undo step. Each action keeps its own enable switch.",
            &[
                jopt("actor", "integer", "Actor id (default the current one)."),
                jopt("on", "boolean", "True turns them off (default the other)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .undo()
        .operandi()
        .example("operandi.drivenAction.disableAll on:true"),
    script("operandi.drivenAction.selectDrivers", Items, "Select the driver channels of a driven action.")
        .on_editor(
            "Select the drivers, so that the timeline and the Graph Editor show them.",
            &[
                jopt("action", "integer", "Action id (default the current actor's active action)."),
            ],
            crate::anim::actors::driven_commands::run_driven,
        )
        .ui()
        .operandi()
        .example("operandi.drivenAction.selectDrivers"),
];
