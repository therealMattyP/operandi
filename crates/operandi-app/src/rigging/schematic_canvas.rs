//! The rig Schematic on the shared canvas (One Schematic step 4): a page's
//! nodes, wires and stubs become a `node_canvas` model each frame, the
//! canvas draws them and reports gestures, and this file turns those into
//! the same `operandi.rig.*` lines as before (UIC-160). The look and feel
//! are the Schematic's own numbers below, so nothing a user sees changes
//! (`schematic_canvas_tests.rs` pins every shape and gesture).
//!
//! The toolbar, popups, channel picker and command sending stay in
//! `schematic_ui.rs`.
use super::schematic_display::NodeLook;
use super::schematic_ui::WireSelection;
use crate::node_canvas::canvas::{BoxFrame, CanvasInput, CanvasOutput, show_with_box_extras};
use crate::node_canvas::dots::Orientation;
use crate::node_canvas::events::{CanvasEvent, MoveEnd, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::gesture::Preview;
use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, CanvasModel, Display, Port, PortDrag, PortRef, Side, Stub, Wire,
};
use crate::node_canvas::nav::{CanvasNav, NavKind};
use crate::node_canvas::paint_fan::FAN_TEXT;
use crate::node_canvas::style::{
    CanvasStyle, DragHit, FitMargin, FitStyle, HeaderCorners, HitRadius, KeyFocus, PanAnchor,
    PortPick, SmallText, StubColour, StubRing, StubStyle, TextSize, TitleAt, WirePick, WireWidth,
    ZoomLimits,
};
use crate::node_canvas::view::CanvasView;
use crate::*;
use operandi_core::rig_schematic::driver_projection;
use operandi_core::rigging::composed_ports;
use operandi_core::rigging::node_rows;
use operandi_core::schematic_layout::{ADD, Metrics};
use operandi_core::schematic_pages::{self, PageId, PageView};
use std::collections::{BTreeMap, BTreeSet};

/// Zoom limits (SC-65).
const ZOOM: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
/// Fit (SC-66): 30 points of room on every side, and a fit never zooms
/// in past 1.5.
const FIT: FitStyle = FitStyle {
    margin: FitMargin::ShrinkPanel(30.),
    zoom: ZoomLimits { min: 0.1, max: 1.5 },
};
/// The page's origin sits this far in from the panel's top-left corner.
const ORIGIN_INSET: [f32; 2] = [20., 20.];
/// The port hover radius stays in screen points as the canvas zooms.
/// 10 rather than the dot's few points, so a port is easy to grab and to
/// drop a wire on (Sylvain's QA, step 5B).
const PORT_HIT: f32 = 10.;
/// How close (screen points) the pointer must be to a wire to pick it
/// (widened after Sylvain's QA, 2026-12-18).
const WIRE_HIT: f32 = 10.;
/// A wire's handles run along the flow, half the distance between its
/// ends along the flow, but at least Arrange's safe zone (NG-130b,
/// Sylvain 2026-12-21; SC-33): the default here, the user's Gap at the
/// call sites (`wire_spread_of`).
pub(super) const WIRE_SPREAD: f32 = operandi_core::rigging::graph_group_arrange::SAFE_ZONE;
/// Wires are 1.5 points at zoom 1, kept between 0.6 and 2.5.
const WIRE_WIDTH: WireWidth = WireWidth::Clamped {
    base: 1.5,
    min: 0.6,
    max: 2.5,
};
/// The wire being drawn: a straight 1.5-point line, whatever the zoom.
const DRAG_WIDTH: f32 = 1.5;
/// Port dots: 4 page units across the radius, never under 2 points.
const PORT_RADIUS: f32 = 4.;
const PORT_MIN: f32 = 2.;
/// A stub's ring is this many points wider than its port's dot (SC-14).
const STUB_RING_EXTRA: f32 = 2.;
/// Port labels and detail lines are left out below this zoom.
const LABEL_MIN_ZOOM: f32 = 0.45;
/// Space between a port and its label, in page units (mockup `.node
/// .row`: 12 px in from the edge the dot sits on).
const LABEL_PAD: f32 = 12.;
/// Text sizes in page units. Titles grow with the zoom; port names stop at
/// the size of a compact node's port labels (Sylvain's QA, 2026-12-27).
const TITLE: TextSize = TextSize {
    size: 13.,
    min: 0.,
    max: f32::INFINITY,
    small: SmallText::Clamp,
};
const LABEL: TextSize = TextSize {
    size: 11.,
    min: 0.,
    max: FAN_TEXT,
    small: SmallText::Clamp,
};
/// A title's top-left corner, from the node's, in page units.
const TITLE_INSET: [f32; 2] = [6., 4.];
/// Node corner rounding, in page units (mockup `.node`: 7 px).
const CORNER: f32 = 7.;
/// A broken node's fill: the error colour at this strength.
const BROKEN_FILL: f32 = 0.35;
/// The detail line (a formula, a Math operation): monospace at this size,
/// this far in from the node's left edge, cut to the characters that fit
/// at about this width each.
const DETAIL_SIZE: f32 = 10.;
const DETAIL_LEFT: f32 = 6.;
const DETAIL_CHAR_W: f32 = 6.2;
const DETAIL_MIN_CHARS: f32 = 4.;
/// The port name pills' and "+" buttons' fill: black, the spec's own
/// colour (NG-94, NG-115; Sylvain, 2026-12-20), in every theme.
const PILL_FILL: Color32 = Color32::BLACK;
/// A wheel or pinch zoom closer to 1 than this does nothing.
const WHEEL_DEAD: f32 = 1e-4;

/// The Schematic's look and feel on the canvas. Built each frame, since
/// the theme's colours are live.
pub(crate) fn rig_style(ui: &Ui) -> CanvasStyle {
    let accent = crate::theme::orange();
    let mut style = CanvasStyle {
        zoom: ZOOM,
        wheel_zoom_after_drag: false,
        fit: FIT,
        anchor: PanAnchor::Panel {
            inset: ORIGIN_INSET,
        },
        input_hit: HitRadius::Screen(PORT_HIT),
        output_hit: HitRadius::Screen(PORT_HIT),
        // The last port in reach wins, as the Schematic's own loop did.
        port_pick: PortPick::LastInReach,
        // A drag is hit-tested where the button went down, so a press on a
        // small port still draws a wire after the pointer leaves it.
        drag_hit: DragHit::Press,
        edit_any_button: false,
        wire_spread: WIRE_SPREAD,
        wire_hit: WIRE_HIT,
        // To the line between samples, not only the samples: a long wire
        // could only be caught near one of its 17 points (Sylvain's QA,
        // 2026-12-18).
        wire_pick: WirePick::Segments,
        stub: StubStyle::Ring,
        stub_hit: HitRadius::Screen(PORT_HIT),
        keys: KeyFocus::Hovered,
        escape_cancels: false,
        preview_move: true,
        // Step 5B: a selected node drags the selection, Shift and Cmd+Shift
        // drag chains (NG-210, NG-210a); a middle drag the navigation
        // preset leaves free cuts wires (NG-184a).
        group_moves: true,
        middle_cuts: true,
        // Plan 2.4: two-finger scroll pans, the wheel zooms (NG-150).
        swipe_pans: true,
        // Plan 1.5: compact nodes' port fan (NG-78).
        port_fan: true,
        ..CanvasStyle::default()
    };
    let p = &mut style.paint;
    // The card look (Sylvain, 2026-12-21, mockup style): its page and
    // dot grid, node cards and frames with title chips.
    p.background = Some(crate::node_canvas::schematic_look::CANVAS);
    p.card = Some(crate::node_canvas::schematic_look::card());
    p.wire_width = WIRE_WIDTH;
    p.accent = accent;
    // Nothing is refused while drawing: a drop on a port that can't take
    // the wire says why in the status line instead.
    p.refused = accent;
    p.stub = accent;
    p.stub_ring = StubRing::AroundPort {
        extra: STUB_RING_EXTRA,
    };
    p.stub_colour = StubColour::Style;
    p.port_radius = PORT_RADIUS;
    p.output_radius = None;
    p.port_min = PORT_MIN;
    p.label_pad = LABEL_PAD;
    p.label_min_zoom = LABEL_MIN_ZOOM;
    p.title = TITLE;
    p.title_at = TitleAt::TopLeft { inset: TITLE_INSET };
    p.label = LABEL;
    p.label_colour = None;
    p.corner = CORNER;
    p.header_corners = HeaderCorners::Top;
    p.drag_curve = false;
    p.drag_width = Some(WireWidth::Fixed(DRAG_WIDTH));
    p.drag_under = false;
    // Plan 1.5: wires show their direction (NG-130a), unwired ports are
    // hollow (NG-111), fan labels sit in pills (NG-94).
    p.wire_arrows = true;
    p.hollow_unwired = true;
    // NG-94, NG-115: port name pills and the "+" buttons sit on black,
    // so they read over any node they cover; the text is the theme's
    // light ink (its text on a dark theme, its window on a light one).
    p.pill_fill = PILL_FILL;
    p.pill_border = ui.visuals().widgets.noninteractive.bg_stroke.color;
    p.pill_text = if ui.visuals().dark_mode {
        ui.visuals().text_color()
    } else {
        ui.visuals().window_fill
    };
    p.label_colour = Some(crate::node_canvas::schematic_look::PORT_TEXT);
    style
}

/// The user's navigation preset, as in the orthographic 3D views (SC-65;
/// Jason, 2026-11-25): orbit and look pan, since a page can't turn, and
/// roll takes the drag and does nothing.
pub(crate) struct PresetNav<'a>(pub(crate) &'a crate::preferences::InputPreferences);

impl CanvasNav for PresetNav<'_> {
    fn drag_kind(&self, button: PointerButton, mods: Modifiers) -> Option<NavKind> {
        use crate::input::NavigationKind as K;
        Some(match self.0.navigation.navigation(button, mods)? {
            K::Pan | K::Orbit | K::Look => NavKind::Pan,
            K::PanVertical => NavKind::PanVertical,
            K::Zoom => NavKind::Zoom,
            K::BoxZoom => NavKind::BoxZoom,
            K::Roll => NavKind::Claim,
        })
    }

    fn wheel_factor(&self, scroll_y: f32, pinch: f32) -> f32 {
        let factor = pinch / self.0.options.wheel_zoom_factor(scroll_y) as f32;
        if (factor - 1.).abs() > WHEEL_DEAD {
            factor
        } else {
            1.
        }
    }

    fn drag_zoom_factor(&self, delta: Vec2) -> f32 {
        // The preset's factor divides the zoom; the canvas multiplies.
        1. / self.0.options.drag_zoom_factor(delta) as f32
    }
}

/// One frame's canvas model and what its ids stand for.
pub(super) struct RigModel {
    pub model: CanvasModel,
    /// Per wire, by index (its canvas id): what selecting it selects;
    /// `None` for kit driver wires, which can't be picked.
    wires: Vec<Option<WireSelection>>,
    /// Nodes drawn somewhere other than their saved top-left (the node
    /// expanded on a compact page grows around its centre, NG-76a): the
    /// drawn corner minus the saved one, in page units.
    pub(super) offsets: BTreeMap<String, [f32; 2]>,
    /// Per wire, by index: the lines cutting it runs instead of unwiring
    /// its rig wire (a stretch beside a group port keeps the port with
    /// its other side, NG-127e).
    cuts: BTreeMap<usize, Vec<String>>,
    /// The saved workspace the page's elbows live on (NG-135c); `None`
    /// on a page not saved yet.
    pub(super) elbow_ws: Option<u64>,
    /// Wires drawn on a closed composed port that end on one of its parts
    /// (NG-29b), by id: the name their elbows are saved under.
    pub(super) landed: BTreeMap<String, String>,
}

impl RigModel {
    /// A stretch whose cut runs `cut` (NG-127e); `key` is what selecting
    /// it selects.
    pub(super) fn push_cut(&mut self, wire: Wire, key: Option<WireSelection>, cut: Vec<String>) {
        self.cuts.insert(self.wires.len(), cut);
        self.push_segment(wire, key);
    }

    /// What cutting canvas wire `i` runs, when it isn't a plain unwire.
    pub(super) fn cut_lines(&self, i: usize) -> Option<&[String]> {
        self.cuts.get(&i).map(Vec::as_slice)
    }

    /// A wire that is only drawn: it selects nothing.
    pub(super) fn push_display_wire(&mut self, wire: Wire) {
        self.model.wires.push(wire);
        self.wires.push(None);
    }

    /// One stretch of a rig wire drawn through a group's ports (NG-127):
    /// selecting it selects the rig wire.
    pub(super) fn push_segment(&mut self, mut wire: Wire, key: Option<WireSelection>) {
        wire.id = self.wires.len().to_string();
        self.model.wires.push(wire);
        self.wires.push(key);
    }

    /// What selecting canvas wire `i` selects; `None` for a kit driver's.
    pub(super) fn wire_key(&self, i: usize) -> Option<WireSelection> {
        self.wires.get(i).cloned().flatten()
    }

    /// The place to save for a node drawn with its top-left at `to`.
    pub(super) fn saved_place(&self, key: &str, to: [f32; 2]) -> [f32; 2] {
        match self.offsets.get(key) {
            Some(d) => [to[0] - d[0], to[1] - d[1]],
            None => to,
        }
    }
}

/// What the level knows about selection when it builds the model.
pub(super) struct Lit<'a> {
    /// The scene's selected items (SC-70: their nodes show selected).
    pub items: &'a [u64],
    pub nodes: &'a BTreeSet<String>,
    pub wires: &'a BTreeSet<WireSelection>,
}

/// The model for one page: nodes at their saved or shown places (SC-91),
/// wires between shown nodes, rings for wires leaving the page (SC-14).
pub(super) fn rig_model(ui: &Ui, look: &NodeLook, view: &PageView, lit: &Lit) -> RigModel {
    let text = ui.visuals().text_color();
    let mut offsets = BTreeMap::new();
    let mut boxes: Vec<CanvasBox> = view
        .schematic
        .nodes
        .iter()
        .map(|n| {
            let b = rig_box(ui, look, view, n, lit);
            let at = view.positions.get(&n.key).copied().unwrap_or([0., 0.]);
            if b.rect[0] != at[0] || b.rect[1] != at[1] {
                offsets.insert(n.key.clone(), [b.rect[0] - at[0], b.rect[1] - at[1]]);
            }
            b
        })
        .collect();
    // The expanded node is drawn last: on top, winning hits (NG-76a).
    boxes.sort_by_key(|b| b.raised);
    let node = |key: &str| view.schematic.nodes.iter().find(|n| n.key == key);
    let mut wires = Vec::new();
    let mut keys = Vec::new();
    for (i, w) in view.schematic.wires.iter().enumerate() {
        let kit = driver_projection::parse(&w.from).is_some()
            || driver_projection::parse(&w.to).is_some();
        let key = super::schematic_delete::wire_selection(w);
        // NG-131: a wire takes its source port type's colour.
        let colour = match node(&w.from) {
            Some(n) if !kit => {
                crate::node_canvas::port_icons::card_colour(&look.port_type(n, &w.from_port, true))
            }
            _ => text,
        };
        wires.push(Wire {
            id: i.to_string(),
            from: PortRef::new(&w.from, &w.from_port, Side::Output),
            to: PortRef::new(&w.to, &w.to_port, Side::Input),
            colour,
            selected: key.as_ref().is_some_and(|k| lit.wires.contains(k)),
            dashed: false,
            ignores_pointer: kit,
            elbows: vec![],
            selected_elbow: None,
        });
        keys.push(key);
    }
    let stubs = view
        .stubs
        .iter()
        .enumerate()
        .map(|(i, s)| Stub {
            id: i.to_string(),
            at: PortRef::new(&s.node, &s.port, side(s.output)),
        })
        .collect();
    RigModel {
        model: CanvasModel {
            boxes,
            wires,
            stubs,
            ..CanvasModel::default()
        },
        wires: keys,
        offsets,
        cuts: BTreeMap::new(),
        elbow_ws: None,
        landed: BTreeMap::new(),
    }
}

fn side(output: bool) -> Side {
    if output { Side::Output } else { Side::Input }
}

fn rig_box(
    ui: &Ui,
    look: &NodeLook,
    view: &PageView,
    n: &operandi_core::rig_schematic::Node,
    lit: &Lit,
) -> CanvasBox {
    let metrics = look.metrics;
    let at = view.positions.get(&n.key).copied().unwrap_or([0., 0.]);
    let place = look.place(n, at);
    let visuals = ui.visuals();
    let fill = if n.broken {
        visuals.error_fg_color.gamma_multiply(BROKEN_FILL)
    } else {
        crate::node_canvas::schematic_look::NODE_FILL
    };
    let opens = n.key.starts_with("item:")
        && look
            .scene
            .item(n.id)
            .and_then(|i| i.mesh_stack.as_ref())
            .is_some_and(|s| !s.ops.is_empty());
    // A mesh with a stack takes the linked mesh's blue, as on its stack
    // level; every other node keeps its family's colour (NG-92).
    let stripe = if opens {
        crate::node_canvas::schematic_look::LINK_STRIPE
    } else {
        look.family(n)
    };
    // A compact node has no rows: its composed ports show closed.
    let shut = place.compact.then(|| composed_ports::closed(n));
    let n = shut.as_ref().unwrap_or(n);
    // Items take new channels through their "+" port, on either side.
    let add_port = [ADD.to_owned()];
    let add: &[String] = if n.piece { &[] } else { &add_port };
    // Channels the user mapped (NG-128b): removable while unwired.
    let map = (!n.piece)
        .then(|| operandi_core::rigging::rig_node_maps::map_of(look.scene, n.id))
        .flatten();
    let mapped = |port: &String, output: bool| {
        map.is_some_and(|m| if output { &m.outputs } else { &m.inputs }.contains(port))
    };
    let mut ports = Vec::new();
    for (output, list) in [(false, &n.inputs), (true, &n.outputs)] {
        for port in list.iter().chain(add) {
            let Some(y) = metrics.port_y(n, port, output) else {
                continue;
            };
            let (colour, shape) = look.port_dot(n, port, output);
            // A part under a whole wire takes no wire (NG-29a, NG-123).
            let blocked = super::split_ports::blocked(view, &n.key, port, output);
            let colour = if blocked.is_some() {
                colour.gamma_multiply(super::split_ports::FADED)
            } else {
                colour
            };
            let row =
                node_rows::row_name(port, list, &n.composed, !output || !n.inputs.contains(port));
            ports.push(Port {
                shape,
                name: port.clone(),
                side: side(output),
                y,
                // The "+" buttons read IN and OUT (Sylvain, 2026-12-15).
                label: Some(match (port == ADD, output) {
                    (true, false) => "IN".to_owned(),
                    (true, true) => "OUT".to_owned(),
                    _ => row.text.to_owned(),
                }),
                indent: if place.compact { 0. } else { row.indent },
                label_colour: None,
                colour,
                // "+" opens its channel menu on the press (it holds the
                // pointer). A drag from any other port draws a wire, from
                // an input as from an output (Sylvain, 2026-12-16).
                drag: match blocked {
                    _ if port == ADD => PortDrag::Hold,
                    Some(why) => PortDrag::Refuse(why),
                    None => PortDrag::StartWire,
                },
                drops_ignored: false,
                removable: mapped(port, output),
                declared: port != ADD,
                button: port == ADD,
                value: None,
            });
        }
    }
    CanvasBox {
        display: if place.compact {
            Display::Compact
        } else {
            Display::Expanded
        },
        raised: place.raised,
        banks: None,
        resize_min: None,
        value_w: n.value_w,
        id: BoxId::new(&n.key),
        rect: place.rect,
        ports,
        hidden: false,
        title: n.label.clone(),
        icon: None,
        header_h: metrics.head_h,
        look: BoxLook {
            fill,
            ..crate::node_canvas::schematic_look::node_look(visuals.text_color(), Some(stripe))
        },
        // Its item selected (SC-70) or the node picked: accent outline
        // (UIC-01).
        selected: (!n.piece && lit.items.contains(&n.id)) || lit.nodes.contains(&n.key),
        movable: true,
        // Plan 4.1: an item with a Mesh Stack goes into its stack level.
        opens,
    }
}

/// A node's detail line (a formula, a Math operation), cut to the node's
/// width; the tooltip has it all. Drawn with its node, so a node above
/// covers it (decision D-B).
fn paint_detail(f: &BoxFrame, details: &BTreeMap<&str, &str>, metrics: &Metrics, colour: Color32) {
    let zoom = f.transform.zoom;
    // A compact node has no room for it (NG-75).
    if zoom < LABEL_MIN_ZOOM || f.canvas_box.display == Display::Compact {
        return;
    }
    let Some(detail) = details.get(f.canvas_box.id.0.as_str()) else {
        return;
    };
    let width = f.canvas_box.rect[2];
    let fits = ((width - 2. * DETAIL_LEFT) / DETAIL_CHAR_W)
        .floor()
        .max(DETAIL_MIN_CHARS) as usize;
    let shown: String = if detail.chars().count() > fits {
        detail.chars().take(fits - 1).chain(['…']).collect()
    } else {
        (*detail).to_owned()
    };
    f.painter.text(
        f.rect.min + vec2(DETAIL_LEFT, metrics.head_h - 2.) * zoom,
        egui::Align2::LEFT_TOP,
        shown,
        egui::FontId::monospace(DETAIL_SIZE * zoom),
        colour,
    );
}

impl Operandi {
    /// The page on the canvas: draw it, then act on what it reports.
    pub(super) fn schematic_canvas(
        &mut self,
        ui: &mut Ui,
        page: PageId,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        // A wire dragged from the "+" menu shows the port it would make on
        // its node (NG-178b).
        let with_port = self.schematic.menu_wire.as_ref().map(|w| w.shown_in(view));
        let view = with_port.as_ref().unwrap_or(view);
        let metrics = Metrics::default();
        let (built, bars_view) = self.schematic_built(ui, page, view, &metrics);
        let fit = self
            .schematic
            .fit
            .take()
            .map(|only| self.schematic_fit_bounds(view, &metrics, only));
        let mut style = rig_style(ui);
        style.orientation = self.schematic_orientation();
        style.wire_spread = self.wire_spread_of();
        let frames = &self.schematic.frames;
        let menu = self.schematic.menu_wire.as_ref().map(|w| &w.from);
        let accepts =
            |a: &PortRef, b: &PortRef| super::stack_frame_events::accepts(frames, menu, a, b);
        let input = CanvasInput {
            model: &built.model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &accepts,
            tool: Some(self.schematic_tool()),
            outside_wire: menu.cloned(),
            // NG-126: the inside bars keep to the panel's edges at the view
            // the canvas ends on.
            pinned: self.schematic.inside.map(|id| {
                let panel = ui.available_rect_before_wrap();
                super::schematic_group_level::inside_pin(id, panel)
            }),
        };
        let (pan, zoom) = self.schematic.view(page);
        let mut canvas_view = CanvasView {
            pan,
            zoom,
            fitted: true,
        };
        let details: BTreeMap<&str, &str> = view
            .schematic
            .nodes
            .iter()
            .filter_map(|n| Some((n.key.as_str(), n.detail.as_deref()?)))
            .collect();
        let weak = ui.visuals().weak_text_color();
        let rings = super::schematic_ng_ports::rings(
            &self.editor.scene,
            &view.schematic,
            self.schematic.port_hover,
        );
        let vertical = self.schematic_vertical();
        let drop = self.schematic.group_drop.map(|(enter, leave)| {
            let key = |g: Option<u64>| g.map(graph_groups_key);
            (key(enter), key(leave))
        });
        let steps = self.schematic.steps.clone();
        let cells = self.value_cells(&built.model, None);
        let arrows = super::split_ports::arrows(view, &built.model);
        let can_split = matches!(page, PageId::Saved(_));
        let mut split = None;
        let mut edits = Vec::new();
        let mut extras = |ui: &mut Ui, f: BoxFrame| {
            if let Some((enter, leave)) = &drop {
                if enter.as_deref() == Some(f.canvas_box.id.0.as_str()) {
                    super::schematic_group_drag::paint_drop(ui, &f, true);
                } else if leave.as_deref() == Some(f.canvas_box.id.0.as_str()) {
                    super::schematic_group_drag::paint_drop(ui, &f, false);
                }
            }
            super::stack_frames::paint_mark(&f, &steps);
            paint_detail(&f, &details, &metrics, weak);
            cells.show(ui, &f, &mut edits);
            split = arrows.show(ui, &f, can_split).or(split.take());
            if let Some(ring) = rings.get(f.canvas_box.id.0.as_str()) {
                super::schematic_ng_ports::paint_ring(&f, *ring, vertical);
            }
        };
        let state = &mut self.schematic.canvas;
        let shown = show_with_box_extras(ui, state, &mut canvas_view, &input, fit, &mut extras);
        self.schematic
            .set_view(page, canvas_view.pan, canvas_view.zoom);
        self.value_cells_edit(edits);
        if let (Some(split), PageId::Saved(ws)) = (split, page) {
            lines.push(split.line(ws));
        }
        self.schematic_after_canvas(ui, &shown, &built, (page, view), &metrics, bars_view, lines);
    }

    /// The page's model as the canvas draws it: nodes, notes, groups,
    /// unfolded stacks and wires, with the view the port bars were laid
    /// out for.
    fn schematic_built(
        &mut self,
        ui: &mut Ui,
        page: PageId,
        view: &PageView,
        metrics: &Metrics,
    ) -> (RigModel, Option<crate::node_canvas::view::Transform>) {
        let items = self.editor.scene.selected_items();
        let lit = Lit {
            items: &items,
            nodes: &self.schematic.selected_nodes,
            wires: &self.schematic.selected_wires,
        };
        let look = NodeLook {
            scene: &self.editor.scene,
            compact: self.schematic_compact(),
            expanded: self.schematic.expanded.as_deref(),
            metrics,
            vertical: self.schematic_vertical(),
        };
        let mut built = rig_model(ui, &look, view, &lit);
        // NG-90a: item nodes show their items' icons.
        super::node_icons::add_rig_icons(
            ui,
            &self.editor.scene,
            &view.schematic,
            self.schematic.view(page).1,
            &mut built.model,
        );
        self.schematic_box_marks(page, view, &mut built.model);
        self.schematic_note_boxes(ui, page, &mut built.model);
        super::schematic_ng_ports::add_instances(
            ui,
            &look,
            view,
            page,
            (
                &self.schematic.selected_nodes,
                &self.schematic.selected_port_wires,
            ),
            (
                self.schematic_vertical(),
                self.ui_preferences.graph_port_links,
                self.schematic.port_hover,
            ),
            &mut built,
        );
        self.schematic_inside_check();
        let (bars_view, inside) = self.schematic_bars_view(ui, page);
        super::schematic_groups::add_groups(
            ui,
            &self.editor.scene,
            view,
            page,
            (
                &self.schematic.selected_nodes,
                self.schematic_vertical(),
                inside,
            ),
            &mut built,
        );
        self.schematic_bank_hide(&mut built);
        // NG-465: the page's unfolded Mesh Stacks, in frames.
        self.stack_frames_add(ui, page, &mut built);
        super::schematic_groups::refit(
            &self.editor.scene,
            view,
            page,
            self.schematic_vertical(),
            &mut built,
        );
        #[cfg(test)]
        {
            let frames = built.model.boxes.iter();
            self.schematic.group_rects = frames
                .filter_map(|b| {
                    let id = operandi_core::rigging::graph_groups::parse_key(&b.id.0)?;
                    Some((id, b.page_rect()))
                })
                .collect();
        }
        // NG-75a: every node shows its whole name, compact or expanded.
        crate::node_canvas::compact_fit::fit_titles(
            ui,
            &mut built.model,
            rig_style(ui).paint.title.size,
        );
        // Elbows on the wires as finally drawn (NG-135c).
        self.schematic_elbow_fill(page, &mut built);
        super::split_ports::land(&mut built);
        self.schematic_group_feedback(ui, &built);
        (built, bars_view)
    }

    /// Everything the canvas reported this frame, acted on in order: the
    /// view, drops, wires, events, popups, hover and the side panels.
    #[allow(clippy::too_many_arguments)]
    fn schematic_after_canvas(
        &mut self,
        ui: &mut Ui,
        shown: &CanvasOutput,
        built: &RigModel,
        (page, view): (PageId, &PageView),
        metrics: &Metrics,
        bars_view: Option<crate::node_canvas::view::Transform>,
        lines: &mut Vec<String>,
    ) {
        self.schematic_after_view(ui, shown, &built.model, page, lines);
        // The port bars were laid out with the view as it stood; the canvas
        // pins their box to the final view (`pinned`), and when that view
        // changed (a fit, a zoom) the rest of the layout catches up at once
        // rather than at the next pointer move (NG-126).
        if self.schematic.inside.is_some() && bars_view != Some(shown.transform) {
            ui.ctx().request_repaint();
        }
        self.schematic_dropped_channels(ui, shown, built, page, view, lines);
        self.schematic_dropped_items(ui, shown, page, view, lines);
        self.schematic_add_pressed(shown, &view.schematic);
        self.schematic_track_menu_wire(shown);
        self.schematic_events(shown, built, page, view, metrics, lines);
        self.stack_frames_popups(ui, shown.transform, shown.response.hovered());
        self.schematic_hover(shown, view, &built.model);
        self.schematic.port_hover = shown
            .hover
            .node
            .as_ref()
            .and_then(|b| operandi_core::rigging::graph_ports::parse_key(&b.0))
            .map(|(id, _)| id);
        self.schematic_port_properties(ui, shown.response.rect, view, lines);
        self.schematic_group_properties(ui, shown.response.rect, view, lines);
        self.schematic_bank_rename(ui, lines);
        if shown.response.hovered() {
            self.schematic_group_keys(ui, lines);
        }
        self.schematic_note(ui, shown);
        self.schematic_note_editor(ui, shown.transform, lines);
        let mid = shown.transform.to_page(shown.response.rect.center());
        self.schematic.centre = [mid.x, mid.y];
    }

    /// The port bars inside a group frame the canvas as it was last
    /// drawn, at this frame's pan and zoom (NG-126): that view, and the
    /// group's frame in it.
    fn schematic_bars_view(
        &self,
        ui: &Ui,
        page: PageId,
    ) -> (
        Option<crate::node_canvas::view::Transform>,
        Option<(u64, Rect)>,
    ) {
        // Snapped as the canvas draws (`Transform::snapped`), so an unmoved
        // view compares equal to the one the canvas ends on.
        let bars_view = self.schematic.transform.map(|last| {
            let (pan, zoom) = self.schematic.view(page);
            crate::node_canvas::view::Transform { pan, zoom, ..last }.snapped()
        });
        let inside = bars_view.and_then(|t| {
            super::schematic_group_level::inside_frame(
                self.schematic.inside,
                ui.available_rect_before_wrap(),
                t,
            )
        });
        (bars_view, inside)
    }

    /// Fit (SC-66): the page area of every placed node, or with `only` the
    /// picked node and the selected items' nodes.
    fn schematic_fit_bounds(&self, view: &PageView, metrics: &Metrics, only: bool) -> Rect {
        let selected_items = self.editor.scene.selected_items();
        let mut bounds = Rect::NOTHING;
        let scene = &self.editor.scene;
        let inside = self.schematic.inside;
        for (k, p) in &view.positions {
            // Inside a group, only its nodes (NG-216).
            if inside.is_some_and(|g| !operandi_core::rigging::graph_groups::inside(scene, k, g)) {
                continue;
            }
            let keep = !only
                || self.schematic.selected_nodes.contains(k)
                || k.strip_prefix("item:")
                    .and_then(|id| id.parse().ok())
                    .is_some_and(|id| selected_items.contains(&id));
            if !keep {
                continue;
            }
            let node = view.schematic.nodes.iter().find(|n| &n.key == k);
            let [w, h] = node.map_or([metrics.node_w, 40.], |n| {
                super::stack_frames::rig_expanded_size(scene, n, metrics)
            });
            let [x, y] = *p;
            bounds = bounds.union(Rect::from_min_size(pos2(x, y), vec2(w, h)));
        }
        // Room for the port bars along the edges (NG-126).
        if let Some(g) = inside {
            let vertical = self.schematic_vertical();
            let r = operandi_core::rigging::graph_group_arrange::room(
                scene,
                &view.schematic,
                g,
                vertical,
            );
            if vertical {
                bounds.min.y -= r.left;
                bounds.max.y += r.right;
            } else {
                bounds.min.x -= r.left;
                bounds.max.x += r.right;
            }
        }
        bounds
    }

    /// #54: channels dragged from Properties and let go here show as ports
    /// of their items, which come onto the page at the drop.
    fn schematic_dropped_channels(
        &mut self,
        ui: &Ui,
        shown: &CanvasOutput,
        built: &RigModel,
        page: PageId,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        // take_payload empties the slot whatever its type: ask first, so
        // dropped items reach schematic_dropped_items.
        if egui::DragAndDrop::has_payload_of_type::<crate::form::rows::ChannelDrag>(ui.ctx())
            && let Some(drag) = shown
                .response
                .dnd_release_payload::<crate::form::rows::ChannelDrag>()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let at = shown.transform.to_page(p);
            let input = self.schematic_drop_side(built, &drag, at);
            if let Some(line) = self.schematic_channels_line_as(&drag, at, input) {
                self.schematic_on_page(page, view, line, lines);
            }
        }
    }

    /// NG-177: channels dropped on the upstream half of their own item's
    /// node (left, or top when the flow is vertical) map as inputs;
    /// anywhere else, as outputs.
    fn schematic_drop_side(
        &self,
        built: &RigModel,
        drag: &crate::form::rows::ChannelDrag,
        at: Pos2,
    ) -> bool {
        let Some(item) = drag
            .channels
            .first()
            .and_then(|c| c.split_once(':'))
            .map(|(i, _)| format!("item:{i}"))
        else {
            return false;
        };
        let Some(b) = built.model.boxes.iter().rev().find(|b| {
            let [x, y, w, h] = b.rect;
            !b.hidden && at.x >= x && at.x <= x + w && at.y >= y && at.y <= y + h
        }) else {
            return false;
        };
        let [x, y, w, h] = b.rect;
        b.id.0 == item
            && match self.schematic_orientation() {
                Orientation::Horizontal => at.x < x + w / 2.,
                Orientation::Vertical => at.y < y + h / 2.,
            }
    }

    /// The canvas's gestures as Schematic lines: a node place on release,
    /// a wire on a drop onto an input, select on click (SC-70), bring a
    /// stub's node beside on double-click (SC-14), the menu, and Delete.
    fn schematic_events(
        &mut self,
        shown: &CanvasOutput,
        built: &RigModel,
        page: PageId,
        view: &PageView,
        metrics: &Metrics,
        lines: &mut Vec<String>,
    ) {
        // A double-click on a stub doesn't also count as a click.
        let stub_double = shown.events.iter().any(|e| {
            matches!(e, CanvasEvent::DoubleClicked(h)
                if stub_of(view, h).is_some_and(|s| view.positions.contains_key(&s.node)))
        });
        let mut deleted = std::mem::take(&mut self.schematic.delete_requested);
        if deleted {
            self.schematic_delete(page, view, lines);
        }
        let (mods, escape) = shown
            .response
            .ctx
            .input(|i| (i.modifiers, i.key_pressed(egui::Key::Escape)));
        // Esc over the canvas puts the cut tool away (NG-184a).
        if escape && shown.response.hovered() && self.schematic.cut_armed {
            self.schematic.cut_armed = false;
            self.status = "Cut cancelled".into();
        }
        // Boxes that moved along with the dragged one (NG-210): saved in
        // the same line as it, so the whole move is one undo step.
        let mut moved_with = Vec::new();
        let at = (shown.transform, shown.response.hover_pos());
        let mut plus = None;
        for event in &shown.events {
            // A rig wire let go on a "+" inside an unfolded stack goes on
            // as one to its mesh (or item), then opens that node's menu.
            let event = &self.stack_plus_event(event, &mut plus);
            if self.stack_frames_events(event, built, (page, at.0, at.1), lines) {
                continue;
            }
            // A frame's value ports go back to the mesh node's channels.
            let event = &super::stack_frames::rig_event(event);
            if self.schematic_elbow_event(event, built, at, lines) {
                continue;
            }
            if self.schematic_select_event(event, built, &mut moved_with, lines) {
                continue;
            }
            match event {
                CanvasEvent::Refused(why) => self.status = why.clone(),
                CanvasEvent::MoveEnded {
                    id,
                    to,
                    end: MoveEnd::Finished,
                    ..
                } => {
                    let moved = std::mem::take(&mut moved_with);
                    let cx = MoveCx {
                        built,
                        view,
                        page,
                        mods,
                    };
                    self.schematic_move_ended(&cx, &id.0, *to, moved, lines);
                }
                CanvasEvent::WireDropped {
                    from,
                    drop: WireDrop::Compatible { to },
                    ..
                } if to.side != from.side => {
                    // Drawn from either end: the output feeds the input.
                    let (out, inp) = if from.side == Side::Output {
                        (from, to)
                    } else {
                        (to, from)
                    };
                    // From a nodegraph port's giving instance: one more
                    // input fed from it (NG-189).
                    if self.schematic_port_dropped(page, view, out, inp, lines) {
                        continue;
                    }
                    // Through group ports, or refused when it would skip
                    // them (NG-55).
                    if let Some(r) = self.schematic_group_wire(page, view, out, inp) {
                        match r {
                            Ok(more) => lines.extend(more),
                            Err(e) => self.status = e,
                        }
                        continue;
                    }
                    let pointer = shown.response.hover_pos();
                    let model = &view.schematic;
                    let (from_key, to_key) = (&out.node.0, &inp.node.0);
                    self.schematic_drop(
                        model, from_key, &out.port, to_key, &inp.port, pointer, lines,
                    );
                }
                CanvasEvent::WireDropped {
                    from,
                    lifted: None,
                    drop: WireDrop::Empty,
                } => self.schematic_empty_drop(shown, view, page, from, lines),
                CanvasEvent::Clicked(hits) if !stub_double => {
                    let at = shown.response.hover_pos();
                    // A click while the channel menu is open only closes
                    // it; it doesn't also select or deselect.
                    if self.schematic_add_clicked(hits, &view.schematic, at)
                        || self.schematic.pick.is_some()
                    {
                        continue;
                    }
                    if self.schematic_group_clicked(hits, built, (page, shown.transform, at), lines)
                    {
                        continue;
                    }
                    self.schematic_clicked(hits, built, mods, lines);
                }
                // NG-128b: the ✕ beside an unwired mapped channel unmaps it.
                CanvasEvent::RemovePort(port)
                    if let Some(g) =
                        operandi_core::rigging::graph_groups::parse_key(&port.node.0) =>
                {
                    // NG-128a: an unused group port.
                    let key = port.port.split_once(':').map_or("", |(_, k)| k);
                    lines.push(format!(
                        "operandi.graph.groupPortRemove group:{g} port:{{{key}}}"
                    ));
                }
                CanvasEvent::RemovePort(port) => {
                    // The channel's other side stays (NG-17b).
                    lines.push(format!(
                        "operandi.graph.map node:{} channel:{{{}}} as:none side:{}",
                        port.node.0,
                        port.port,
                        port.side.word()
                    ));
                }
                CanvasEvent::Resized { id, size } => {
                    Self::schematic_note_resized(&id.0, *size, lines);
                }
                CanvasEvent::OpenLevel(id)
                    if let Some(g) = operandi_core::rigging::graph_groups::parse_key(&id.0) =>
                {
                    self.schematic_group_open_tab(page, g);
                }
                CanvasEvent::OpenLevel(id) if id.0.starts_with("item:") => {
                    // Plan 4.1: into the item's Mesh Stack (NG-153).
                    lines.push(format!(
                        "operandi.graph.openLevel level:stack:{}",
                        &id.0[5..]
                    ));
                }
                CanvasEvent::DoubleClicked(hits) => {
                    self.schematic_double_clicked(view, metrics, page, hits, mods, lines);
                }
                CanvasEvent::ContextMenu { hits, screen, .. } => {
                    let node = hits.node.as_ref().map(|b| b.0.clone()).unwrap_or_default();
                    self.schematic.menu = Some((node, *screen));
                }
                CanvasEvent::DeleteKey { .. } if !deleted => {
                    deleted = true;
                    self.schematic_delete(page, view, lines);
                }
                _ => {}
            }
        }
        self.stack_plus_scope(plus);
    }

    /// A double-click on the canvas: type a note's text or a bank port's
    /// name in place, bring a stub's node beside (SC-14), or expand or
    /// shrink a compact node (NG-76a). It never opens a group or a level:
    /// their marks do.
    fn schematic_double_clicked(
        &mut self,
        view: &PageView,
        metrics: &Metrics,
        page: PageId,
        hits: &Hits,
        mods: egui::Modifiers,
        lines: &mut Vec<String>,
    ) {
        if self.schematic_note_edit_start(hits.node.as_ref()) {
            // NG-184c: a note's text is typed in place.
        } else if self.schematic_bank_rename_start(hits, view) {
            // NG-127e: a port's name in its bank is typed in.
        } else if let Some(line) = self.schematic_bring_beside(view, metrics, page, hits) {
            lines.push(line);
        } else if let (Some(node), None, false) = (&hits.node, &hits.port, mods.any()) {
            if operandi_core::rigging::graph_groups::parse_key(&node.0).is_some() {
                self.status =
                    "A double-click expands a node: click the group's \u{25be} or \u{25b8} mark to close or open it"
                        .into();
                return;
            }
            if !self.schematic_compact() {
                self.status = "This page's nodes are all expanded".into();
                return;
            }
            // NG-76a: a plain double-click on a compact page
            // expands or shrinks a node (Shift- and Cmd-clicks
            // in a row only select, NG-160).
            lines.push(format!(
                "operandi.graph.display node:{} display:toggle",
                node.0
            ));
        }
    }

    /// A wire let go on no port: on a group's bank it makes a port there,
    /// wired to it (NG-127e); elsewhere an output's offers a new
    /// nodegraph port (NG-188) and an input's lists the ports it can use
    /// (NG-189).
    fn schematic_empty_drop(
        &mut self,
        shown: &CanvasOutput,
        view: &PageView,
        page: PageId,
        from: &PortRef,
        lines: &mut Vec<String>,
    ) {
        if let Some((frame, input)) = &shown.hover.bank
            && let Some(g) = operandi_core::rigging::graph_groups::parse_key(&frame.0)
        {
            match self.schematic_bank_drop(page, view, (from, g, *input)) {
                Ok(more) => lines.extend(more),
                Err(e) => self.status = e,
            }
            return;
        }
        if operandi_core::rigging::graph_ports::parse_key(&from.node.0).is_some() {
            return;
        }
        if let Some(at) = shown.response.ctx.input(|i| i.pointer.latest_pos()) {
            self.schematic_port_draft(from, at, shown.transform);
            self.schematic_port_choice_open(from, at, shown.transform);
        }
    }

    /// A click on a group's own controls: IN or OUT makes a port with
    /// nothing wired, `none` until it is (NG-127e); the ▾ / ▸ mark closes
    /// or opens it (NG-127a). True when it was one.
    fn schematic_group_clicked(
        &mut self,
        hits: &Hits,
        built: &RigModel,
        (page, transform, at): (PageId, crate::node_canvas::view::Transform, Option<Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        if let Some(line) = super::schematic_group_wire::slot_click(hits) {
            lines.push(line);
            return true;
        }
        if let (Some(node), Some(at)) = (&hits.node, at)
            && let Some(id) = super::schematic_groups::on_go_in(built, node, transform, at)
        {
            self.schematic_group_open_tab(page, id);
            return true;
        }
        matches!((&hits.node, at), (Some(node), Some(at))
            if super::schematic_groups::on_mark(built, node, transform, at)
                && self.schematic_group_toggle(page, node, lines))
    }

    /// NG-81: a group's go-in mark opens it in a new tab.
    fn schematic_group_open_tab(&mut self, page: PageId, group: u64) {
        let tab = crate::nodes::schematic_tabs::Tab::Group(page, group);
        self.schematics.current_mut().tabs.open_new(tab.clone());
        self.schematic_show_tab(&tab);
    }

    /// SC-14: a double-clicked stub brings the other end onto the page
    /// beside its node.
    fn schematic_bring_beside(
        &mut self,
        view: &PageView,
        metrics: &Metrics,
        page: PageId,
        hits: &Hits,
    ) -> Option<String> {
        let stub = stub_of(view, hits)?;
        let p = view.positions.get(&stub.node)?;
        let side = if stub.output { 1. } else { -1. };
        let x = p[0] + side * (metrics.node_w + metrics.gap_x);
        Some(self.schematic_save_line(page, view, &[(stub.other.clone(), [x, p[1]])]))
    }

    /// Hovering a piece says what it is and what it drives; hovering a
    /// stub says where its wire goes. Not while a node or wire is dragged.
    fn schematic_hover(&self, shown: &CanvasOutput, view: &PageView, model: &CanvasModel) {
        if matches!(
            self.schematic.canvas.preview(),
            Preview::Move { .. } | Preview::Wire { .. }
        ) {
            return;
        }
        // A port's or a wire's live value (NG-137).
        if let Some(tip) = self.schematic_value_tip(&shown.hover, view, model) {
            shown.response.clone().on_hover_text_at_pointer(tip);
            return;
        }
        let model = &view.schematic;
        let hovered = shown.hover.node.as_ref().map(|b| b.0.as_str());
        if let Some(n) = model
            .nodes
            .iter()
            .find(|n| Some(n.key.as_str()) == hovered && n.piece)
        {
            let label = |k: &str| {
                model
                    .nodes
                    .iter()
                    .find(|n| n.key == k)
                    .map_or_else(|| k.to_owned(), |n| n.label.clone())
            };
            let mut tip = n.label.clone();
            if let Some(d) = &n.detail {
                tip.push_str(&format!("\n{d}"));
            }
            for w in model.wires.iter().filter(|w| w.from == n.key) {
                tip.push_str(&format!("\nDrives {} {}", label(&w.to), w.to_port));
            }
            shown.response.clone().on_hover_text_at_pointer(tip);
        } else if let Some(tip) =
            hovered.and_then(|k| super::schematic_ng_ports::port_tip(&self.editor.scene, view, k))
        {
            shown.response.clone().on_hover_text_at_pointer(tip);
        } else if let Some(stub) = stub_of(view, &shown.hover) {
            shown.response.clone().on_hover_text_at_pointer(format!(
                "Wired to {}, not on this page. Double-click to bring it here.",
                stub.other
            ));
        }
    }

    /// What the last Add did (Jason, 2026-11-25), at the page's bottom left.
    fn schematic_note(&self, ui: &Ui, shown: &CanvasOutput) {
        if let Some(note) = &self.schematic.note {
            ui.painter_at(shown.response.rect).text(
                shown.response.rect.left_bottom() + vec2(8., -8.),
                egui::Align2::LEFT_BOTTOM,
                note,
                egui::FontId::proportional(12.),
                ui.visuals().weak_text_color(),
            );
        }
    }
}

/// The page stub a canvas hit names (stub ids are their index).
fn stub_of<'v>(view: &'v PageView, hits: &Hits) -> Option<&'v schematic_pages::Stub> {
    let i: usize = hits.stub.as_ref()?.parse().ok()?;
    view.stubs.get(i)
}

fn graph_groups_key(id: u64) -> String {
    operandi_core::rigging::graph_groups::group_key(id)
}

/// What a finished move needs from the frame.
struct MoveCx<'a> {
    built: &'a RigModel,
    view: &'a PageView,
    page: PageId,
    mods: egui::Modifiers,
}

impl Operandi {
    /// A finished node move: the places to save (with what moved along,
    /// NG-210), and with Cmd a change of group (NG-218), in one step.
    fn schematic_move_ended(
        &mut self,
        cx: &MoveCx,
        id: &str,
        to: [f32; 2],
        mut moved_with: Vec<(String, [f32; 2])>,
        lines: &mut Vec<String>,
    ) {
        let MoveCx {
            built,
            view,
            page,
            mods,
        } = *cx;
        let mut places = vec![(id.to_owned(), to)];
        places.append(&mut moved_with);
        // The expanded node is drawn around its centre; save the compact
        // node's corner (NG-76a).
        for (key, at) in &mut places {
            *at = built.saved_place(key, *at);
        }
        // NG-218: a Cmd drag (not Cmd+Shift) also moves the nodes in or
        // out of a group, in the same undo step.
        let others: Vec<String> = places[1..].iter().map(|(k, _)| k.clone()).collect();
        let regroup = (mods.command && !mods.shift)
            .then(|| {
                super::schematic_group_drag::drop_line(&self.editor.scene, built, id, to, &others)
            })
            .flatten();
        // A group's members move with it (NG-127).
        self.schematic_group_moves(built, view, &mut places);
        // Elbows of wires whose both ends moved go with them (NG-135c).
        let elbows =
            super::schematic_elbows_ui::move_lines(&self.editor.scene, page, view, &places);
        // Nodegraph port instances move by their own command.
        Self::schematic_port_moves(page, &mut places, lines);
        // Notes too (NG-184c).
        Self::schematic_note_moves(&mut places, lines);
        let mut step = vec![];
        if !places.is_empty() {
            step.push(self.schematic_save_line(page, view, &places));
        }
        step.extend(elbows);
        if let Some((line, status)) = regroup {
            step.push(line);
            // The status bar is rewritten when the lines run; the canvas
            // note stays.
            self.schematic.note = Some(status);
            lines.extend(super::schematic_select::folded("Move to Group", step));
        } else {
            lines.extend(super::schematic_select::folded("Move Nodes", step));
        }
    }
}

impl Operandi {
    /// The shortest wire handle: the user's Gap, Arrange's safe zone
    /// (NG-130b), so far-apart nodes sideways get short bends, not loops.
    pub(super) fn wire_spread_of(&self) -> f32 {
        f32::from(self.ui_preferences.arrange_safe_zone)
    }
}
