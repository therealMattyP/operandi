//! Wire elbows on a Schematic page (node graph 1.8, NG-135c, NG-184b):
//! points a wire passes through, so it can be routed around nodes. The
//! wire stays one connection; its elbows are layout only, saved with the
//! page (`Workspace::elbows`, native version 149) and never change a
//! result.
//!
//! A wire is named by its two ends, `from|port>to|port` ([`wire_key`]),
//! so the name holds across sessions. `operandi.graph.wireElbows` sets a
//! wire's elbows on a page (none clears them), one undo step. Arrange
//! clears the elbows of the wires it lays out again and gives each one
//! that would still pass over a node two elbows on a free lane
//! ([`route`]).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Editor;
use crate::rigging::schematic_pages;

type Args = Map<String, Value>;

/// One wire's elbows on a page, in page units, from its output end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireElbows {
    /// [`wire_key`] of the wire.
    pub wire: String,
    pub points: Vec<[f32; 2]>,
}

/// A wire's name on a page: its output end and its input end.
pub fn wire_key(from: &str, from_port: &str, to: &str, to_port: &str) -> String {
    format!("{from}|{from_port}>{to}|{to_port}")
}

/// `operandi.graph.wireElbows` setting wire `key`'s elbows to `points`
/// (none clears them).
pub fn elbows_line(ws: u64, key: &str, points: &[[f32; 2]]) -> String {
    format!(
        "operandi.graph.wireElbows workspace:{ws} wire:{{{key}}} points:{{{}}}",
        points_text(points)
    )
}

/// The ends a [`wire_key`] names: `(from, from_port, to, to_port)`.
pub fn parse_wire_key(key: &str) -> Option<(&str, &str, &str, &str)> {
    let (from, to) = key.split_once('>')?;
    let (a, ap) = from.split_once('|')?;
    let (b, bp) = to.split_once('|')?;
    Some((a, ap, b, bp))
}

/// Wire `key`'s elbows on workspace `ws`.
pub fn elbows<'a>(scene: &'a crate::Scene, ws: u64, key: &str) -> &'a [[f32; 2]] {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .and_then(|w| w.elbows.iter().find(|e| e.wire == key))
        .map_or(&[], |e| &e.points)
}

/// `points:x/y,x/y`; empty for none.
fn points_arg(a: &Args) -> Result<Vec<[f32; 2]>, String> {
    let text = match a.get("points") {
        None | Some(Value::Null) => return Ok(vec![]),
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(_) => return Err("points is x/y,x/y".into()),
    };
    let text = text.trim_start_matches('{').trim_end_matches('}');
    let mut out = vec![];
    for p in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let bad = || format!("points is x/y,x/y, not {p}");
        let (x, y) = p.split_once('/').ok_or_else(bad)?;
        let (x, y): (f32, f32) = (
            x.trim().parse().map_err(|_| bad())?,
            y.trim().parse().map_err(|_| bad())?,
        );
        if !(x.is_finite() && y.is_finite()) {
            return Err(bad());
        }
        out.push([x, y]);
    }
    Ok(out)
}

/// Sets wire `key`'s elbows on `w` (none removes the entry); whether it
/// changed.
pub fn set(w: &mut schematic_pages::Workspace, key: &str, points: Vec<[f32; 2]>) -> bool {
    set_points(&mut w.elbows, key, points)
}

/// [`set`] on any list of elbows (a page's, a Mesh Stack's).
pub fn set_points(list: &mut Vec<WireElbows>, key: &str, points: Vec<[f32; 2]>) -> bool {
    let at = list.iter().position(|e| e.wire == key);
    match (at, points.is_empty()) {
        (None, true) => false,
        (Some(i), true) => {
            list.remove(i);
            true
        }
        (Some(i), false) => {
            let changed = list[i].points != points;
            list[i].points = points;
            changed
        }
        (None, false) => {
            list.push(WireElbows {
                wire: key.to_owned(),
                points,
            });
            true
        }
    }
}

/// The Mesh Stack level the line names (`level:stack:<item>`), if any.
fn stack_arg(a: &Args) -> Result<Option<u64>, String> {
    let level = match a.get("level") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s.trim(),
        Some(_) => return Err("level is stack:<item>".into()),
    };
    let item = level.strip_prefix("stack:").and_then(|i| i.parse().ok());
    item.map(Some)
        .ok_or_else(|| format!("level is stack:<item>, not {level}"))
}

/// The line setting wire `key`'s elbows on `item`'s Mesh Stack level.
pub fn stack_elbows_line(item: u64, key: &str, points: &[[f32; 2]]) -> String {
    format!(
        "operandi.graph.wireElbows level:stack:{item} wire:{{{key}}} points:{{{}}}",
        points_text(points)
    )
}

fn points_text(points: &[[f32; 2]]) -> String {
    let points: Vec<String> = points
        .iter()
        .map(|p| format!("{}/{}", p[0].round(), p[1].round()))
        .collect();
    points.join(",")
}

/// `operandi.graph.wireElbows`.
pub fn run(e: &mut Editor, _: &str, a: &Args) -> Result<Option<crate::Command>, String> {
    let stack = stack_arg(a)?;
    let ws = match stack {
        Some(_) => 0,
        None => schematic_pages::workspace_arg(e, a)?,
    };
    let key = match a.get("wire") {
        Some(Value::String(s)) => s
            .trim()
            .trim_start_matches('{')
            .trim_end_matches('}')
            .to_owned(),
        _ => return Err("Give wire (from|port>to|port)".into()),
    };
    if parse_wire_key(&key).is_none() {
        return Err(format!("wire is from|port>to|port, not {key}"));
    }
    let points = points_arg(a)?;
    if let Some(item) = stack {
        e.mesh_stack_elbows(item, &key, points)?;
        return Ok(None);
    }
    let label = if points.is_empty() {
        "Clear Wire Elbows"
    } else {
        "Wire Elbows"
    };
    e.anim_step(label, |e| {
        Ok(set(
            schematic_pages::workspace_mut(&mut e.scene, ws),
            &key,
            points,
        ))
    })?;
    Ok(None)
}

/// Whether any page has elbows (native version 149).
pub fn has_elbows(scene: &crate::Scene) -> bool {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .any(|w| !w.elbows.is_empty())
}

/// Room kept between a lane and the nodes it passes, in page units.
const LANE_GAP: f32 = 16.;
/// How far past its start and before its end a routed wire turns onto
/// its lane, in page units: room for the curve to leave the port.
const LANE_TURN: f32 = 24.;
/// How many lanes Arrange tries on each side before it gives up.
const LANE_TRIES: usize = 8;

/// A node on the page for routing: its key and `[x, y, w, h]`.
pub struct Placed<'a> {
    pub key: &'a str,
    pub rect: [f32; 4],
}

/// Arrange's route for a wire from node `from` to node `to` (NG-135c):
/// none when the straight way along the flow passes no other node, else
/// two elbows on the nearest free lane, just past the start and just
/// before the end. `vertical` when the flow runs down.
pub fn route(from: &Placed, to: &Placed, nodes: &[Placed], vertical: bool) -> Vec<[f32; 2]> {
    // Work left to right: a downward flow swaps x and y.
    let flip = |r: [f32; 4]| {
        if vertical {
            [r[1], r[0], r[3], r[2]]
        } else {
            r
        }
    };
    let (a, b) = (flip(from.rect), flip(to.rect));
    let start = [a[0] + a[2], a[1] + a[3] / 2.];
    let end = [b[0], b[1] + b[3] / 2.];
    let (x0, x1) = (start[0] + LANE_TURN, end[0] - LANE_TURN);
    if x1 <= x0 {
        return vec![];
    }
    let others: Vec<[f32; 4]> = nodes
        .iter()
        .filter(|n| n.key != from.key && n.key != to.key)
        .map(|n| flip(n.rect))
        .collect();
    let blocks = |p: [f32; 2], q: [f32; 2]| others.iter().any(|r| segment_hits(p, q, *r));
    if !blocks(start, end) {
        return vec![];
    }
    // The nearest free lane above or below, tried outward.
    let mid = (start[1] + end[1]) / 2.;
    let mut lanes: Vec<f32> = others
        .iter()
        .filter(|r| r[0] < x1 && r[0] + r[2] > x0)
        .flat_map(|r| [r[1] - LANE_GAP, r[1] + r[3] + LANE_GAP])
        .collect();
    lanes.sort_by(|p, q| (p - mid).abs().total_cmp(&(q - mid).abs()));
    let free = lanes
        .into_iter()
        .take(2 * LANE_TRIES)
        .find(|&y| !blocks(start, [x0, y]) && !blocks([x0, y], [x1, y]) && !blocks([x1, y], end));
    let Some(y) = free else {
        return vec![];
    };
    let unflip = |p: [f32; 2]| if vertical { [p[1], p[0]] } else { p };
    vec![unflip([x0, y]), unflip([x1, y])]
}

/// Whether the straight piece `p`..`q` passes through rectangle `r`
/// (`[x, y, w, h]`), sampled finely enough for node sizes.
fn segment_hits(p: [f32; 2], q: [f32; 2], r: [f32; 4]) -> bool {
    const SAMPLES: usize = 32;
    (0..=SAMPLES).any(|i| {
        let t = i as f32 / SAMPLES as f32;
        let (x, y) = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
        x > r[0] && x < r[0] + r[2] && y > r[1] && y < r[1] + r[3]
    })
}
