//! What a level hands the canvas each frame: boxes with ports, wires
//! between ports and stubs for wires that leave the view. The level builds
//! it from scene data every time (or caches it by its own revision hash);
//! the canvas never stores a copy (docs/ONE_SCHEMATIC_HANDOFF.md, "the
//! graph is a view, never a copy").
//!
//! Sizes and port rows are in page units and come from the level, since
//! each editor has its own (the Schematic from core's `Metrics`).
use eframe::egui::{Color32, Rect, TextureId, pos2, vec2};
use std::collections::HashMap;

/// A box's name as its level knows it ("item:3", a board view name, a
/// graph node's index).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BoxId(pub String);

impl BoxId {
    pub(crate) fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// Which edge of a box a port sits on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    /// The left edge: wires arrive here.
    #[default]
    Input,
    /// The right edge: wires leave here.
    Output,
}

impl Side {
    /// The other side.
    pub(crate) fn other(self) -> Side {
        match self {
            Side::Input => Side::Output,
            Side::Output => Side::Input,
        }
    }

    /// As a command's argument names it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Side::Input => "input",
            Side::Output => "output",
        }
    }
}

/// One port of one box.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PortRef {
    pub node: BoxId,
    pub port: String,
    pub side: Side,
}

impl PortRef {
    pub(crate) fn new(node: impl Into<String>, port: impl Into<String>, side: Side) -> Self {
        Self {
            node: BoxId::new(node),
            port: port.into(),
            side,
        }
    }
}

/// How a port's dot is drawn: its type's shape (NG-110), so a type never
/// reads by colour alone (NG-139).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DotShape {
    /// A plain dot: group ports and ports with no type of their own.
    #[default]
    Circle,
    /// The card look's icon for the port's type (NG-110, Sylvain's sheet,
    /// 2026-12-21), on a dark disc or rounded square.
    Icon(super::port_icons::PortGlyph),
}

/// How a box is laid out (NG-75).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Display {
    /// A header plus one labelled row per port, dots on fixed sides (the
    /// look every editor had before NG-75).
    #[default]
    Expanded,
    /// A header with its name and bare dots on the edges facing the
    /// nodes they're wired to (NG-77); unwired ports show only in the
    /// port fan (NG-78).
    Compact,
    /// A nodegraph port instance (NG-127e): no box drawn, its one dot
    /// centred on the edge the flow gives its side (left or top for an
    /// input, right or bottom for an output). The level draws its name.
    Pin,
    /// An open group (NG-127): a frame round its members, drawn behind
    /// them. Each port sits on the upstream edge (names starting `in:`)
    /// or the downstream one (`out:`) at its `y` along the edge; the same
    /// name on both sides is one dot, the outside wire on one side and
    /// the members' on the other.
    Frame,
    /// A note (NG-135b): free text in a muted box, drawn under the wires
    /// with the frames; it has no ports. Its title is the text.
    Note,
}

/// What a drag that starts on a port does (in `Interaction::Edit`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum PortDrag {
    /// Nothing: the drag goes to the box under it.
    #[default]
    None,
    /// Draw a new wire from this port.
    StartWire,
    /// Pick up the wire arriving here, which comes from `from`; dropped
    /// on empty space it is disconnected.
    LiftWire { from: PortRef },
    /// Refuse with this message (NE-05: mixing wires are locked), and
    /// nothing moves until the button is let go.
    Refuse(String),
    /// Pan, with no message (the board's unwired inputs, D3 in the step 3
    /// plan).
    Pan,
    /// Nothing at all until the button is let go: the level acts on the
    /// press itself (an item node's "+" opens its channel menu at the
    /// press, Sylvain 2026-12-15), so the node neither moves nor pans.
    Hold,
}

/// A port row on a box.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Port {
    /// What events name it by.
    pub name: String,
    pub side: Side,
    /// Its centre, in page units below the box's top edge.
    pub y: f32,
    /// The text beside it; `None` shows none.
    pub label: Option<String>,
    /// How far the label is set in from its usual place, in page units: a
    /// composed port's arrow, or a part's row under it (NG-120, NG-121).
    pub indent: f32,
    /// The label's colour; `None` uses the style's, then the box's text.
    pub label_colour: Option<Color32>,
    pub colour: Color32,
    /// The type's shape (NG-110).
    pub shape: DotShape,
    pub drag: PortDrag,
    /// A wire let go here counts as let go on empty space: it isn't
    /// refused, and a lifted wire is disconnected (the board's outputs and
    /// target-less inputs, D2).
    pub drops_ignored: bool,
    /// The user may remove it (a channel mapped on an item node, NG-128b):
    /// while it has no wire, a small round ✕ beside it does that.
    pub removable: bool,
    /// A compact box shows it even with no wire (a channel declared on
    /// the node, Sylvain 2026-12-15), on its default edge. Off for
    /// affordances such as "+", which only the fan shows.
    pub declared: bool,
    /// An affordance drawn as a circled "+" with its label on a black pill
    /// (the rig's IN and OUT "+", NG-115): while the box's fan is up,
    /// under it when the flow runs right and on its right when it runs
    /// down, compact or expanded alike (`dots::button_spot`).
    pub button: bool,
    /// Its live value, written beside a compact box's wired dot (Show
    /// values, NG-137); `None` writes nothing.
    pub value: Option<String>,
}

/// How a box is painted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BoxLook {
    pub fill: Color32,
    /// The header band's colour; `None` draws no band.
    pub header: Option<Color32>,
    pub outline: Color32,
    pub text: Color32,
    /// A padlock on the header (NE-05).
    pub locked: bool,
    /// A pin on the header: Arrange leaves the node where it is (NG-212e).
    pub pinned: bool,
    /// A thin strip along the header's top in the node family's colour
    /// (NG-92); `None` draws none. With the card look
    /// (`PaintStyle::card`) it is a stripe down the header's left end.
    pub strip: Option<Color32>,
    /// A round count pill on the box's top-right corner (a Mesh Stack
    /// step's place in the chain, NG-460); `None` draws none. Card look
    /// only.
    pub badge: Option<Badge>,
    /// A mark drawn in the card's mark colour before the icon in a frame's title chip
    /// (an unfolded stack's ▾ fold mark, NG-465). Card look only.
    pub lead: Option<char>,
    /// Room kept free at the header's right end, in page units, for a
    /// mark the level draws there (a folded stack's `▸ 3 steps`): the
    /// title is cut with "…" before it. Card look only.
    pub end_room: f32,
    /// A frame whose content is being edited in place (NG-465): with the
    /// card look a faint accent tint over it, and while it isn't selected
    /// its border in the accent at a lower strength (mockup `.frame.on`).
    pub editing: bool,
    /// A frame's title chip sits left of the frame, at its top, as a
    /// column (a page flowing down), instead of above its top-left
    /// corner (mockup `.frame .ft.v`). Card look only.
    pub chip_left: bool,
    /// A frame's title chip ends with a go-in mark (NG-81): the level
    /// opens the frame's content from it. Card look only.
    pub chip_open: bool,
    /// A node carrying a stack (NG-90b, page 05 NG-465): its border in
    /// this colour, a dashed one of it just outside, and its go-in mark
    /// in the card's mark colour. Card look only.
    pub contour: Option<Color32>,
}

/// What a box's corner pill reads (NG-460).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    /// A place, counted from 1.
    Number(u32),
    /// No place: a step off the chain (NG-462).
    Dash,
}

impl Badge {
    /// The pill's text.
    pub(crate) fn text(self) -> String {
        match self {
            Badge::Number(n) => n.to_string(),
            Badge::Dash => "–".to_owned(),
        }
    }
}

/// The icon of what a box stands for, drawn before its title at the
/// title's height (NG-90a, UIC-139: type icon, then name). The level
/// loads the texture (the app's own icon for the item or the mesh
/// operation, from the set that reads on the panel) and picks the tint:
/// white keeps the art, a faded white dims it with a disabled node. The
/// selection never colours it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoxIcon {
    pub texture: TextureId,
    pub tint: Color32,
}

/// One box. `rect` is in page units: `[x, y, width, height]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CanvasBox {
    pub id: BoxId,
    pub rect: [f32; 4],
    pub ports: Vec<Port>,
    /// Hidden boxes are not drawn and are never hit (NE-07); wires to them
    /// end in stubs.
    pub hidden: bool,
    pub title: String,
    /// The icon before the title (NG-90a); `None` draws none (a piece, a
    /// value node, a kind with no icon yet).
    pub icon: Option<BoxIcon>,
    /// The header's height in page units (where the title sits).
    pub header_h: f32,
    pub look: BoxLook,
    /// Drawn with the style's selected outline. The level decides what is
    /// selected (the Schematic: item selection, SC-70).
    pub selected: bool,
    /// Whether a drag may move it.
    pub movable: bool,
    /// It opens another level (NG-81): a go-in mark in its header's
    /// corner; a click on the mark reports `OpenLevel`.
    pub opens: bool,
    pub display: Display,
    /// Drawn with a deep drop shadow (NG-76a: the node expanded on a
    /// compact page). The level puts it last, so it's on top.
    pub raised: bool,
    /// A frame's port banks (NG-127e); `None` on other boxes.
    pub banks: Option<Banks>,
    /// The room its widest value needs in an expanded box's middle column
    /// (NG-91), in page units; 0 shows no values (`value_cell.rs`).
    pub value_w: f32,
    /// The smallest `[width, height]` a drag on its bottom-right corner
    /// can make it, in page units; `None` when it can't be resized
    /// (NG-184c, notes).
    pub resize_min: Option<[f32; 2]>,
}

/// A group frame's port banks (Sylvain, 2026-12-16): a darker column on
/// each side with ports (a row in a downward flow) holding the ports'
/// names, with a dot on each side of a name: the outer one on the
/// frame's edge for the wires outside, the inner one on the bank's edge
/// for the members' wires. In page units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Banks {
    /// How far each bank (inputs, outputs) reaches into the frame: its
    /// width, or its height in a downward flow; 0 for no bank.
    pub depth: [f32; 2],
    /// The step between two ports along the bank.
    pub step: f32,
}

impl CanvasBox {
    /// The box's place on the page.
    pub(crate) fn page_rect(&self) -> Rect {
        let [x, y, w, h] = self.rect;
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    pub(crate) fn port(&self, name: &str, side: Side) -> Option<&Port> {
        self.ports.iter().find(|p| p.name == name && p.side == side)
    }
}

/// A wire from an output port to an input port.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Wire {
    /// What events name it by.
    pub id: String,
    pub from: PortRef,
    pub to: PortRef,
    pub colour: Color32,
    /// Drawn in the style's accent, a little wider.
    pub selected: bool,
    /// Clicks and hovers pass through it: the Schematic's kit driver
    /// wires can't be picked (step 4, G4).
    pub ignores_pointer: bool,
    /// Drawn dashed: nothing is linked past its port yet (NG-467).
    pub dashed: bool,
    /// Points it passes through, in page units, from its output end
    /// (NG-135c). Layout only.
    pub elbows: Vec<[f32; 2]>,
    /// Its selected elbow, drawn in the accent (NG-184b).
    pub selected_elbow: Option<usize>,
}

/// A mark at a port for a wire whose other end isn't shown: off the page
/// (SC-14) or on a hidden box (NE-07).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stub {
    /// What events name it by (the Schematic: the other node; the board:
    /// the hidden box).
    pub id: String,
    pub at: PortRef,
}

/// What the user may do on a canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Interaction {
    /// Navigate, fit, hover, click and double-click only: no moves, no
    /// wires, no keys, no context menu (the Node Material graph).
    ReadOnly,
    #[default]
    Edit,
}

/// Everything one canvas shows in one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CanvasModel {
    pub interaction: Interaction,
    /// In drawing order: a later box is drawn over, and wins hits over,
    /// an earlier one.
    pub boxes: Vec<CanvasBox>,
    pub wires: Vec<Wire>,
    pub stubs: Vec<Stub>,
    /// Port links (NG-127d): a thick dark dashed link under the wires
    /// from each first box's downstream edge to the second box's upstream
    /// edge. They show which boxes belong together; they aren't wires.
    pub links: Vec<(BoxId, BoxId)>,
    /// Boxes that move along with another (a group's frame carries its
    /// members, NG-127): dragging the first moves the others too.
    pub carries: std::collections::BTreeMap<BoxId, Vec<BoxId>>,
    /// Compact boxes whose dots keep the flow's sides, inputs upstream and
    /// outputs downstream, whatever their wires face (a Mesh Stack's
    /// nodes: every wire runs along the chain; the mockup's Fixed sides).
    pub fixed_sides: std::collections::BTreeSet<BoxId>,
    /// Boxes a drag moves on their own, whatever else is selected (a Mesh
    /// Stack's nodes in its frame: picking one also selects the mesh, so
    /// the frame, which must stay put).
    pub moves_alone: std::collections::BTreeSet<BoxId>,
}

/// Lookups for one immutable canvas model. The model's vectors still
/// determine drawing order and which duplicate entry wins.
pub(super) struct ModelIndex<'a> {
    boxes: HashMap<&'a BoxId, usize>,
    peers: HashMap<&'a PortRef, Vec<&'a PortRef>>,
    stubs: HashMap<&'a PortRef, &'a Stub>,
    stub_colours: HashMap<(&'a PortRef, &'a str), Option<Color32>>,
}

impl<'a> ModelIndex<'a> {
    pub(super) fn new(model: &'a CanvasModel) -> Self {
        let mut boxes = HashMap::with_capacity(model.boxes.len());
        for (i, b) in model.boxes.iter().enumerate() {
            boxes.entry(&b.id).or_insert(i);
        }
        let mut stubs = HashMap::new();
        let mut stub_colours = HashMap::new();
        for s in &model.stubs {
            stubs.entry(&s.at).or_insert(s);
            stub_colours.insert((&s.at, s.id.as_str()), None);
        }
        let mut peers: HashMap<_, Vec<_>> = HashMap::new();
        for w in &model.wires {
            peers.entry(&w.from).or_default().push(&w.to);
            // A wire with identical endpoints counted once in port layout.
            if w.from != w.to {
                peers.entry(&w.to).or_default().push(&w.from);
            }
            if !stub_colours.is_empty() {
                for (at, other) in [(&w.from, &w.to), (&w.to, &w.from)] {
                    if let Some(colour) = stub_colours.get_mut(&(at, other.node.0.as_str())) {
                        colour.get_or_insert(w.colour);
                    }
                }
            }
        }
        Self {
            boxes,
            peers,
            stubs,
            stub_colours,
        }
    }

    pub(super) fn box_index(&self, id: &BoxId) -> Option<usize> {
        self.boxes.get(id).copied()
    }

    /// The far ends of a port's wires, in model order.
    pub(super) fn peers(&self, at: &PortRef) -> &[&'a PortRef] {
        self.peers.get(at).map_or(&[], Vec::as_slice)
    }

    pub(super) fn stub(&self, at: &PortRef) -> Option<&'a Stub> {
        self.stubs.get(at).copied()
    }

    pub(super) fn stub_colour(&self, s: &Stub) -> Option<Color32> {
        self.stub_colours
            .get(&(&s.at, s.id.as_str()))
            .copied()
            .flatten()
    }

    pub(super) fn wired(&self, at: &PortRef) -> bool {
        self.peers.contains_key(at) || self.stubs.contains_key(at)
    }
}

impl CanvasModel {
    pub(crate) fn index_of(&self, id: &BoxId) -> Option<usize> {
        self.boxes.iter().position(|b| &b.id == id)
    }

    /// The page area the boxes `keep` accepts cover, for Fit (SC-66);
    /// `Rect::NOTHING` when none does.
    pub(crate) fn page_bounds(&self, keep: impl Fn(&CanvasBox) -> bool) -> Rect {
        self.boxes
            .iter()
            .filter(|b| keep(b))
            .fold(Rect::NOTHING, |bounds, b| bounds.union(b.page_rect()))
    }
}
