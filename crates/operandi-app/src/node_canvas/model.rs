//! What a level hands the canvas each frame: boxes with ports, wires
//! between ports and stubs for wires that leave the view. The level builds
//! it from scene data every time (or caches it by its own revision hash);
//! the canvas never stores a copy (docs/ONE_SCHEMATIC_HANDOFF.md, "the
//! graph is a view, never a copy").
//!
//! Sizes and port rows are in page units and come from the level, since
//! each editor has its own (the Schematic from core's `Metrics`).
use eframe::egui::{Color32, Rect, pos2, vec2};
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
    /// Refuse with this message (NE-05: mixing wires are locked); the
    /// drag pans instead.
    Refuse(String),
    /// Pan, with no message (the board's unwired inputs, D3 in the step 3
    /// plan).
    Pan,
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
    /// The label's colour; `None` uses the style's, then the box's text.
    pub label_colour: Option<Color32>,
    pub colour: Color32,
    pub drag: PortDrag,
    /// A wire let go here counts as let go on empty space: it isn't
    /// refused, and a lifted wire is disconnected (the board's outputs and
    /// target-less inputs, D2).
    pub drops_ignored: bool,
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
    /// The header's height in page units (where the title sits).
    pub header_h: f32,
    pub look: BoxLook,
    /// Drawn with the style's selected outline. The level decides what is
    /// selected (the Schematic: item selection, SC-70).
    pub selected: bool,
    /// Whether a drag may move it.
    pub movable: bool,
    /// It opens another level (NG-81): a go-in mark in its header's
    /// corner; a double-click on the mark reports `OpenLevel`.
    pub opens: bool,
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
}

impl CanvasModel {
    pub(crate) fn index_of(&self, id: &BoxId) -> Option<usize> {
        self.boxes.iter().position(|b| &b.id == id)
    }

    /// `index_of` for every id at once: each id's first box. For code that
    /// looks up many boxes in one go (a frame's wires, a group move), so
    /// it doesn't scan the box list once per lookup. Borrowing the model
    /// keeps it from changing while the map is in use.
    pub(crate) fn first_indices(&self) -> HashMap<&BoxId, usize> {
        let mut index = HashMap::with_capacity(self.boxes.len());
        for (i, b) in self.boxes.iter().enumerate() {
            index.entry(&b.id).or_insert(i);
        }
        index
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
