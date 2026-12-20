//! Notes on a Schematic page (node graph 1.8, NG-135b, NG-184c): blocks
//! of free text placed on the canvas to explain part of a graph. A note
//! is layout only: it is saved with its page (`Workspace::notes`, native
//! version 148) and never changes a result. Arrange leaves it where it is.
//!
//! `operandi.graph.noteAdd` places one, `operandi.graph.noteSet` changes
//! its text, place or size, `operandi.graph.noteRemove` deletes it; each
//! is one undo step. Text in a command line is percent-escaped
//! ([`escape`]): `%0A` a line break, `%22` a quote, `%25` a percent sign.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Editor;
use crate::rigging::schematic_pages;

type Args = Map<String, Value>;

/// A note's size when none is given, in page units: room for a few
/// short lines (provisional).
pub const NOTE_SIZE: [f32; 2] = [200., 100.];
/// The smallest a note can be resized to, in page units: one short line.
pub const NOTE_MIN: [f32; 2] = [60., 30.];

/// One note on a page (NG-135b).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// From the scene's id budget, never reused.
    pub id: u64,
    /// Top-left corner, in page units.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// The canvas key of note `id`.
pub fn note_key(id: u64) -> String {
    format!("note:{id}")
}

/// The note id a canvas key names, if it is a note's.
pub fn parse_key(key: &str) -> Option<u64> {
    key.strip_prefix("note:")?.parse().ok()
}

/// Note `id` and the workspace it's on.
pub fn find(scene: &crate::Scene, id: u64) -> Option<(u64, &Note)> {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .find_map(|w| w.notes.iter().find(|n| n.id == id).map(|n| (w.id, n)))
}

/// `text` for a command line: `%`, `"`, line breaks and braces as
/// `%XX`, so any text survives a round trip.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '"' => out.push_str("%22"),
            '\n' => out.push_str("%0A"),
            '\r' => {}
            '{' => out.push_str("%7B"),
            '}' => out.push_str("%7D"),
            c => out.push(c),
        }
    }
    out
}

/// The text [`escape`] wrote; other `%` sequences stay as typed.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 1..i + 3);
        let c = match code.map(str::to_ascii_uppercase).as_deref() {
            Some("25") => Some('%'),
            Some("22") => Some('"'),
            Some("0A") => Some('\n'),
            Some("7B") => Some('{'),
            Some("7D") => Some('}'),
            _ => None,
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 3..];
            }
            None => {
                out.push('%');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn text_arg(a: &Args) -> Result<Option<String>, String> {
    match a.get("text") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(unescape(s))),
        Some(_) => Err("text is text".into()),
    }
}

/// `name:x/y`, finite numbers.
fn pair_arg(a: &Args, name: &str) -> Result<Option<[f32; 2]>, String> {
    let Some(v) = a.get(name) else {
        return Ok(None);
    };
    let s = v
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string());
    let bad = || format!("{name} is x/y, such as 40/60, not {s}");
    let (x, y) = s.trim().split_once('/').ok_or_else(bad)?;
    let (x, y): (f32, f32) = (
        x.trim().parse().map_err(|_| bad())?,
        y.trim().parse().map_err(|_| bad())?,
    );
    if x.is_finite() && y.is_finite() {
        Ok(Some([x, y]))
    } else {
        Err(bad())
    }
}

/// `size:w/h`, never under [`NOTE_MIN`].
fn size_arg(a: &Args) -> Result<Option<[f32; 2]>, String> {
    Ok(pair_arg(a, "size")?.map(|[w, h]| [w.max(NOTE_MIN[0]), h.max(NOTE_MIN[1])]))
}

fn note_arg(e: &Editor, a: &Args) -> Result<u64, String> {
    let id = match a.get("note") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or("Give note (its id)")?;
    find(&e.scene, id)
        .map(|_| id)
        .ok_or(format!("No note {id}"))
}

fn note_mut(scene: &mut crate::Scene, id: u64) -> Option<&mut Note> {
    scene
        .animation
        .rig
        .workspaces
        .iter_mut()
        .flat_map(|w| w.notes.iter_mut())
        .find(|n| n.id == id)
}

/// `operandi.graph.noteAdd`, `noteSet`, `noteRemove`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<crate::Command>, String> {
    match name {
        "operandi.graph.noteAdd" => add(e, a),
        "operandi.graph.noteSet" => set(e, a),
        "operandi.graph.noteRemove" => {
            let id = note_arg(e, a)?;
            e.anim_step("Delete Note", |e| {
                for w in &mut e.scene.animation.rig.workspaces {
                    w.notes.retain(|n| n.id != id);
                }
                Ok(true)
            })?;
            Ok(None)
        }
        other => Err(format!("Not a note command: {other}")),
    }
}

fn add(e: &mut Editor, a: &Args) -> Result<Option<crate::Command>, String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let [x, y] = pair_arg(a, "at")?.ok_or("Give at:x/y")?;
    let [w, h] = size_arg(a)?.unwrap_or(NOTE_SIZE);
    let text = text_arg(a)?.unwrap_or_default();
    e.anim_step("Add Note", |e| {
        if e.scene.next_id >= u64::MAX - 1 {
            return Err("Scene item/identity budget exhausted".into());
        }
        let id = e.scene.next_id;
        e.scene.next_id += 1;
        let page = schematic_pages::workspace_mut(&mut e.scene, ws);
        page.notes.push(Note {
            id,
            x,
            y,
            w,
            h,
            text,
        });
        Ok(true)
    })?;
    Ok(None)
}

fn set(e: &mut Editor, a: &Args) -> Result<Option<crate::Command>, String> {
    let id = note_arg(e, a)?;
    let (text, at, size) = (text_arg(a)?, pair_arg(a, "at")?, size_arg(a)?);
    if text.is_none() && at.is_none() && size.is_none() {
        return Err("Give text, at or size".into());
    }
    let label = match (&text, at, size) {
        (Some(_), None, None) => "Edit Note",
        (None, Some(_), None) => "Move Note",
        (None, None, Some(_)) => "Resize Note",
        _ => "Change Note",
    };
    e.anim_step(label, |e| {
        let n = note_mut(&mut e.scene, id).ok_or(format!("No note {id}"))?;
        let before = n.clone();
        if let Some(t) = text {
            n.text = t;
        }
        if let Some([x, y]) = at {
            (n.x, n.y) = (x, y);
        }
        if let Some([w, h]) = size {
            (n.w, n.h) = (w, h);
        }
        Ok(*n != before)
    })?;
    Ok(None)
}

/// Whether any page has a note (native version 148).
pub fn has_notes(scene: &crate::Scene) -> bool {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .any(|w| !w.notes.is_empty())
}
