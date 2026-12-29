//! A wire dragged out of the "+" channel menu (Sylvain, 2026-12-15): each
//! channel in the menu has its own port dot; dragging from it draws a
//! wire, the canvas lights up the ports that can take it, and letting go
//! on one links the channel to it in one undo step. Let go on another
//! node's "+" and that node's menu opens to pick the other end. While it is
//! dragged the node shows the port letting go would make, and the wire
//! leaves from there (NG-178b).

use crate::node_canvas::canvas::CanvasOutput;
use crate::node_canvas::events::WireDrop;
use crate::node_canvas::model::{PortRef, Side};
use crate::*;
use operandi_core::rig_schematic::Schematic;
use operandi_core::rigging::schematic_pages::PageView;
use operandi_core::schematic_layout::ADD;

/// The wire being dragged from a menu channel.
#[derive(Clone, Debug)]
pub(crate) struct MenuWire {
    /// The channel as a port of its item's node (it may not be on the
    /// node yet): an output from the OUT menu, an input from the IN menu.
    pub(crate) from: PortRef,
    /// Where it leaves from, on screen, and which way: the port shown on
    /// the node, or the menu row's dot until the canvas has drawn it.
    pub(crate) start: Pos2,
    pub(crate) out: Vec2,
}

impl MenuWire {
    /// A wire from `from`'s row dot at `start`.
    pub(super) fn new(from: PortRef, start: Pos2) -> Self {
        let x = if from.side == Side::Output { 1. } else { -1. };
        let out = vec2(x, 0.);
        Self { from, start, out }
    }

    /// `view` with the wire's channel as a port of its node, where mapping
    /// it would put it (after the ports already on that side), so the node
    /// is laid out with it while the wire is dragged.
    pub(super) fn shown_in(&self, view: &PageView) -> PageView {
        let mut view = view.clone();
        let nodes = &mut view.schematic.nodes;
        if let Some(n) = nodes.iter_mut().find(|n| n.key == self.from.node.0) {
            let list = if self.from.side == Side::Input {
                &mut n.inputs
            } else {
                &mut n.outputs
            };
            if !list.contains(&self.from.port) {
                let at = list.iter().position(|p| p == ADD).unwrap_or(list.len());
                list.insert(at, self.from.port.clone());
            }
        }
        view
    }
}

/// How far a wire's ends bend out along the flow, in points.
const WIRE_BEND: f32 = 60.;
/// The dragged wire's width, in points.
const WIRE_WIDTH: f32 = 2.;

impl Operandi {
    /// The wire dragged from a menu starts at the port the canvas drew for
    /// it, and would end on the port under the pointer.
    pub(super) fn schematic_track_menu_wire(&mut self, shown: &CanvasOutput) {
        if let (Some(w), Some((at, out))) = (&mut self.schematic.menu_wire, shown.outside_start) {
            (w.start, w.out) = (at, out);
        }
        self.schematic.wire_target = self
            .schematic
            .menu_wire
            .as_ref()
            .and_then(|w| wire_target(w, shown.hover.port.as_ref()));
    }

    /// Draws the wire from its port to the pointer, over everything.
    pub(super) fn schematic_paint_menu_wire(&self, ui: &Ui) {
        let (Some(wire), Some(to)) = (
            &self.schematic.menu_wire,
            ui.input(|i| i.pointer.latest_pos()),
        ) else {
            return;
        };
        let bend = wire.out * WIRE_BEND;
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("schematic-menu-wire"),
        ));
        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [wire.start, wire.start + bend, to - bend, to],
            false,
            Color32::TRANSPARENT,
            egui::Stroke::new(WIRE_WIDTH, ui.visuals().strong_text_color()),
        ));
    }

    /// The wire was let go: on a port that can take it, the link is made
    /// (or, on "+", that node's menu opens). Let go on empty space it
    /// changes nothing, and makes no nodegraph port (NG-178b). Returns
    /// whether something was done, so the menu it came from closes.
    pub(super) fn schematic_drop_menu_wire(
        &mut self,
        model: &Schematic,
        over_menu: bool,
        pointer: Option<Pos2>,
        lines: &mut Vec<String>,
    ) -> bool {
        let wire = self.schematic.menu_wire.take();
        let target = self.schematic.wire_target.take();
        let (Some(wire), Some(to), false) = (wire, target, over_menu) else {
            return false;
        };
        let mut wire = wire;
        if let Some((stack, _)) = super::stack_frames::split(&wire.from.node.0) {
            // Within its stack's frame, a wire of the stack.
            if super::stack_frames::split(&to.node.0).is_some_and(|(s, _)| s == stack) {
                if let Some(p) = pointer {
                    self.schematic.frame.shell.pointer = p;
                }
                let drop = WireDrop::Compatible { to };
                return self.stack_frames_wire(&wire.from, None, &drop, lines);
            }
            // Out to the rig, one of its mesh's (or item's) channel.
            let Some(from) = self.stack_rig_port(&wire.from) else {
                return false;
            };
            wire.from = from;
        }
        let plus = self.stack_plus(&to);
        let to = plus.as_ref().map_or(to, |p| p.port.clone());
        let (a, b) = (&wire.from, &to);
        if wire.from.side == Side::Output {
            self.schematic_drop(
                model, &a.node.0, &a.port, &b.node.0, &b.port, pointer, lines,
            );
        } else {
            self.schematic_drop(
                model, &b.node.0, &b.port, &a.node.0, &a.port, pointer, lines,
            );
        }
        self.stack_plus_scope(plus);
        true
    }
}

/// The port the dragged wire would end on: one on the other side, on
/// another node.
fn wire_target(wire: &MenuWire, hover: Option<&PortRef>) -> Option<PortRef> {
    hover
        .filter(|t| t.side != wire.from.side && t.node != wire.from.node)
        .cloned()
}
