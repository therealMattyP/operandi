//! Gestures on the Mesh Stacks unfolded on a rig page (NG-465): what
//! lands inside a frame goes to the stack level's own handler with keys
//! and places taken back to the stack's; the frame itself is the mesh's
//! rig node, so moving it, selecting it and its channel wires stay the
//! rig's. Mesh wires between nodes link a mesh into the step field that
//! reads it, as in the stack.

use super::schematic_canvas::RigModel;
use super::stack_canvas::places;
use super::stack_frames::{
    Frame, field_of, frame_of, in_frame, inner_mesh, item_of, on_mark, outer_mesh, owner, split,
};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{BoxId, PortRef, Side};
use crate::node_canvas::view::Transform;
use crate::*;
use eframe::egui::Pos2;
use operandi_core::rigging::schematic_pages::PageId;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level;

/// A port taken back to its stack's own key.
fn port_back(p: &PortRef) -> PortRef {
    let mut p = p.clone();
    if let Some((_, key)) = split(&p.node.0) {
        p.node = BoxId::new(key);
    }
    p
}

/// What the click hit, in the stack's own keys; the frame itself is no
/// node there (empty canvas).
fn hits_back(h: &Hits) -> Hits {
    let mut h = h.clone();
    h.node = h
        .node
        .as_ref()
        .and_then(|n| split(&n.0))
        .map(|(_, k)| BoxId::new(k));
    h.wire = h
        .wire
        .as_ref()
        .and_then(|w| split(w))
        .map(|(_, k)| k.to_owned());
    h.port = h
        .port
        .as_ref()
        .filter(|p| in_frame(&p.node.0))
        .map(port_back);
    h
}

/// The frame a page point is inside, the innermost first.
fn frame_at(frames: &[Frame], at: Pos2) -> Option<u64> {
    frames
        .iter()
        .rev()
        .find(|f| f.rect.contains(at))
        .map(|f| f.item)
}

/// The stack a hit belongs to: a box or wire inside a frame, or the
/// frame's own body (its ports stay the rig's), or empty space inside a
/// frame at page point `at`.
fn hits_owner(frames: &[Frame], h: &Hits, at: Option<Pos2>) -> Option<u64> {
    if let Some(p) = &h.port {
        return split(&p.node.0).map(|(i, _)| i);
    }
    h.node
        .as_ref()
        .and_then(|n| owner(frames, &n.0))
        .or_else(|| h.wire.as_deref().and_then(split).map(|(i, _)| i))
        .or_else(|| {
            let outside = h.node.is_none() && h.wire.is_none();
            at.filter(|_| outside).and_then(|p| frame_at(frames, p))
        })
}

/// A wire's two ends, source first.
fn ends<'a>(from: &'a PortRef, to: &'a PortRef) -> (&'a PortRef, &'a PortRef) {
    if from.side == Side::Input {
        (to, from)
    } else {
        (from, to)
    }
}

/// Whether a wire from `a` to `b` may be drawn: inside one frame the
/// stack decides (as on its level); a mesh's `mesh` output into another
/// mesh's field input links it; between a frame's inside and the rig,
/// never; on the rig, the rig decides as before (always offered).
/// `menu` is the port a wire dragged out of a "+" menu starts at: from a
/// step's menu it may also go out to the rig, where the step's value is a
/// channel of its mesh.
pub(super) fn accepts(frames: &[Frame], menu: Option<&PortRef>, a: &PortRef, b: &PortRef) -> bool {
    if inner_mesh(a) || inner_mesh(b) {
        return false;
    }
    if outer_mesh(a) || outer_mesh(b) {
        let (from, to) = ends(a, b);
        return from.port == super::stack_frames::MESH_OUT
            && outer_mesh(from)
            && outer_mesh(to)
            && from.node != to.node;
    }
    match (split(&a.node.0), split(&b.node.0)) {
        (None, None) => true,
        // A rig wire let go on a "+" opens that node's menu (NG-178d).
        (None, Some(_)) => b.port == ADD,
        (Some(_), None) => a.port == ADD || menu == Some(a),
        (Some((x, _)), Some((y, _))) if x == y => frames
            .iter()
            .find(|f| f.item == x)
            .is_some_and(|f| super::stack_ports::accepts(&f.graph, &port_back(a), &port_back(b))),
        _ => false,
    }
}

/// The line linking or unlinking mesh `from` (a `mesh` output) into the
/// field input `to`.
fn link_line(verb: &str, from: &PortRef, to: &PortRef) -> Option<String> {
    let (step, field) = field_of(&to.port)?;
    let stack = item_of(&to.node.0)?;
    Some(format!(
        "operandi.graph.{verb} level:{} from:{}.mesh to:{step}.{field}",
        stack_level::address(stack),
        from.node.0
    ))
}

impl Operandi {
    /// Runs `f` with the frame's stack state in the stack level's place,
    /// so the stack level's own handlers edit it; their lines run as one
    /// undo step, as on the level.
    fn stack_frame_run(&mut self, item: u64, f: impl FnOnce(&mut Self, &Frame, &mut Vec<String>)) {
        let Some(frame) = self
            .schematic
            .frames
            .iter()
            .find(|f| f.item == item)
            .cloned()
        else {
            return;
        };
        self.schematic.frame.open(item);
        std::mem::swap(&mut self.schematic.stack, &mut self.schematic.frame);
        let mut lines = vec![];
        f(self, &frame, &mut lines);
        self.stack_run(lines);
        std::mem::swap(&mut self.schematic.stack, &mut self.schematic.frame);
    }

    /// Hands a stack event to the stack level's handler for `item`.
    fn stack_frame_event(&mut self, item: u64, event: CanvasEvent) {
        self.stack_frame_run(item, |a, f, lines| {
            let level = stack_level::address(item);
            a.stack_event(&f.graph, &level, item, event, lines);
        });
    }

    /// Rig page point `p` as a point on `item`'s stack page (the frame's
    /// offset taken off, the axes swapped when the page flows down).
    fn stack_frame_back(&self, item: u64, p: Pos2) -> Pos2 {
        self.schematic
            .frames
            .iter()
            .find(|f| f.item == item)
            .map_or(p, |f| f.to_stack(p))
    }

    /// When node `key` of `item`'s frame ends a move at rig corner `to`
    /// past the frame's content: the line moving the frame's corner (the
    /// mesh node) the same way, so the frame grows where the node went
    /// and the others stay put (Sylvain, 2026-12-21), instead of the
    /// frame growing right or down and its content sliding.
    pub(super) fn stack_frame_grow(
        &self,
        item: u64,
        key: &str,
        to: &[f32; 2],
        page: PageId,
    ) -> Option<String> {
        let PageId::Saved(ws) = page else {
            return None;
        };
        let f = self.schematic.frames.iter().find(|f| f.item == item)?;
        let bounds = |moved: bool| {
            f.inner.iter().fold(Rect::NOTHING, |r, (k, b)| {
                let b = if moved && k == key {
                    Rect::from_min_size(Pos2::new(to[0], to[1]), b.size())
                } else {
                    *b
                };
                r.union(b)
            })
        };
        // Measured from where the content sat when the drag began: the
        // frame drawn during it already shows the other nodes in place.
        let (start, size, rect_min) = match self.schematic.frame_held {
            Some(h) if h.item == item => (h.min, h.size, h.rect_min),
            _ => {
                let now = bounds(false);
                (now.min, now.size(), f.rect.min)
            }
        };
        let after = bounds(true);
        // Content smaller than its banks is centred in the frame, so a new
        // size alone would slide it (Sylvain's QA, 2026-12-27).
        let d = after.min - start - (f.lead(after.size()) - f.lead(size));
        if d.length() < 0.5 {
            return None;
        }
        let corner = rect_min - super::stack_frames::chip_offset(f.flow.vertical) + d;
        Some(format!(
            "operandi.rig.schematicPlace workspace:{ws} place:{}@{}/{}",
            stack_level::item_key(item),
            corner.x.round(),
            corner.y.round()
        ))
    }

    /// [`Self::stack_frame_back`] for a corner given as `[x, y]`.
    fn stack_frame_corner(&self, item: u64, to: &[f32; 2]) -> [f32; 2] {
        let p = self.stack_frame_back(item, Pos2::new(to[0], to[1]));
        [p.x, p.y]
    }

    /// A canvas event on a frame's stack, or one that lets the edited
    /// stack go: handled here (true), or left to the rig.
    pub(super) fn stack_frames_events(
        &mut self,
        event: &CanvasEvent,
        built: &RigModel,
        (page, t, at): (PageId, Transform, Option<Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        // Menus a gesture opens in a frame (a "+", the Add browser) open
        // at the pointer, whichever stack is being edited.
        if let Some(p) = at {
            self.schematic.frame.shell.pointer = p;
        }
        match event {
            CanvasEvent::Clicked(h) => {
                return self.stack_frames_clicked(h, built, (page, t, at), lines);
            }
            CanvasEvent::BoxMoved { id, to } if let Some((item, key)) = split(&id.0) => {
                if self.schematic.frame_held.is_none_or(|h| h.item != item) {
                    let f = self.schematic.frames.iter().find(|f| f.item == item);
                    self.schematic.frame_held = f.map(Frame::held);
                }
                let to = self.stack_frame_corner(item, to);
                let id = BoxId::new(key);
                self.stack_frame_event(item, CanvasEvent::BoxMoved { id, to });
            }
            CanvasEvent::MoveEnded { id, from, to, end }
                if let Some((item, key)) = split(&id.0) =>
            {
                let event = CanvasEvent::MoveEnded {
                    id: BoxId::new(key),
                    from: self.stack_frame_corner(item, from),
                    to: self.stack_frame_corner(item, to),
                    end: *end,
                };
                let grow = self.stack_frame_grow(item, key, to, page);
                self.schematic.frame_held = None;
                self.stack_frame_run(item, |a, f, lines| {
                    let level = stack_level::address(item);
                    a.stack_event(&f.graph, &level, item, event, lines);
                    // The same undo step as the move.
                    lines.extend(grow.filter(|_| !lines.is_empty()));
                });
            }
            CanvasEvent::MoveStarted { id, .. } => return in_frame(&id.0),
            CanvasEvent::ElbowMoved { wire, index, to }
                if super::stack_elbows::is_stacks(wire)
                    && let Some((item, key)) = split(wire) =>
            {
                let event = CanvasEvent::ElbowMoved {
                    wire: key.to_owned(),
                    index: *index,
                    to: self.stack_frame_corner(item, to),
                };
                self.stack_frame_event(item, event);
            }
            CanvasEvent::OpenLevel(id) => {
                let Some((item, key)) = split(&id.0) else {
                    return false;
                };
                self.stack_frame_event(item, CanvasEvent::OpenLevel(BoxId::new(key)));
            }
            CanvasEvent::WireDropped { from, lifted, drop } => {
                return self.stack_frames_wire(from, lifted.as_ref(), drop, lines);
            }
            CanvasEvent::DoubleClicked(h) => {
                return self.stack_frames_double(h, at.map(|p| t.to_page(p)));
            }
            CanvasEvent::ContextMenu {
                hits,
                page: p,
                screen,
            } => return self.stack_frames_menu(hits, *p, *screen),
            CanvasEvent::DeleteKey { .. } => {
                let st = &self.schematic.frame;
                let shell = &st.shell;
                let Some(item) = st.item.filter(|_| {
                    !shell.selected.is_empty()
                        || !shell.selected_wires.is_empty()
                        || shell.selected_elbow.is_some()
                }) else {
                    return false;
                };
                self.stack_frame_event(item, event.clone());
            }
            // The rig's box and cut selections leave the stacks alone.
            CanvasEvent::Marked { boxes, wires, op } => {
                if !boxes.iter().any(|b| in_frame(&b.0)) && !wires.iter().any(|w| in_frame(w)) {
                    return false;
                }
                let boxes: Vec<BoxId> = boxes.iter().filter(|b| !in_frame(&b.0)).cloned().collect();
                let wires: Vec<String> = wires.iter().filter(|w| !in_frame(w)).cloned().collect();
                self.schematic_marked(&boxes, &wires, *op, built, lines);
            }
            // A cut across a frame cuts its stack's wires there too.
            CanvasEvent::Cut { wires } if wires.iter().any(|w| in_frame(w)) => {
                let mut stacks: std::collections::BTreeMap<u64, Vec<String>> = Default::default();
                for (item, id) in wires.iter().filter_map(|w| split(w)) {
                    stacks.entry(item).or_default().push(id.to_owned());
                }
                for (item, wires) in stacks {
                    self.stack_frame_event(item, CanvasEvent::Cut { wires });
                }
                let wires: Vec<String> = wires.iter().filter(|w| !in_frame(w)).cloned().collect();
                self.schematic_cut(&wires, built, lines);
            }
            _ => return false,
        }
        true
    }

    /// A right-click inside a frame opens the stack's menus (NG-457):
    /// on a box or wire of the stack, its menu; on the frame's body or
    /// empty space in it, the stack's Add menu, never the page's.
    pub(super) fn stack_frames_menu(&mut self, hits: &Hits, page: Pos2, screen: Pos2) -> bool {
        let Some(item) = hits_owner(&self.schematic.frames, hits, Some(page)) else {
            return false;
        };
        let event = CanvasEvent::ContextMenu {
            hits: hits_back(hits),
            page: self.stack_frame_back(item, page),
            screen,
        };
        self.stack_frame_event(item, event);
        true
    }

    /// A click: on a ▸ / ▾ mark it unfolds or folds; in a frame it makes
    /// that stack the one edited and does there what it does on its
    /// level (on the frame's body, the rig also selects the mesh); on
    /// the rig it lets the edited stack go.
    fn stack_frames_clicked(
        &mut self,
        h: &Hits,
        built: &RigModel,
        (page, t, at): (PageId, Transform, Option<Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        if let (Some(node), Some(at), PageId::Saved(ws)) = (&h.node, at, page)
            && h.port.is_none()
            && let Some(key) = on_mark(built, &self.schematic.steps, node, t, at)
        {
            lines.extend(self.stack_unfold_lines(ws, &key, built));
            return true;
        }
        if let (Some(node), Some(at)) = (&h.node, at)
            && h.port.is_none()
            && let Some(item) = super::stack_frames::on_open(built, node, t, at)
        {
            lines.push(format!("operandi.graph.openLevel level:stack:{item}"));
            return true;
        }
        let frames = &self.schematic.frames;
        let page_at = at.map(|p| t.to_page(p));
        let body = h
            .node
            .as_ref()
            .and_then(|n| frame_of(frames, &n.0))
            .filter(|_| h.port.is_none());
        let Some(item) = hits_owner(frames, h, page_at) else {
            if self.schematic.frame.item.is_some() {
                self.schematic.frame = Default::default();
            }
            return false;
        };
        if body.is_some() || h.port.as_ref().is_some_and(|p| !in_frame(&p.node.0)) {
            // The frame's title band is the mesh's node: the rig selects
            // it, and its stack becomes the one edited.
            self.schematic.frame.open(item);
            self.schematic.frame.shell.select_only(None, None);
            self.schematic.frame.shell.selected_elbow = None;
            return false;
        }
        self.schematic.selected_nodes.clear();
        self.schematic.selected_wires.clear();
        self.schematic.selected_port_wires.clear();
        self.schematic.selected_elbow = None;
        self.stack_frame_event(item, CanvasEvent::Clicked(hits_back(h)));
        true
    }

    /// A wire let go: a mesh's `mesh` output into another's field input
    /// links it, lifted off one it unlinks; inside one frame, the stack's
    /// (as on its level); from a frame's inside to the rig or back,
    /// refused.
    pub(super) fn stack_frames_wire(
        &mut self,
        from: &PortRef,
        lifted: Option<&PortRef>,
        drop: &WireDrop,
        lines: &mut Vec<String>,
    ) -> bool {
        let to = match drop {
            WireDrop::Compatible { to } | WireDrop::Incompatible { to } => Some(to),
            _ => None,
        };
        let mesh = |p: &PortRef| outer_mesh(p) || inner_mesh(p);
        if mesh(from) || lifted.is_some_and(mesh) || to.is_some_and(mesh) {
            self.stack_link_wire(from, lifted, to, lines);
            return true;
        }
        let (a, b) = (
            split(&from.node.0).map(|(i, _)| i),
            to.and_then(|t| split(&t.node.0)).map(|(i, _)| i),
        );
        let Some(item) = a.or(b) else {
            return false;
        };
        if to.is_some() && a != b {
            self.status = "A Mesh Stack's wires stay in its frame".into();
            return true;
        }
        let event = CanvasEvent::WireDropped {
            from: port_back(from),
            lifted: lifted.map(port_back),
            drop: match drop {
                WireDrop::Compatible { to } => WireDrop::Compatible { to: port_back(to) },
                WireDrop::Incompatible { to } => WireDrop::Incompatible { to: port_back(to) },
                other => other.clone(),
            },
        };
        self.stack_frame_event(item, event);
        true
    }

    /// A mesh wire on the rig (NG-465): from a `mesh` output into a field
    /// input it adds that mesh to the step that reads it; lifted off a
    /// field input it takes it out; anything else is refused.
    fn stack_link_wire(
        &mut self,
        from: &PortRef,
        lifted: Option<&PortRef>,
        to: Option<&PortRef>,
        lines: &mut Vec<String>,
    ) {
        if inner_mesh(from) || to.is_some_and(inner_mesh) {
            self.status = "This port is wired inside the stack's frame".into();
            return;
        }
        if let Some(old) = lifted.filter(|l| Some(*l) != to)
            && let Some(line) = link_line("disconnect", from, old)
        {
            lines.push(line);
        }
        let Some(to) = to.filter(|t| Some(*t) != lifted) else {
            return;
        };
        let (a, b) = ends(from, to);
        if a.port != super::stack_frames::MESH_OUT || !outer_mesh(a) || !outer_mesh(b) {
            self.status = "A mesh wires into a Mesh Stack's mesh input".into();
            return;
        }
        if a.node == b.node {
            self.status = "A mesh can't read itself".into();
            return;
        }
        if let Some(line) = link_line("connect", a, b) {
            lines.push(line);
        }
    }

    /// A double-click on a frame's title band opens nothing (NG-76a); on a
    /// box in it, what it does on the level.
    fn stack_frames_double(&mut self, h: &Hits, at: Option<Pos2>) -> bool {
        // On a stack's wire: an elbow, at the stack's own page point.
        if let (None, Some(id), Some(at)) = (&h.node, h.wire.as_deref(), at)
            && super::stack_elbows::is_stacks(id)
            && let Some((item, _)) = split(id)
        {
            let at = self.stack_frame_back(item, at);
            let event = CanvasEvent::DoubleClicked(hits_back(h));
            self.stack_frame_run(item, |a, f, lines| {
                a.schematic.stack.shell.pointer_page = at;
                let level = stack_level::address(item);
                a.stack_event(&f.graph, &level, item, event, lines);
            });
            return true;
        }
        let Some(node) = &h.node else {
            return false;
        };
        if frame_of(&self.schematic.frames, &node.0).is_some() {
            self.status = "Click the stack's go-in mark to open it in a tab".into();
            return true;
        }
        let Some((item, _)) = split(&node.0) else {
            return false;
        };
        self.stack_frame_event(item, CanvasEvent::DoubleClicked(hits_back(h)));
        true
    }

    /// The edited stack's menus and Add browser, and Tab over a frame
    /// (NG-170, NG-288, NG-465): Tab with the pointer in a frame makes
    /// its stack the one edited and opens its Add menu. Called once a
    /// frame.
    pub(super) fn stack_frames_popups(&mut self, ui: &Ui, t: Transform, over: bool) {
        let pointer = ui.ctx().pointer_latest_pos();
        let under = pointer.and_then(|p| frame_at(&self.schematic.frames, t.to_page(p)));
        if over
            && let Some(item) = under
            && self.schematic.frame.add_to.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            self.schematic.frame.open(item);
            if let Some(p) = pointer {
                self.schematic.frame.shell.pointer = p;
                self.schematic.frame.shell.pointer_page = self.stack_frame_back(item, t.to_page(p));
            }
            let graph = self.schematic.frames.iter().find(|f| f.item == item);
            if let Some(g) = graph.map(|f| f.graph.clone()) {
                let to = self.schematic.frame.tab_target(&g);
                let screen = self.schematic.frame.shell.pointer;
                self.stack_frame_run(item, |a, _, _| a.stack_add_open(to, screen));
            }
        }
        let Some(item) = self.schematic.frame.item else {
            return;
        };
        if let Some(p) = pointer {
            self.schematic.frame.shell.pointer = p;
            self.schematic.frame.shell.pointer_page = self.stack_frame_back(item, t.to_page(p));
        }
        self.stack_frame_run(item, |a, f, lines| {
            let level = stack_level::address(item);
            lines.extend(a.stack_menu(ui, &f.graph, &level, item));
            let at = places(&f.graph);
            let more = a.stack_add_browser(ui.ctx(), &f.graph, &at, &level);
            lines.extend(more);
        });
    }
}
