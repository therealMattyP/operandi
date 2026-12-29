//! Where the nodes of a Node Material's graph sit on the Schematic
//! (NG-311b, NG-311d): where the graph says, as people left them, with room
//! made after a node that a new input has made wider. Moving nodes:
//! `rigging/material_canvas.rs`.
use crate::nodes::material_level::{NODE_W, inside_group};
use eframe::egui::{self, Pos2, Rect, Vec2};
use operandi_core::nodes::graph_model::{Node, NodeKey, NodeRole};
use operandi_core::nodes::mtlx_graph::{GraphLevel, INPUT_KEY};
use std::collections::BTreeMap;

/// Between two columns, and two nodes of a column, the layout makes.
const GAP_X: f32 = 60.;
const GAP_Y: f32 = 30.;
/// The room a node that grew leaves before the next one, or what there was
/// before it grew when that is less.
pub(crate) const ROOM: f32 = 40.;
/// A node this much wider than it was has grown.
const GROWN: f32 = 1.;

/// Whether `n` is one of a group's own two ends, which have no place of
/// their own.
pub(crate) fn is_end(level: &GraphLevel, n: &Node) -> bool {
    inside_group(level) && n.role == NodeRole::Locked
}

/// How many wires lie between each node and the graph's end, at most.
/// A loop stops counting after as many rounds as there are nodes.
fn depths(level: &GraphLevel) -> Vec<usize> {
    let nodes = &level.graph.nodes;
    let index: BTreeMap<&NodeKey, usize> =
        nodes.iter().enumerate().map(|(i, n)| (&n.key, i)).collect();
    let wires: Vec<(usize, usize)> = (level.graph.wires.iter())
        .filter_map(|w| Some((*index.get(&w.from.node)?, *index.get(&w.to.node)?)))
        .collect();
    let mut depth = vec![0; nodes.len()];
    for _ in 0..nodes.len() {
        let mut moved = false;
        for &(a, b) in &wires {
            if depth[a] <= depth[b] {
                depth[a] = depth[b] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    depth
}

/// How far right each placed node moves because one before it has grown:
/// `closed` is each node's size with its vectors and colours closed, and
/// `was` its width when it was placed. A node beside the one that grew
/// moves with everything further right, so that columns stay whole.
/// Nothing else moves: where people put nodes is up to them (Sylvain,
/// 2026-12-28).
fn shifts(at: &[Option<Pos2>], closed: &[Vec2], was: &[f32]) -> Vec<f32> {
    let mut order: Vec<(usize, Pos2)> = (at.iter().enumerate())
        .filter_map(|(i, p)| Some((i, (*p)?)))
        .collect();
    order.sort_by(|a, b| a.1.x.total_cmp(&b.1.x).then(a.0.cmp(&b.0)));
    let mut out = vec![0.; at.len()];
    let mut by = 0_f32;
    // The nodes passed that have grown.
    let mut grown: Vec<(usize, Pos2)> = Vec::new();
    for &(i, p) in &order {
        for &(g, q) in &grown {
            let beside = p.y < q.y + closed[g].y && q.y < p.y + closed[i].y;
            let room = p.x - (q.x + was[g]);
            if beside && room >= 0. {
                let end = q.x + out[g] + closed[g].x;
                by = by.max(end + room.min(ROOM) - p.x);
            }
        }
        out[i] = by;
        if closed[i].x > was[i] + GROWN {
            grown.push((i, p));
        }
    }
    out
}

/// Where each node sits: where the graph puts it; a group's two ends on
/// either side of what it holds; any other node in columns by its distance
/// from the end, below the placed ones.
pub(crate) fn places(level: &GraphLevel, sizes: &[Vec2], closed: &[Vec2]) -> Vec<Pos2> {
    let nodes = &level.graph.nodes;
    let mut at: Vec<Option<Pos2>> = nodes
        .iter()
        .map(|n| level.places.get(&n.key))
        .map(|p| p.map(|[x, y]| Pos2::new(*x as f32, *y as f32)))
        .collect();
    let was: Vec<f32> = (nodes.iter())
        .map(|n| {
            level
                .placed_widths
                .get(&n.key)
                .map_or(NODE_W, |w| *w as f32)
        })
        .collect();
    let by = shifts(&at, closed, &was);
    for (at, by) in at.iter_mut().zip(by) {
        if let Some(at) = at {
            at.x += by;
        }
    }
    let bounds = |at: &[Option<Pos2>]| {
        let mut all = Rect::NOTHING;
        for (p, size) in at.iter().zip(sizes) {
            if let Some(p) = p {
                all = all.union(Rect::from_min_size(*p, *size));
            }
        }
        all.is_finite().then_some(all)
    };
    let placed = bounds(&at);
    let origin = placed.map_or(Pos2::ZERO, |r| r.left_bottom() + egui::vec2(0., GAP_Y));
    let depth = depths(level);
    let free = |i: &usize| at[*i].is_none() && !is_end(level, &nodes[*i]);
    let left: Vec<usize> = (0..nodes.len()).filter(free).collect();
    let deepest = left.iter().map(|&i| depth[i]).max().unwrap_or(0);
    let mut below = vec![0.; deepest + 1];
    let widest = sizes.iter().fold(NODE_W, |w, s| w.max(s.x));
    for i in left {
        let d = depth[i];
        let x = (deepest - d) as f32 * (widest + GAP_X);
        at[i] = Some(origin + egui::vec2(x, below[d]));
        below[d] += sizes[i].y + GAP_Y;
    }
    let held = bounds(&at).unwrap_or(Rect::from_min_size(Pos2::ZERO, egui::Vec2::ZERO));
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| is_end(level, n)) {
        let y = held.center().y - sizes[i].y / 2.;
        let x = if n.key.to_string() == INPUT_KEY {
            held.left() - GAP_X - sizes[i].x
        } else {
            held.right() + GAP_X
        };
        at[i] = Some(Pos2::new(x, y));
    }
    at.into_iter().map(Option::unwrap_or_default).collect()
}

#[cfg(test)]
#[path = "material_places_tests.rs"]
mod tests;
