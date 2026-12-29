//! `operandi.onionSkin.*`: see-through copies of an actor at other times.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.onionSkin.add", Items, "Give an actor onion skinning (OS-01): see-through copies at earlier and later times.")
        .on_editor(
            "Add onion skinning to an actor at the starting values, one undo step. The copies show while one of its actions is active, and not while playing.",
            &[
                jopt("actor", "integer", "Actor id (default the current one)."),
            ],
            crate::anim::actors::onion_commands::run_onion,
        )
        .undo()
        .operandi()
        .example("operandi.onionSkin.add"),
    script("operandi.onionSkin.remove", Items, "Take an actor's onion skinning away (OS-13).")
        .on_editor(
            "Remove onion skinning and its settings from an actor, one undo step.",
            &[
                jopt("actor", "integer", "Actor id (default the current one)."),
            ],
            crate::anim::actors::onion_commands::run_onion,
        )
        .undo()
        .operandi()
        .example("operandi.onionSkin.remove"),
    script("operandi.onionSkin.set", Items, "Change an actor's onion skinning (OS-01..12).")
        .on_editor(
            "Change the settings given, together one undo step; the others stay.",
            &[
                jopt("actor", "integer", "Actor id (default the current one)."),
                jopt("on", "boolean", "Show the copies."),
                jopt("mode", "string", "frames | keys | markers: Copies every frameStep frames, at the active action's keys, or at the actor's and action's markers."),
                jopt("before", "integer", "Copies at earlier times, 0 to 5."),
                jopt("after", "integer", "Copies at later times, 0 to 5."),
                jopt("frameStep", "integer", "Frames between copies in frames mode, at least 1."),
                jopt("colorBefore", "string", "Color of the earlier copies as r,g,b, each 0 to 1."),
                jopt("colorAfter", "string", "Color of the later copies as r,g,b, each 0 to 1."),
                jopt("alpha", "number", "How solid the nearest copies are, 0 to 1; never drawn under 0.1."),
                jopt("alphaStep", "number", "What each further copy loses of it, 0 to 1."),
                jopt("greyStep", "number", "How far each further copy goes towards grey, 0 to 1."),
                jopt("meshes", "string", "none | selected | all: Which of the actor's meshes get copies."),
                jopt("locators", "string", "none | selected | all: Which of its other items get copies."),
                jopt("lazy", "boolean", "Redraw the copies when an edit is finished, not during it."),
            ],
            crate::anim::actors::onion_commands::run_onion,
        )
        .undo()
        .operandi()
        .example("operandi.onionSkin.set mode:keys before:2 after:2"),
    script("operandi.onionSkin.show", Items, "Choose whose onion skins show, and in which 3D views, in every scene (OS-11).")
        .on_editor(
            "Change the app-wide onion skin choices (a preference, not saved in the scene and not undoable).",
            &[
                jopt("actors", "string", "off | active | all: None, the current actor's, or every actor's."),
                jopt("everyView", "boolean", "In every 3D view, not just the active one."),
            ],
            crate::anim::actors::onion_commands::run_onion,
        )
        .ui()
        .operandi()
        .example("operandi.onionSkin.show actors:all everyView:true"),
    script("operandi.onionSkin.addMarker", Items, "Put a time marker on an actor or its active action (OS-08), for the Time Markers onion skin mode.")
        .on_editor(
            "Add a marker at the current time to the actor or its active action, one undo step. It goes when they are deleted.",
            &[
                jopt("actor", "integer", "Actor id (default the current one)."),
                jopt("to", "string", "actor | action: Whose marker it is (default actor)."),
            ],
            crate::anim::actors::onion_commands::run_onion,
        )
        .undo()
        .operandi()
        .example("operandi.onionSkin.addMarker to:action"),
];
