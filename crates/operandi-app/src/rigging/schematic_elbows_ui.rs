//! Wire elbows on the rig Schematic (node graph 1.8, NG-135c, NG-184b):
//! a wire's saved elbows drawn on it, a double-click on a wire adds one
//! and a double-click on an elbow removes it, an elbow drags, and a
//! clicked elbow goes with Delete. Elbows move with a moved node only
//! when both of the wire's ends move together. Every change is one undo
//! step by `operandi.graph.wireElbows`, layout only.

use operandi_core::Scene;
use operandi_core::rigging::graph_ports;
use operandi_core::rigging::schematic_elbows::{self, wire_key};
use operandi_core::schematic_pages::{PageId, PageView};

use super::schematic_canvas::RigModel;
use super::schematic_ui::WireSelection;
use crate::Operandi;
use crate::node_canvas::elbow_edit::{ElbowEdit, elbow_edit};
use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::model::{PortRef, Wire};
use crate::node_canvas::view::Transform;

/// How far apart two ends' moves may be and still count as one move,
/// in page units: rounding of saved places.
const SAME_MOVE: f32 = 0.5;

/// A canvas wire's [`wire_key`]: its output end and its input end.
/// On a closed composed port, by the part it ends on (`RigModel::landed`).
pub(super) fn key_of(built: &RigModel, w: &Wire) -> String {
    let landed = built.landed.get(&w.id).cloned();
    landed.unwrap_or_else(|| key_between(&w.from, &w.to))
}

/// The [`wire_key`] of a wire between two canvas ports.
pub(super) fn key_between(from: &PortRef, to: &PortRef) -> String {
    wire_key(&from.node.0, &from.port, &to.node.0, &to.port)
}

pub(super) use operandi_core::rigging::schematic_elbows::elbows_line;

/// The page's saved workspace, where elbows live.
fn saved(page: PageId) -> Option<u64> {
    match page {
        PageId::Saved(ws) => Some(ws),
        _ => None,
    }
}

/// Lines clearing the elbows of rig wires Delete removes: the selected
/// `wires` and every wire touching one of `nodes`.
pub(super) fn delete_clears(
    scene: &Scene,
    page: PageId,
    view: &PageView,
    gone: (&[WireSelection], &[String]),
) -> Vec<String> {
    operandi_core::rigging::graph_delete::elbow_clears(scene, page, view, gone)
}

/// Lines clearing the elbows of canvas wires `ids` (a cut).
pub(super) fn cut_clears(built: &RigModel, ids: &[usize]) -> Vec<String> {
    let Some(ws) = built.elbow_ws else {
        return vec![];
    };
    ids.iter()
        .filter_map(|i| built.model.wires.get(*i))
        .filter(|w| !w.elbows.is_empty())
        .map(|w| elbows_line(ws, &key_of(built, w), &[]))
        .collect()
}

/// Lines moving the elbows of wires whose two ends both moved by the
/// same amount: `places` are the moved nodes' new corners.
pub(super) fn move_lines(
    scene: &Scene,
    page: PageId,
    view: &PageView,
    places: &[(String, [f32; 2])],
) -> Vec<String> {
    let Some(w) =
        saved(page).and_then(|ws| scene.animation.rig.workspaces.iter().find(|w| w.id == ws))
    else {
        return vec![];
    };
    let delta = |key: &str| {
        let (_, to) = places.iter().find(|(k, _)| k == key)?;
        let from = view.positions.get(key).copied().or_else(|| {
            let (id, n) = graph_ports::parse_key(key)?;
            let p = graph_ports::ports(scene).iter().find(|p| p.id == id)?;
            p.instances.get(n).map(|i| [i.x, i.y])
        })?;
        Some([to[0] - from[0], to[1] - from[1]])
    };
    let mut out = vec![];
    for e in &w.elbows {
        let Some((a, _, b, _)) = schematic_elbows::parse_wire_key(&e.wire) else {
            continue;
        };
        let (Some(da), Some(db)) = (delta(a), delta(b)) else {
            continue;
        };
        let same = (da[0] - db[0]).abs() < SAME_MOVE && (da[1] - db[1]).abs() < SAME_MOVE;
        if !same || da == [0., 0.] {
            continue;
        }
        let moved: Vec<[f32; 2]> = e
            .points
            .iter()
            .map(|p| [p[0] + da[0], p[1] + da[1]])
            .collect();
        out.push(elbows_line(w.id, &e.wire, &moved));
    }
    out
}

impl Operandi {
    /// Puts each wire's saved elbows on it, and marks the selected one.
    pub(super) fn schematic_elbow_fill(&mut self, page: PageId, built: &mut RigModel) {
        built.elbow_ws = saved(page);
        let Some(ws) = built.elbow_ws else {
            return;
        };
        let scene = &self.editor.scene;
        let picked = self.schematic.selected_elbow.clone();
        let mut found = false;
        for w in &mut built.model.wires {
            // An unfolded stack's own wires keep theirs with the stack.
            if super::stack_elbows::is_stacks(&w.id) {
                continue;
            }
            let key = key_between(&w.from, &w.to);
            w.elbows = schematic_elbows::elbows(scene, ws, &key).to_vec();
            if let Some((k, i)) = &picked
                && *k == key
                && *i < w.elbows.len()
            {
                w.selected_elbow = Some(*i);
                found = true;
            }
        }
        if !found {
            self.schematic.selected_elbow = None;
        }
    }

    /// An elbow's gestures (NG-184b); true for an event handled here.
    pub(super) fn schematic_elbow_event(
        &mut self,
        event: &CanvasEvent,
        built: &RigModel,
        (t, pointer): (Transform, Option<eframe::egui::Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        let Some(ws) = built.elbow_ws else {
            return false;
        };
        let saved = |w: &Wire| (key_of(built, w), w.elbows.clone());
        let wires = &built.model.wires;
        let edit = elbow_edit(
            event,
            &mut self.schematic.selected_elbow,
            pointer.map(|p| t.to_page(p)),
            |id| wires.iter().find(|w| w.id == id).map(saved),
            |key| {
                let w = wires.iter().find(|w| key_of(built, w) == key)?;
                Some(w.elbows.clone())
            },
        );
        if let ElbowEdit::Set(key, points) = &edit {
            lines.push(elbows_line(ws, key, points));
        }
        edit != ElbowEdit::None
    }
}
