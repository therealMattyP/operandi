//! What a Python Mesh Op script sees of the scene at earlier times
//! (`history`), and what it needs to carry values from one frame to the
//! next (`state`): Operandi's own design for scripted secondary motion
//! (a muscle that jiggles after a keyed arm, a tail that lags).
//!
//! A script asks for history in its header, next to `# channels:`:
//!
//! ```text
//! # history: 1.0                   seconds back (default 0.5, 0 to 4)
//! # watch:
//! #   arm: item = "Arm"            an item, by name or by id
//! #   bend: channel = "Arm:rot.Z"  an item channel, item:channel
//! ```
//!
//! The seam to other languages: nothing below the header grammar and the
//! JSON for the script is Python's. The window is sampled by
//! history_window.rs (through the shared pose memo, pose_window.rs, which
//! the Muscle jiggle uses too) in
//! [`OpDef::scene_reads`](crate::meshop_types::OpDef), so the op re-runs
//! whenever a watched value changes at any time in the window. The
//! snapshots of `state` follow frame_state.rs: this file only works out
//! the op's [`FrameSlot`] and fingerprint ([`state_extra`]), and the
//! engine keeps its own objects in a `FrameStore` (operandi-python
//! meshop.rs), so nothing is converted between frames.
use crate::frame_state::{FrameSlot, OpKey};
use crate::history_window as window;
pub use crate::history_window::{ItemRef, Watched};
use crate::meshop_python::Issue;
use crate::meshop_types::OpContext;
use crate::{Mesh, Result, Scene};
use serde_json::{Value, json};

/// History length when a script watches something but gives none.
pub const DEFAULT_SECONDS: f64 = 0.5;
/// Longest history.
pub const MAX_SECONDS: f64 = 4.0;
/// Most watched values.
const MAX_WATCH: usize = 32;

/// One `name: item = ...` or `name: channel = ...` line.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub name: String,
    pub what: Watched,
    /// The script line it is on (1-based), for errors.
    pub line: u32,
}

/// A script's history header.
#[derive(Clone, Debug, PartialEq)]
pub struct HistorySpec {
    /// How far back, in seconds (0 to [`MAX_SECONDS`]).
    pub seconds: f64,
    pub watch: Vec<Watch>,
}

/// `body` (a comment's text after `#`, trimmed) as a header keyword
/// line: `channels:`, `watch:` or `history:` with an optional number.
/// A channel declaration such as `history: float = 1` is none of them.
pub(crate) fn keyword(body: &str) -> Option<&'static str> {
    let (word, rest) = body.split_once(':')?;
    let word = word.trim().to_ascii_lowercase();
    let rest = rest.trim();
    match word.as_str() {
        "channels" if rest.is_empty() => Some("channels"),
        "watch" if rest.is_empty() => Some("watch"),
        "history" if rest.is_empty() || rest.parse::<f64>().is_ok() => Some("history"),
        _ => None,
    }
}

/// The history header of `code`, or `None` when it has neither a
/// `# history:` nor a `# watch:` line. Lines that don't read come back as
/// warnings and are left out.
pub fn spec(code: &str) -> (Option<HistorySpec>, Vec<Issue>) {
    let mut issues = Vec::new();
    let mut seconds = None;
    let mut watch: Vec<Watch> = Vec::new();
    let mut found = false;
    let mut inside_watch = false;
    for (n, line) in code.lines().enumerate() {
        let line_no = n as u32 + 1;
        let t = line.trim();
        let Some(body) = t.strip_prefix('#') else {
            inside_watch = false;
            continue;
        };
        let indented = body.starts_with(char::is_whitespace);
        match keyword(body.trim()) {
            Some("history") => {
                found = true;
                inside_watch = false;
                let text = body.trim()["history:".len()..].trim();
                if seconds.is_some() {
                    issues.push(Issue::warning(Some(line_no), "history is given twice"));
                    continue;
                }
                let s = if text.is_empty() {
                    DEFAULT_SECONDS
                } else {
                    text.parse::<f64>().unwrap_or(DEFAULT_SECONDS)
                };
                let clamped = if s.is_finite() {
                    s.clamp(0., MAX_SECONDS)
                } else {
                    0.
                };
                if clamped != s {
                    issues.push(Issue::warning(
                        Some(line_no),
                        format!("history is 0 to {MAX_SECONDS} seconds; {s} counts as {clamped}"),
                    ));
                }
                seconds = Some(clamped);
                continue;
            }
            Some("watch") => {
                found = true;
                inside_watch = true;
                continue;
            }
            Some(_) => {
                inside_watch = false;
                continue;
            }
            None => {}
        }
        if !inside_watch {
            continue;
        }
        // A watch line is indented under the header; a bare comment ends it.
        if !indented || body.trim().is_empty() {
            inside_watch = false;
            continue;
        }
        match parse_watch(body.trim(), line_no) {
            Ok(w) if w.name == "self" => issues.push(Issue::warning(
                Some(line_no),
                "watch: “self” is this item, always in history.self; pick another name",
            )),
            Ok(w) if watch.iter().any(|o| o.name == w.name) => issues.push(Issue::warning(
                Some(line_no),
                format!("watch: “{}” is watched twice", w.name),
            )),
            Ok(_) if watch.len() >= MAX_WATCH => issues.push(Issue::warning(
                Some(line_no),
                format!("watch: at most {MAX_WATCH} values"),
            )),
            Ok(w) => watch.push(w),
            Err(e) => issues.push(Issue::warning(Some(line_no), format!("watch: {e}"))),
        }
    }
    if !found {
        return (None, issues);
    }
    let spec = HistorySpec {
        seconds: seconds.unwrap_or(DEFAULT_SECONDS),
        watch,
    };
    (Some(spec), issues)
}

fn parse_watch(text: &str, line: u32) -> Result<Watch> {
    let wrong = "write name: item = \"Item\" or name: channel = \"Item:pos.X\"";
    let (name, rest) = text.split_once(':').ok_or(wrong)?;
    let name = name.trim();
    crate::meshop_python::check_name(name)?;
    let (kind, value) = rest.split_once('=').ok_or(wrong)?;
    let value = value.trim();
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|q| value.strip_prefix(*q).and_then(|v| v.strip_suffix(*q)));
    let item_ref = |text: &str| -> Result<ItemRef> {
        let text = text.trim();
        if text.is_empty() {
            return Err("name the item".into());
        }
        Ok(match text.parse::<u64>() {
            Ok(id) => ItemRef::Id(id),
            Err(_) => ItemRef::Name(text.into()),
        })
    };
    let what = match kind.trim().to_ascii_lowercase().as_str() {
        "item" => Watched::Item(match unquoted {
            Some(v) => ItemRef::Name(v.trim().into()),
            None => item_ref(value)?,
        }),
        "channel" => {
            let text = unquoted.unwrap_or(value);
            let (item, channel) = text
                .rsplit_once(':')
                .ok_or("a channel is \"Item:channel\", such as \"Arm:rot.Z\"")?;
            if channel.trim().is_empty() {
                return Err("name the channel after the colon".into());
            }
            Watched::Channel(item_ref(item)?, channel.trim().into())
        }
        other => return Err(format!("“{other}” isn't item or channel")),
    };
    Ok(Watch {
        name: name.into(),
        what,
        line,
    })
}

/// Whether a script with this code depends on the scene time: it reads
/// `scene_time` or `state`, or has a history header.
pub fn uses_time(code: &str) -> bool {
    code.contains("scene_time") || uses_state(code) || spec(code).0.is_some()
}

/// Whether a script keeps `state` between frames.
pub fn uses_state(code: &str) -> bool {
    code.contains("state")
}

/// What the op measures for its history and state (`OpDef::scene_reads`):
/// the shared window sampling (history_window.rs). Empty when the script
/// uses neither.
pub fn scene_reads(code: &str, scene: &Scene, item: u64) -> Vec<f64> {
    let spec = spec(code).0;
    if spec.is_none() && !uses_state(code) {
        return Vec::new();
    }
    let watched: Vec<Watched> = spec
        .iter()
        .flat_map(|s| s.watch.iter().map(|w| w.what.clone()))
        .collect();
    let request = spec.as_ref().map(|s| window::Request {
        seconds: s.seconds,
        watch: &watched,
    });
    window::reads(scene, item, request.as_ref())
}

/// The `history` the script gets, from the reads, as JSON; `Null` without
/// a header. A watch line whose item or channel isn't there is an error
/// naming the line.
pub fn history_json(code: &str, reads: &[f64]) -> Result<Value> {
    let Some(spec) = spec(code).0 else {
        return Ok(Value::Null);
    };
    let sampled = window::decode(reads, spec.watch.len())?;
    let matrices = |ms: &[[f64; 16]]| -> Vec<Value> { ms.iter().map(|m| json!(m)).collect() };
    let mut watched = serde_json::Map::new();
    for (w, got) in spec.watch.iter().zip(&sampled.watched) {
        let what = || match &w.what {
            Watched::Item(ItemRef::Id(id)) | Watched::Channel(ItemRef::Id(id), _) => {
                format!("item {id}")
            }
            Watched::Item(ItemRef::Name(name)) | Watched::Channel(ItemRef::Name(name), _) => {
                format!("an item named “{name}”")
            }
        };
        let fail = |why: String| format!("line {}: watch “{}”: {why}", w.line, w.name);
        let entry = match got {
            Ok(window::Sample::Item(ms)) => json!({"kind": "item", "matrices": matrices(ms)}),
            Ok(window::Sample::Channel(v)) => json!({"kind": "channel", "values": v}),
            Err(window::Missing::TwoItems) => {
                return Err(fail(format!(
                    "there is more than one item named that; watch it by its id ({})",
                    what()
                )));
            }
            Err(window::Missing::NoChannel) => {
                let channel = match &w.what {
                    Watched::Channel(_, c) => c.as_str(),
                    Watched::Item(_) => "",
                };
                return Err(fail(format!("{} has no channel “{channel}”", what())));
            }
            Err(window::Missing::NoItem) => {
                return Err(fail(format!("the scene has no {}", what())));
            }
        };
        watched.insert(w.name.clone(), entry);
    }
    Ok(json!({
        "seconds": spec.seconds,
        "fps": sampled.fps,
        "times": sampled.times,
        "self": matrices(&sampled.own),
        "watch": watched,
    }))
}

/// Where this run's `state` comes from and goes (frame_state.rs), as JSON
/// for the engine; `Null` when the script doesn't use it. The fingerprint
/// changes whenever the state would be built differently: the code (and
/// so the history header), the channel values and the input's topology
/// (counts and polygons, not point positions).
pub fn state_extra(ctx: &OpContext, code: &str, channels: &Value) -> Value {
    if !uses_state(code) {
        return Value::Null;
    }
    let (item, frame_ticks) = window::op_frame(ctx.reads);
    let now = ctx.time.0;
    FrameSlot {
        key: OpKey { item, op: ctx.op },
        frame: now,
        prev: now.saturating_sub(frame_ticks.max(1)),
        fingerprint: fingerprint(code, channels, ctx.input),
    }
    .to_json()
}

fn fingerprint(code: &str, channels: &Value, input: &Mesh) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    code.hash(&mut h);
    channels.to_string().hash(&mut h);
    input.vertices.len().hash(&mut h);
    input.faces.len().hash(&mut h);
    for f in input.faces.iter() {
        f.vertices.hash(&mut h);
    }
    h.finish()
}
