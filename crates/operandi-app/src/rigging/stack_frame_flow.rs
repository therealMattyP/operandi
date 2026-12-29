//! An unfolded Mesh Stack follows its rig page's flow (NG-465, NG-212h;
//! Sylvain's QA, 2026-12-21, after the mockup): its nodes are laid out
//! along the page's flow, drawn compact when the page is compact or runs
//! down (their ports then sit on the edges facing their wires, NG-77),
//! and arranged again whenever the frame opens or the page is arranged.
//!
//! The stack keeps one set of places (`MeshStack::layout`, shared with
//! its tab), read as **along / across the flow**: on a page flowing
//! right they're the tab's own x and y; on a page flowing down x and y
//! swap, so the chain that reads left to right in its tab reads top to
//! bottom in the frame.

use super::stack_canvas::box_size;
use super::stack_frames::{
    Frame, frame_banks_for, frame_geometry, rig_compact_size, rig_expanded_size,
};
use crate::node_canvas::model::{CanvasModel, Display};
use crate::*;
use eframe::egui::{Pos2, Vec2, pos2, vec2};
use operandi_core::rig_schematic::Node;
use operandi_core::rigging::graph_group_arrange::{Shape, Sizes, flow_layout};
use operandi_core::rigging::graph_groups;
use operandi_core::schematic_layout::{Metrics, compact_size, expanded_size};
use operandi_core::schematic_pages::PageId;
use operandi_core::stack_level::{self, StackGraph, StackNode, StackPort};

/// How a rig page draws the stacks it unfolds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FrameFlow {
    /// The page flows down.
    pub(crate) vertical: bool,
    /// The page draws its nodes compact (NG-75).
    pub(crate) compact: bool,
}

impl FrameFlow {
    /// A stack place (along, across) as a point on the page before the
    /// frame's offset, and back: the axes swap when the flow runs down.
    pub(crate) fn turn(self, p: Pos2) -> Pos2 {
        if self.vertical { pos2(p.y, p.x) } else { p }
    }

    /// The frame's nodes are drawn compact.
    fn compact_boxes(self) -> bool {
        self.vertical || self.compact
    }
}

/// The `[width, height]` stack node `n` is drawn at inside a frame: its
/// tab's size, or a rig node's compact size for its ports (NG-75, NG-91).
pub(super) fn inner_size(n: &StackNode, flow: FrameFlow) -> [f32; 2] {
    if !flow.compact_boxes() {
        return box_size(n);
    }
    let names = |list: &[StackPort]| list.iter().map(|p| p.name.clone()).collect();
    let node = Node {
        key: n.key.clone(),
        label: n.label.clone(),
        id: 0,
        piece: false,
        kind: None,
        detail: None,
        inputs: names(&n.inputs),
        outputs: names(&n.outputs),
        broken: false,
        column: 1,
        value_w: 0.,
        composed: Vec::new(),
    };
    // Its whole title after its icon, in both flows (NG-75a).
    compact_size(&node, flow.vertical)
}

/// The stack's boxes laid along the flow: places turned, sized and drawn
/// compact when the page is.
pub(super) fn shape_inner(model: &mut CanvasModel, g: &StackGraph, flow: FrameFlow) {
    for b in &mut model.boxes {
        let Some(n) = g.node(&b.id.0) else {
            continue;
        };
        let at = flow.turn(pos2(b.rect[0], b.rect[1]));
        let [w, h] = inner_size(n, flow);
        b.rect = [at.x, at.y, w, h];
        if flow.compact_boxes() {
            b.display = Display::Compact;
            b.header_h = h;
        }
    }
    for p in model.wires.iter_mut().flat_map(|w| &mut w.elbows) {
        let at = flow.turn(pos2(p[0], p[1]));
        *p = [at.x, at.y];
    }
}

/// The frame's inside laid out along the flow (NG-212, NG-212f, at the
/// safe zone `safe`): places as the stack keeps them, `[along, across]`,
/// and the content's size on the page. Linked meshes aren't in the frame
/// (they come in through its bank), so they aren't placed.
pub(super) fn inside_plan(
    g: &StackGraph,
    flow: FrameFlow,
    safe: f32,
) -> (Vec<(String, [f32; 2])>, Vec2) {
    let held: Vec<&StackNode> = g.nodes.iter().filter(|n| n.role != "item").collect();
    let keys: Vec<String> = held.iter().map(|n| n.key.clone()).collect();
    let sizes: Sizes = held
        .iter()
        .map(|n| (n.key.clone(), inner_size(n, flow)))
        .collect();
    let edges: Vec<(String, String)> = g
        .wires
        .iter()
        .map(|w| (w.from.clone(), w.to.clone()))
        .collect();
    let shape = Shape {
        vertical: flow.vertical,
        compact: flow.compact,
        safe: Some(safe),
        buttons: false,
    };
    let places = flow_layout(&keys, &edges, &sizes, shape, &Metrics::default());
    let mut size = Vec2::ZERO;
    let mut out = Vec::with_capacity(places.len());
    for (k, p) in places {
        let p = [p[0].round(), p[1].round()];
        let [w, h] = sizes.get(&k).copied().unwrap_or_default();
        let corner = flow.turn(pos2(p[0], p[1]));
        size = size.max(vec2(corner.x + w, corner.y + h));
        out.push((k, p));
    }
    (out, size)
}

/// One ` sizes:` entry, `key@w/h` in whole page units.
fn size_entry(key: &str, [w, h]: [f32; 2]) -> String {
    format!("{key}@{}/{}", w.round(), h.round())
}

/// `operandi.meshStack.place item:<item> place:{...} forget:{...}`: the
/// nodes laid out afresh, their wires' elbows cleared (NG-135c).
pub(super) fn place_line(item: u64, places: &[(String, [f32; 2])]) -> String {
    let list: Vec<String> = places
        .iter()
        .map(|(k, p)| format!("{k}@{}/{}", p[0], p[1]))
        .collect();
    let keys: Vec<&str> = places.iter().map(|(k, _)| k.as_str()).collect();
    format!(
        "operandi.meshStack.place item:{item} place:{{{}}} forget:{{{}}}",
        list.join(","),
        keys.join(",")
    )
}

/// The size a frame takes round content of `content` with banks for
/// `names` (upstream, downstream), on a page drawn as `flow` says.
pub(super) fn frame_size(names: &[Vec<String>; 2], content: Vec2, flow: FrameFlow) -> Vec2 {
    let (banks, busiest) = frame_banks_for(names, flow.vertical);
    // From the node's corner: the title chip's room included.
    frame_geometry(Pos2::ZERO, content, &banks, busiest, flow.vertical)
        .0
        .max
        .to_vec2()
}

impl Operandi {
    /// How the rig page shown draws its unfolded stacks.
    pub(crate) fn frame_flow(&self) -> FrameFlow {
        FrameFlow {
            vertical: self.schematic_vertical(),
            compact: self.schematic_compact(),
        }
    }

    /// Before the rig page is arranged as `flow` says: each unfolded
    /// stack's inside arranged along it, and the frames' sizes for
    /// Arrange (` sizes:{item:3@w/h,...}`), so each goes as one block
    /// (NG-212h, the mockup's Arrange).
    pub(super) fn frames_for_arrange(&self, flow: FrameFlow) -> (Vec<String>, String) {
        let safe = f32::from(self.ui_preferences.arrange_safe_zone);
        let mut lines = Vec::new();
        let mut sizes = Vec::new();
        for f in &self.schematic.frames {
            let (places, content) = inside_plan(&f.graph, flow, safe);
            if !places.is_empty() {
                lines.push(place_line(f.item, &places));
            }
            let size = frame_size(&f.names, content, flow);
            sizes.push(size_entry(&stack_level::item_key(f.item), [size.x, size.y]));
        }
        sizes.extend(self.folded_stack_sizes(flow));
        sizes.extend(self.closed_group_sizes(flow));
        let arg = if sizes.is_empty() {
            String::new()
        } else {
            format!(" sizes:{{{}}}", sizes.join(","))
        };
        (lines, arg)
    }

    /// Nodes carrying a folded stack are wider than core sizes them
    /// (their ▸, step count and go-in square, NG-75a): their sizes for
    /// Arrange, so it makes room for what is drawn, compact or expanded.
    fn folded_stack_sizes(&self, flow: FrameFlow) -> Vec<String> {
        let Some(view) = self.schematic.shown_page_view() else {
            return Vec::new();
        };
        let m = Metrics::default();
        let scene = &self.editor.scene;
        view.schematic
            .nodes
            .iter()
            .filter(|n| !n.piece && !self.schematic.frames.iter().any(|f| f.item == n.id))
            .filter_map(|n| {
                let (drawn, core) = if flow.compact {
                    (
                        rig_compact_size(scene, n, flow.vertical),
                        compact_size(n, flow.vertical),
                    )
                } else {
                    (rig_expanded_size(scene, n, &m), expanded_size(n, &m))
                };
                (drawn != core).then(|| size_entry(&n.key, drawn))
            })
            .collect()
    }

    /// Closed groups are drawn like nodes (Node graph 1.11): their sizes
    /// for Arrange, so each goes as one node-sized block instead of its
    /// open frame's.
    fn closed_group_sizes(&self, flow: FrameFlow) -> Vec<String> {
        let Some((PageId::Saved(ws), view)) = self.schematic.shown_page() else {
            return Vec::new();
        };
        let scene = &self.editor.scene;
        graph_groups::groups(scene)
            .iter()
            .filter(|g| g.closed.contains(&ws) && self.schematic.inside != Some(g.id))
            .map(|g| {
                let p = graph_groups::ports(scene, &view.schematic, g.id);
                let size = super::schematic_groups::closed_size(g, &p, flow.vertical);
                size_entry(&graph_groups::group_key(g.id), [size.x, size.y])
            })
            .collect()
    }

    /// The edited stack's inside arranged along the page's flow (Arrange
    /// while a stack is being edited in place: its frame stays put).
    pub(super) fn frame_arrange_line(&self) -> Option<String> {
        let item = self.schematic.frame.item?;
        let f: &Frame = self.schematic.frames.iter().find(|f| f.item == item)?;
        let safe = f32::from(self.ui_preferences.arrange_safe_zone);
        let (places, _) = inside_plan(&f.graph, self.frame_flow(), safe);
        (!places.is_empty()).then(|| place_line(item, &places))
    }
}
