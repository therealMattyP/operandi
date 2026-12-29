//! NG-212h on the rig (the mockup's `openArranged`, Sylvain 2026-12-20):
//! unfolding a Mesh Stack arranges its inside along the page's flow,
//! then the nodes wired to it, directly or through others, round its
//! frame the way Arrange does (the frame stays where the node was); the
//! other nodes stay put unless the frame or a node just placed now
//! covers them: those move across the flow (down when it runs right,
//! right when it runs down), each one pushing the next. One undo step.
//! Folding it puts back every node the unfolding moved, unless the user
//! moved it since.
//!
//! *Provisional*: what was moved is remembered for the session only
//! (after a reopen, folding leaves the nodes where they are).

use super::schematic_canvas::RigModel;
use super::schematic_select::{FOLD_BEGIN, FOLD_END};
use super::schematic_ui::place_arg;
use super::stack_frame_flow::{FrameFlow, frame_size, inside_plan, place_line};
use super::stack_frames::{frame_names, in_frame, item_of};
use crate::*;
use eframe::egui::{Rect, pos2};
use operandi_core::rigging::graph_group_arrange::Shape;
use operandi_core::rigging::schematic_pages::{self, PageId};
use operandi_core::stack_level;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// One node the unfolding moved: its key, where it was, where it went.
pub(crate) type Pushed = (String, [f32; 2], [f32; 2]);

/// The room kept round what was placed: `[along, across]` the flow.
pub(super) type Gaps = [f32; 2];

/// The nodes `rest` (key, page rect) moved out of the way of `placed`:
/// taken across the flow in order, each one that `placed` (or a node
/// moved before it) covers, with `gaps` round it, goes past it across the
/// flow and then counts as placed. The new corners of those that move.
pub(super) fn push_rest(
    mut placed: Vec<Rect>,
    mut rest: Vec<(String, Rect)>,
    gaps: Gaps,
    vertical: bool,
) -> Vec<(String, [f32; 2])> {
    /// A node goes past at most this many boxes (a guard on odd layouts).
    const MOST: usize = 50;
    let [along, across] = gaps;
    let (mx, my) = if vertical {
        (across, along)
    } else {
        (along, across)
    };
    let hits = |q: &Rect, r: &Rect| {
        r.left() < q.right() + mx
            && q.left() < r.right() + mx
            && r.top() < q.bottom() + my
            && q.top() < r.bottom() + my
    };
    rest.sort_by(|a, b| {
        let key = |r: &Rect| if vertical { r.left() } else { r.top() };
        key(&a.1).total_cmp(&key(&b.1))
    });
    let mut out = Vec::new();
    for (k, mut r) in rest {
        let mut moved = false;
        for _ in 0..MOST {
            let Some(q) = placed.iter().find(|q| hits(q, &r)).copied() else {
                break;
            };
            let to = if vertical {
                pos2(q.right() + across, r.top())
            } else {
                pos2(r.left(), q.bottom() + across)
            };
            r = Rect::from_min_size(to, r.size());
            moved = true;
        }
        if moved {
            out.push((k, [r.left().round(), r.top().round()]));
        }
        placed.push(r);
    }
    out
}

/// Every node wired to `key`, directly or through others, `key` too.
fn wired_group(key: &str, built: &RigModel) -> BTreeSet<String> {
    let edges: Vec<(&str, &str)> = built
        .model
        .wires
        .iter()
        .map(|w| (w.from.node.0.as_str(), w.to.node.0.as_str()))
        .filter(|(a, b)| !in_frame(a) && !in_frame(b) && a != b)
        .collect();
    let mut group = BTreeSet::from([key.to_owned()]);
    let mut grew = true;
    while grew {
        grew = false;
        for (a, b) in &edges {
            if group.contains(*a) != group.contains(*b) {
                group.insert((*a).to_owned());
                group.insert((*b).to_owned());
                grew = true;
            }
        }
    }
    group
}

/// Where the pushed nodes go back to: those still where the unfolding
/// put them.
pub(super) fn restore_moves(
    pushed: &[Pushed],
    at: &std::collections::BTreeMap<String, [f32; 2]>,
) -> Vec<(String, [f32; 2])> {
    pushed
        .iter()
        .filter(|(k, _, to)| {
            at.get(k)
                .is_some_and(|p| (p[0] - to[0]).abs() < 0.5 && (p[1] - to[1]).abs() < 0.5)
        })
        .map(|(k, from, _)| (k.clone(), *from))
        .collect()
}

impl Operandi {
    /// The lines of a click on a ▸ / ▾ mark (NG-465, NG-212h): the
    /// unfold toggle, with the nodes it pushes away or puts back, as one
    /// undo step.
    pub(super) fn stack_unfold_lines(
        &mut self,
        ws: u64,
        key: &str,
        built: &RigModel,
    ) -> Vec<String> {
        let toggle = format!("operandi.graph.unfold workspace:{ws} nodes:{key}");
        let Some(item) = item_of(key) else {
            return vec![toggle];
        };
        let view = self.schematic_page(PageId::Saved(ws));
        let folding = self.schematic.unfolded.contains(key);
        let mut extra = Vec::new();
        let places: Vec<(String, [f32; 2])> = if folding {
            let pushed = self.schematic.pushed.remove(&item).unwrap_or_default();
            restore_moves(&pushed, &view.positions)
        } else {
            let Some((inner, moves)) = self.unfold_plan(ws, key, item, built) else {
                return vec![toggle];
            };
            let places = moves.iter().map(|(k, _, to)| (k.clone(), *to)).collect();
            self.schematic.pushed.insert(item, moves);
            extra.extend(inner);
            places
        };
        if places.is_empty() && extra.is_empty() {
            return vec![toggle];
        }
        let mut lines = vec![
            format!(
                "{FOLD_BEGIN}{}",
                if folding {
                    "Fold Mesh Stack"
                } else {
                    "Unfold Mesh Stack"
                }
            ),
            toggle,
        ];
        lines.extend(extra);
        if !places.is_empty() {
            lines.push(format!(
                "operandi.rig.schematicPlace workspace:{ws} place:{}",
                place_arg(places.iter().map(|(k, p)| (k, p)))
            ));
        }
        lines.push(FOLD_END.to_owned());
        lines
    }

    /// Unfolding `key` (mesh `item`): the line arranging its stack's
    /// inside, and every node it moves on the page (NG-212h).
    fn unfold_plan(
        &mut self,
        ws: u64,
        key: &str,
        item: u64,
        built: &RigModel,
    ) -> Option<(Option<String>, Vec<Pushed>)> {
        let flow = self.frame_flow();
        let safe = f32::from(self.ui_preferences.arrange_safe_zone);
        let g = stack_level::build(&self.editor, item).ok()?;
        let node = built.model.boxes.iter().find(|b| b.id.0 == key)?;
        let (inner, content) = inside_plan(&g, flow, safe);
        let frame = Rect::from_min_size(
            node.page_rect().min,
            frame_size(&frame_names(node, &g), content, flow),
        );
        let view = self.schematic_page(PageId::Saved(ws));
        // The page's other nodes: where each is saved and its size.
        let boxes: BTreeMap<String, Rect> = built
            .model
            .boxes
            .iter()
            .filter(|b| !b.hidden && b.id.0 != key && !in_frame(&b.id.0))
            .filter_map(|b| {
                let at = view.positions.get(&b.id.0)?;
                Some((
                    b.id.0.clone(),
                    Rect::from_min_size(pos2(at[0], at[1]), b.page_rect().size()),
                ))
            })
            .collect();
        let group = wired_group(key, built);
        let arranged = self.round_frame(ws, &group, (key, frame), flow);
        let at = |k: &String| match arranged.get(k) {
            Some(p) => Rect::from_min_size(pos2(p[0], p[1]), boxes[k].size()),
            None => boxes[k],
        };
        let placed: Vec<Rect> = std::iter::once(frame)
            .chain(boxes.keys().filter(|k| group.contains(*k)).map(at))
            .collect();
        let rest = boxes
            .keys()
            .filter(|k| !group.contains(*k))
            .map(|k| (k.clone(), boxes[k]))
            .collect();
        let shape = Shape {
            vertical: flow.vertical,
            compact: flow.compact,
            safe: Some(safe),
            buttons: true,
        };
        let pushed = push_rest(placed, rest, [safe, shape.across_gap()], flow.vertical);
        let moves = arranged
            .into_iter()
            .chain(pushed)
            .filter_map(|(k, to)| {
                let from = view.positions.get(&k)?;
                (from != &to).then_some((k, *from, to))
            })
            .collect();
        let line = (!inner.is_empty()).then(|| place_line(item, &inner));
        Some((line, moves))
    }

    /// The nodes of `group` laid out by Arrange round the frame `frame`
    /// of node `key`, which stays where it is: their new corners.
    fn round_frame(
        &self,
        ws: u64,
        group: &BTreeSet<String>,
        (key, frame): (&str, Rect),
        flow: FrameFlow,
    ) -> BTreeMap<String, [f32; 2]> {
        if group.len() < 2 {
            return BTreeMap::new();
        }
        let mut args = Map::new();
        let keys: Vec<&str> = group.iter().map(String::as_str).collect();
        args.insert("workspace".into(), Value::from(ws));
        args.insert("nodes".into(), Value::from(keys.join(",")));
        args.insert("vertical".into(), Value::Bool(flow.vertical));
        args.insert("compact".into(), Value::Bool(flow.compact));
        args.insert(
            "safeZone".into(),
            Value::from(self.ui_preferences.arrange_safe_zone),
        );
        let size = frame.size();
        args.insert(
            "sizes".into(),
            Value::from(format!("{key}@{}/{}", size.x.round(), size.y.round())),
        );
        let Ok(places) = schematic_pages::arrange_preview(&self.editor, &args) else {
            return BTreeMap::new();
        };
        let Some(p) = places.iter().find(|(k, _)| k == key).map(|(_, p)| *p) else {
            return BTreeMap::new();
        };
        let d = [frame.left() - p[0], frame.top() - p[1]];
        places
            .into_iter()
            .filter(|(k, _)| k != key)
            .map(|(k, p)| (k, [(p[0] + d[0]).round(), (p[1] + d[1]).round()]))
            .collect()
    }
}
