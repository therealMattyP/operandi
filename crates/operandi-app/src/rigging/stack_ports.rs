//! Value ports on a Mesh Stack graph (node graph plan 4.10 and 6.1;
//! NG-288b..288d). A step node has **+ IN** and **+ OUT**, an item node
//! **+ OUT** only; each opens the rig's channel menu, scoped to the step's
//! values or the item's channels, and maps the picked one
//! (`operandi.graph.map level:stack:<mesh> …`). A wire let go on a "+"
//! opens the same menu and wires the picked value. The ✕ beside an
//! unwired value port unmaps it. Every gesture is one undo step.

use super::schematic_channel_pick::{ChannelPick, StackScope};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{CanvasModel, Port, PortDrag, PortRef, Side};
use crate::*;
use operandi_core::rigging::rig_node_maps;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level::{self, StackGraph, StackNode};
use operandi_core::stack_values;

/// The rig's own graph, worked out only when a stack level first needs it.
pub(super) type RigView = std::cell::OnceCell<operandi_core::rig_schematic::Schematic>;

/// Which sides of `n` have a "+": a step both; the items that feed it are
/// ports of the left column (NG-467).
fn add_sides(n: &StackNode) -> &'static [Side] {
    match n.role {
        "step" => &[Side::Input, Side::Output],
        _ => &[],
    }
}

/// The node's "+" buttons, placed by the canvas as on a rig node
/// (NG-115).
pub(super) fn add_ports(n: &StackNode) -> Vec<Port> {
    add_sides(n)
        .iter()
        .map(|&side| Port {
            name: ADD.to_owned(),
            side,
            label: Some(if side == Side::Input { "IN" } else { "OUT" }.to_owned()),
            drag: PortDrag::Hold,
            button: true,
            declared: false,
            ..Port::default()
        })
        .collect()
}

/// Whether a value port can be removed with its ✕: a mapped one with no
/// wire (a wired value shows by its wire, NG-128b).
pub(super) fn removable(g: &StackGraph, n: &StackNode, port: &str, side: Side) -> bool {
    let list = if side == Side::Input {
        &n.inputs
    } else {
        &n.outputs
    };
    let value = list
        .iter()
        .any(|p| p.name == port && stack_values::is_value(p));
    let wired = g.wires.iter().any(|w| {
        if side == Side::Input {
            w.to == n.key && w.to_port == port
        } else {
            w.from == n.key && w.from_port == port
        }
    });
    value && !wired
}

/// Takes the ✕ off value ports the rig wires somewhere this graph doesn't
/// show, such as a step's value driving a locator: unmapping one deletes
/// its wires, and nobody should lose a wire they can't see.
pub(super) fn keep_wired(scene: &Scene, rig: &RigView, g: &StackGraph, model: &mut CanvasModel) {
    let removable = |p: &Port| p.removable;
    if !model.boxes.iter().any(|b| b.ports.iter().any(removable)) {
        return;
    }
    let rig = rig.get_or_init(|| operandi_core::rig_schematic::build(scene));
    for b in &mut model.boxes {
        let Some(n) = g.node(&b.id.0) else { continue };
        for p in b.ports.iter_mut().filter(|p| p.removable) {
            let input = p.side == Side::Input;
            p.removable = stack_values::port_channel(g, n, &p.name)
                .is_none_or(|(item, c)| !rig_node_maps::is_wired(rig, item, &c, input));
        }
    }
}

/// Whether a wire from `a` may end on `b`, two ports of the stack: a value
/// on another node's "+" (its menu then opens, NG-178d), or a connection
/// the stack takes.
pub(super) fn accepts(g: &StackGraph, a: &PortRef, b: &PortRef) -> bool {
    if a.side == b.side || a.node == b.node {
        return false;
    }
    let (out, into) = if a.side == Side::Input {
        (b, a)
    } else {
        (a, b)
    };
    let value = |p: &PortRef| {
        g.node(&p.node.0)
            .and_then(|n| match p.side {
                Side::Input => n.input(&p.port),
                Side::Output => n.output(&p.port),
            })
            .is_some_and(stack_values::is_value)
    };
    match (out.port == ADD, into.port == ADD) {
        (true, true) => false,
        (true, false) => value(into),
        (false, true) => value(out),
        (false, false) => {
            let end = |p: &PortRef| format!("{}.{}", p.node.0, p.port);
            stack_level::connect(g, &end(out), &end(into)).is_ok()
        }
    }
}

/// `g` with the port a wire dragged out of a "+" menu would make on its
/// node, so it is drawn there while dragged (NG-178b).
pub(super) fn show_menu_port(g: &mut StackGraph, scene: &Scene, from: &PortRef) {
    let end = format!("{}.{}", from.node.0, from.port);
    let (out, into) = match from.side {
        Side::Output => (Some(end.as_str()), None),
        Side::Input => (None, Some(end.as_str())),
    };
    stack_values::with_ends(g, scene, out, into);
}

/// The menu for `node`'s side on mesh `mesh`'s level: the item whose
/// channels it lists, and the scope that maps them.
fn scope(g: &StackGraph, node: &StackNode, input: bool) -> Option<(u64, StackScope, Vec<String>)> {
    let level = operandi_core::stack_level::address(g.item);
    let taken = |n: &StackNode| {
        if input { &n.inputs } else { &n.outputs }
            .iter()
            .filter(|p| stack_values::is_value(p))
            .map(|p| p.name.clone())
            .collect::<Vec<_>>()
    };
    if let Some(op) = node
        .key
        .strip_prefix("op:")
        .and_then(|i| i.parse::<u64>().ok())
    {
        let s = StackScope {
            level,
            node: node.key.clone(),
            prefix: Some(format!("op{op}.")),
        };
        return Some((g.item, s, taken(node)));
    }
    let item = node.key.strip_prefix("item:")?.parse::<u64>().ok()?;
    let s = StackScope {
        level,
        node: node.key.clone(),
        prefix: None,
    };
    Some((item, s, taken(node)))
}

fn pick(g: &StackGraph, port: &PortRef, line: Option<String>, at: Pos2) -> Option<ChannelPick> {
    let node = g.node(&port.node.0)?;
    let input = port.side == Side::Input;
    let (item, stack, taken) = scope(g, node, input)?;
    Some(ChannelPick {
        item,
        input,
        line,
        wire: None,
        taken,
        matrix: false,
        at,
        search: String::new(),
        held: false,
        stack: Some(stack),
    })
}

/// A "+" inside an unfolded stack that a rig wire was let go on: the port
/// it is on the rig, and what its menu lists.
pub(super) struct StackPlus {
    /// The "+" of the mesh's own node (a step's values are its channels),
    /// or of the rig item the stack's node stands for.
    pub(super) port: PortRef,
    scope: StackScope,
    taken: Vec<String>,
}

impl Operandi {
    /// The rig "+" that `to` stands for, when it is one inside an unfolded
    /// stack's frame.
    pub(super) fn stack_plus(&self, to: &PortRef) -> Option<StackPlus> {
        let (mesh, key) = super::stack_frames::split(&to.node.0)?;
        if to.port != ADD {
            return None;
        }
        let g = &self.schematic.frames.iter().find(|f| f.item == mesh)?.graph;
        let (item, scope, taken) = scope(g, g.node(key)?, to.side == Side::Input)?;
        Some(StackPlus {
            port: PortRef::new(format!("item:{item}"), ADD, to.side),
            scope,
            taken,
        })
    }

    /// The rig port a value port inside an unfolded stack stands for: a
    /// step's value is its mesh's `op<id>.<key>`.
    pub(super) fn stack_rig_port(&self, p: &PortRef) -> Option<PortRef> {
        let (mesh, key) = super::stack_frames::split(&p.node.0)?;
        let g = &self.schematic.frames.iter().find(|f| f.item == mesh)?.graph;
        let (item, channel) = stack_values::port_channel(g, g.node(key)?, &p.port)?;
        Some(PortRef::new(format!("item:{item}"), channel, p.side))
    }

    /// `event`, with a rig wire's drop on a stack node's "+" taken to the
    /// rig port it stands for, which `plus` then remembers.
    pub(super) fn stack_plus_event(
        &self,
        event: &CanvasEvent,
        plus: &mut Option<StackPlus>,
    ) -> CanvasEvent {
        if let CanvasEvent::WireDropped {
            from,
            lifted,
            drop: WireDrop::Compatible { to },
        } = event
            && !super::stack_frames::in_frame(&from.node.0)
            && let Some(p) = self.stack_plus(to)
        {
            let to = p.port.clone();
            *plus = Some(p);
            return CanvasEvent::WireDropped {
                from: from.clone(),
                lifted: lifted.clone(),
                drop: WireDrop::Compatible { to },
            };
        }
        event.clone()
    }

    /// Narrows the menu a drop on `plus` opened to that node: a step lists
    /// its own values, wired as the mesh's `op<id>.<key>` (NG-288b).
    pub(super) fn stack_plus_scope(&mut self, plus: Option<StackPlus>) {
        let (Some(plus), Some(pick)) = (plus, &mut self.schematic.pick) else {
            return;
        };
        if let (Some(prefix), Some(line)) = (&plus.scope.prefix, &mut pick.line) {
            *line = line.replace("{}", &format!("{prefix}{{}}"));
            pick.taken = plus.taken;
            pick.stack = Some(plus.scope);
        }
    }

    /// A click on a stack node's "+" opens its channel menu with no wire
    /// (NG-288c). Returns whether it did, or the menu is open.
    pub(super) fn stack_add_clicked(&mut self, g: &StackGraph, hits: &Hits, at: Pos2) -> bool {
        if self.schematic.pick.is_some() {
            return true;
        }
        let Some(port) = hits.port.as_ref().filter(|p| p.port == ADD) else {
            return false;
        };
        self.schematic.pick = pick(g, port, None, at);
        self.schematic.pick.is_some()
    }

    /// A press on a "+" opens the menu at once, the button held: letting
    /// go over a row picks it (as on the rig, NG-178).
    pub(super) fn stack_add_pressed(
        &mut self,
        g: &StackGraph,
        shown: &crate::node_canvas::canvas::CanvasOutput,
    ) {
        let pressed = shown.response.ctx.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.press_origin())
                .flatten()
        });
        let Some(at) = pressed.filter(|p| shown.response.rect.contains(*p)) else {
            return;
        };
        if self.schematic.pick.is_none()
            && self.stack_add_clicked(g, &shown.hover, at)
            && let Some(pick) = &mut self.schematic.pick
        {
            pick.held = true;
        }
    }

    /// A wire let go on a "+": the menu opens and wires the picked value
    /// (NG-288c). Returns whether the drop was on a "+".
    pub(super) fn stack_add_dropped(
        &mut self,
        g: &StackGraph,
        level: &str,
        from: &PortRef,
        to: &PortRef,
    ) -> bool {
        let (plus, other) = if to.port == ADD {
            (to, from)
        } else if from.port == ADD {
            (from, to)
        } else {
            return false;
        };
        // The wire runs from an output into an input, whichever end the
        // drag started at.
        let end = |p: &PortRef, port: &str| format!("{}.{port}", p.node.0);
        let line = if plus.side == Side::Input {
            format!(
                "operandi.graph.connect level:{level} from:{} to:{}",
                end(other, &other.port),
                end(plus, "{}")
            )
        } else {
            format!(
                "operandi.graph.connect level:{level} from:{} to:{}",
                end(plus, "{}"),
                end(other, &other.port)
            )
        };
        let at = self.schematic.stack.shell.pointer;
        self.schematic.pick = pick(g, plus, Some(line), at);
        true
    }

    /// The ✕ beside an unwired value port: unmapped, one undo step.
    pub(super) fn stack_remove_port(level: &str, port: &PortRef) -> String {
        format!(
            "operandi.graph.map level:{level} node:{} channel:{{{}}} as:none side:{}",
            port.node.0,
            port.port,
            port.side.word()
        )
    }

    /// Draws the open channel menu on a stack level; a pick returns its
    /// line.
    pub(super) fn stack_channel_menu(&mut self, ui: &Ui) -> Vec<String> {
        let mut lines = Vec::new();
        if self.schematic.pick.is_some() {
            self.schematic_channel_menu(ui, None, &mut lines);
        }
        lines
    }

    /// A wire dragged out of a "+" menu let go on the stack level: on a
    /// port or another "+", what a wire drawn there does (NG-178b).
    /// Returns whether something was done, so the menu closes.
    pub(super) fn stack_drop_menu_wire(
        &mut self,
        over_menu: bool,
        pointer: Option<Pos2>,
        lines: &mut Vec<String>,
    ) -> bool {
        let wire = self.schematic.menu_wire.take();
        let target = self.schematic.wire_target.take();
        // Let go on a port column counts (NG-467), also where the list the
        // wire came from lies over it: the canvas doesn't see the pointer
        // there, so its place comes from the caller.
        let stack = &mut self.schematic.stack;
        if let Some(p) = pointer {
            stack.shell.pointer = p;
        }
        let at = stack.shell.pointer;
        let on_column = stack.columns.as_ref().is_some_and(|c| c.at(at).is_some());
        let Some(wire) = wire.filter(|_| on_column || !over_menu) else {
            return false;
        };
        let Some(item) = self.schematic.stack.item else {
            return false;
        };
        let Ok(mut g) = stack_level::build(&self.editor, item) else {
            return false;
        };
        show_menu_port(&mut g, &self.editor.scene, &wire.from);
        let drop = match target {
            Some(to) => WireDrop::Compatible { to },
            None if on_column => WireDrop::Empty,
            None => return false,
        };
        let event = CanvasEvent::WireDropped {
            from: wire.from,
            lifted: None,
            drop,
        };
        self.stack_event(&g, &stack_level::address(item), item, event, lines);
        true
    }
}
