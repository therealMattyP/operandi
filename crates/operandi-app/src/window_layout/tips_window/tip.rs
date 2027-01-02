//! The tips themselves: every `assets/tips/<name>.json` with the picture
//! `<name>.png` beside it, in file name order, built into the app
//! (build.rs). `assets/tips/README.md` says how to write one.
use crate::*;
use serde::Deserialize;
use std::sync::OnceLock;

/// The files: name, text, picture.
const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/tips.rs"));

/// The picture's size in points; its file has twice as many pixels.
pub(super) const PICTURE: Vec2 = vec2(600., 250.);

/// One tip.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Tip {
    /// The file's name: what tips.json remembers. Never rename one that
    /// shipped.
    #[serde(skip)]
    pub id: String,
    /// `{key:Action}` in the title and text is that action's key.
    pub title: String,
    pub text: String,
    /// The day it was added ("2026-12-31"): the newest shows first.
    pub added: String,
    /// Shows once after the update, also with the tips turned off.
    #[serde(default)]
    pub news: bool,
    /// What Try It opens.
    #[serde(default)]
    pub try_it: Option<TryIt>,
    /// Keys drawn over the picture.
    #[serde(default)]
    pub keys: Vec<PictureKey>,
    #[serde(skip)]
    pub picture: &'static [u8],
}

/// Something a tip can open beside itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum TryIt {
    Find,
    /// The search field of Properties, with the keyboard in it.
    PropertiesSearch,
    Symmetry,
}

impl TryIt {
    /// How much room it needs beside the window; None for what has a place
    /// of its own.
    pub(super) fn width(self) -> Option<f32> {
        match self {
            Self::Find => Some(window_layout::find_window::WIDTH),
            Self::PropertiesSearch => None,
            Self::Symmetry => {
                Some(window_layout::option_popovers::OptionPopover::Symmetry.outer_width())
            }
        }
    }
}

/// A key drawn over the picture, as the user has it set.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PictureKey {
    /// A word in front of it ("Tap").
    #[serde(default)]
    pub before: String,
    /// The Input Map action.
    #[serde(default)]
    pub action: String,
    /// Instead of an action: a key that is always the same ("Space").
    #[serde(default)]
    pub fixed: Option<String>,
    /// The middle of the keys, in the picture's points.
    pub at: [f32; 2],
    /// Drawn held down.
    #[serde(default)]
    pub down: bool,
}

impl Tip {
    pub(super) fn all() -> &'static [Tip] {
        static TIPS: OnceLock<Vec<Tip>> = OnceLock::new();
        TIPS.get_or_init(|| {
            let read = FILES.iter().filter_map(|(id, text, picture)| {
                // Every shipped file reads: `every_tip_is_fit_to_ship`.
                let mut tip: Tip = serde_json::from_str(text).ok()?;
                tip.id = (*id).to_owned();
                tip.picture = picture;
                Some(tip)
            });
            read.collect()
        })
    }

    /// How many files there are, readable or not.
    #[cfg(test)]
    pub(super) fn files() -> usize {
        FILES.len()
    }
}

/// `text` with each `{key:Action}` as `key` gives it.
pub(super) fn with_keys(text: &str, key: impl Fn(&str) -> Option<String>) -> String {
    const OPEN: &str = "{key:";
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(OPEN) {
        let Some((action, tail)) = after.split_once('}') else {
            break;
        };
        out.push_str(before);
        out.push_str(&key(action).unwrap_or_else(|| "a key you set in the Input Map".into()));
        rest = tail;
    }
    out.push_str(rest);
    // A title that starts with a key the user cleared.
    let mut chars = out.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => out,
    }
}

/// An Input Map key in words, as a sentence says it: a Mac's "Alt" is
/// "Option" there.
pub(super) fn key_words(binding: &str, mac: bool) -> String {
    // The tip says "hold" itself.
    let binding = crate::input_devices::hold_keys::plain(binding);
    if !mac {
        return input::display_chord(binding);
    }
    let words = binding.split('+').map(|part| match part {
        "Alt" => "Option",
        "Ctrl" => "Control",
        part => part,
    });
    words.collect::<Vec<_>>().join("+")
}
