//! What Delete does to selected nodes (Sylvain, 2026-12-17): a node that
//! references an item leaves the current page only, with the wires it
//! has, and the item stays in the scene; any other node is deleted for
//! good with all it holds: a rig piece is removed from the rig, a group
//! goes with everything inside it (its pieces deleted, its groups
//! ungrouped, its items off the page).

use std::collections::BTreeSet;

use crate::Scene;
use crate::rig_schematic::{Wire, driver_projection};
use crate::rigging::{graph_groups, schematic_elbows};
use crate::schematic_pages::{PageId, PageView};

/// A selected rig wire: its piece and the port deleting it edits.
pub type WireSelection = (u64, String);

/// The lines Delete runs for `nodes`, and what it did.
#[derive(Debug, Default, PartialEq)]
pub struct NodeDelete {
    /// Item nodes to take off the current page (the items stay).
    pub off_page: Vec<String>,
    /// Every selected item node, whose wires Delete removes (on the
    /// Unplaced page too, where the node itself can't be taken off).
    pub items: Vec<String>,
    /// Groups to dissolve, innermost first.
    pub groups: Vec<u64>,
    /// Rig pieces to delete.
    pub pieces: Vec<u64>,
    /// Notes to delete (NG-184c).
    pub notes: Vec<u64>,
}

/// The groups `id` holds at any depth, and itself, innermost first.
fn nested(scene: &Scene, id: u64) -> Vec<u64> {
    let mut all: Vec<u64> = graph_groups::groups(scene)
        .iter()
        .filter(|g| {
            g.id == id
                || graph_groups::ancestors(scene, &graph_groups::group_key(g.id)).contains(&id)
        })
        .map(|g| g.id)
        .collect();
    let depth = |g: &u64| graph_groups::ancestors(scene, &graph_groups::group_key(*g)).len();
    all.sort_by_key(|g| std::cmp::Reverse(depth(g)));
    all
}

/// Sorts `nodes` into what Delete takes off the page and what it deletes.
pub fn plan(scene: &Scene, page: PageId, nodes: &[String]) -> NodeDelete {
    let mut out = NodeDelete::default();
    let mut keys: Vec<String> = vec![];
    for k in nodes {
        match graph_groups::parse_key(k) {
            Some(id) => {
                for g in nested(scene, id) {
                    if !out.groups.contains(&g) {
                        out.groups.push(g);
                        if let Some(group) = graph_groups::group(scene, g) {
                            keys.extend(group.members.iter().cloned());
                        }
                    }
                }
            }
            None => keys.push(k.clone()),
        }
    }
    let mut seen = BTreeSet::new();
    for k in keys.into_iter().filter(|k| seen.insert(k.clone())) {
        if let Some(id) = k.strip_prefix("piece:").and_then(|id| id.parse().ok()) {
            out.pieces.push(id);
            continue;
        }
        if let Some(id) = crate::rigging::schematic_notes::parse_key(&k) {
            out.notes.push(id);
            continue;
        }
        out.items.push(k.clone());
        // The Unplaced page shows pieces with their items; taking an item
        // off it would only save it as a new page.
        if page != PageId::Unplaced {
            out.off_page.push(k);
        }
    }
    out
}

/// The wires Delete removes with the item nodes in `plan`: every wire to
/// or from them on the page, except locked ones (Q5) and those of pieces
/// deleted anyway.
pub fn item_wires(plan: &NodeDelete, wires: &[Wire]) -> Vec<WireSelection> {
    let mut out: Vec<WireSelection> = vec![];
    for w in wires {
        let touches = plan.items.iter().any(|k| *k == w.from || *k == w.to);
        if !touches || w.locked || plan.pieces.contains(&w.piece) {
            continue;
        }
        if let Some(key) = wire_selection(w)
            && !out.contains(&key)
        {
            out.push(key);
        }
    }
    out
}

/// What selecting rig wire `w` selects: its piece and the port deleting
/// it edits; `None` for a kit driver's wire, which selects nothing.
pub fn wire_selection(w: &Wire) -> Option<WireSelection> {
    let kit =
        driver_projection::parse(&w.from).is_some() || driver_projection::parse(&w.to).is_some();
    let port = if w.from.starts_with("piece:") {
        "out".to_owned()
    } else {
        w.to_port.clone()
    };
    (!kit).then_some((w.piece, port))
}

impl NodeDelete {
    /// The command lines, groups first so no group names a deleted piece;
    /// the page removal comes back separately (it needs the page saved).
    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .groups
            .iter()
            .map(|g| format!("operandi.graph.ungroup group:{g}"))
            .collect();
        out.extend(
            self.pieces
                .iter()
                .map(|p| format!("operandi.rig.remove piece:{p}")),
        );
        out.extend(
            self.notes
                .iter()
                .map(|n| format!("operandi.graph.noteRemove note:{n}")),
        );
        out
    }
}

/// `operandi.rig.unwire` deleting the wire `(piece, port)` selects.
pub fn unwire_line((piece, port): &WireSelection) -> String {
    format!("operandi.rig.unwire piece:{piece} port:{{{port}}}")
}

/// Lines clearing the elbows of rig wires Delete removes on `page`: the
/// selected `wires` and every wire touching one of `nodes`.
pub fn elbow_clears(
    scene: &Scene,
    page: PageId,
    view: &PageView,
    (wires, nodes): (&[WireSelection], &[String]),
) -> Vec<String> {
    let PageId::Saved(ws) = page else {
        return vec![];
    };
    let gone = |w: &Wire| {
        nodes.contains(&w.from)
            || nodes.contains(&w.to)
            || wire_selection(w).is_some_and(|s| wires.contains(&s))
    };
    view.schematic
        .wires
        .iter()
        .filter(|w| gone(w))
        .map(|w| schematic_elbows::wire_key(&w.from, &w.from_port, &w.to, &w.to_port))
        .filter(|k| !schematic_elbows::elbows(scene, ws, k).is_empty())
        .map(|k| schematic_elbows::elbows_line(ws, &k, &[]))
        .collect()
}
