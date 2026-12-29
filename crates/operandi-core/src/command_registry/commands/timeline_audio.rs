//! The timeline's sound (one section of `COMMANDS`, in table order;
//! `anim/timeline_audio.rs`). Operandi's own names: the reference name map
//! has none for these.
use super::*;
use crate::anim::timeline_audio::{LOAD, QUERY, REMOVE, SETTINGS, run};

pub(super) const COMMANDS: &[Entry] = &[
    script(LOAD, Files, "Puts a WAV file on the timeline, in place of the sound there (TA-02). The scene links to the file; without a filename the app opens a file panel.")
        .on_editor(
            "Put a WAV on the timeline, in place of the one there, one undo step. The scene links to the file and doesn't contain it. Start Time, Scrub and Mute stay as they are. A file that isn't a WAV, or is damaged, is refused.",
            &[jopt("filename", "string", "The WAV file. Omit in the app to choose one.")],
            run,
        )
        .args(&[opt("filename", ArgType::Path, N, None)])
        .undo()
        .operandi()
        .example("operandi.audio.load filename:voice.wav"),
    script(QUERY, Items, "Reads the timeline's sound as JSON: the file, whether it is missing, Start Time, Scrub and Mute (UIC-163).")
        .on_editor(
            "Read the timeline's sound as JSON: file (null without one), missing, start in frames, startTime in seconds, scrub and mute.",
            &[],
            run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.audio.query"),
    script(REMOVE, Items, "Takes the sound off the timeline. The WAV file itself is left alone.")
        .on_editor(
            "Take the sound off the timeline, one undo step. The file on disk, Start Time, Scrub and Mute stay.",
            &[],
            run,
        )
        .undo()
        .operandi()
        .example("operandi.audio.remove"),
    script(SETTINGS, Items, "Sets when the timeline's sound starts, and its Scrub and Mute (TA-03..07).")
        .on_editor(
            "Set the timeline sound's settings, one undo step; what isn't given stays. A start outside the scene range moves to the nearest end of it.",
            &[
                jopt("start", "number", "The frame where the sound begins; may lie between frames (10.5)."),
                jopt("startTime", "number", "The same in seconds. Give one or the other."),
                jopt("scrub", "boolean", "Dragging the time slider plays the sound (default true)."),
                jopt("mute", "boolean", "Silences the sound (default false)."),
            ],
            run,
        )
        .undo()
        .operandi()
        .example("operandi.audio.settings start:12"),
];
