//! The Material Node View's editable board on the shared node canvas
//! (One Schematic step 3). Each frame it builds a `CanvasModel` from the
//! group's `Board` (UIC-244: drawn from the scene, never a copy), shows
//! it with the board's own style preset, draws the value cells and
//! padlocks the canvas doesn't know about, and turns the canvas's events
//! into the same `BoardAction`s the board made before (NE-01..NE-17).
//! The gestures, menus and commands are unchanged; the step 3 plan's
//! decisions D1-D8 name the canvas options that keep them so.
use crate::node_canvas::canvas::{BoxFrame, CanvasInput, CanvasOutput, show_with_box_extras};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::marking::CanvasTool;
use crate::node_canvas::model::{
    BoxId, CanvasBox, CanvasModel, DotShape, Interaction, Port, PortDrag, PortRef, Side, Stub, Wire,
};
use crate::node_canvas::nav::SimpleNav;
use crate::node_canvas::style::{
    CanvasStyle, DragHit, FitMargin, FitStyle, HeaderCorners, HitRadius, KeyFocus, PanAnchor,
    PortPick, SmallText, StubColour, StubRing, StubStyle, TextSize, WireWidth, ZoomLimits,
};
use crate::node_canvas::view::{CanvasView, Transform};
use crate::nodes::material_look;
use crate::nodes::node_edit_ui::{BoardAction, BoardState, board_menu, box_value};
use crate::nodes::node_material_ui::GraphWindow;
use crate::theme;
use eframe::egui::{
    Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2,
};
use operandi_core::kit_links;
use operandi_core::node_view::{self, NodeEdit, Target};
use operandi_core::node_view_board::{Board, Link, NodeBox, Role, Socket, Value};
use operandi_core::shader_tree::{NodeId, NodeKind, ShaderTree};

/// A box's width, in page units.
const NODE_W: f32 = 190.;
/// Each port row's height, and where the rows start below a box's top,
/// in page units. A port sits in the middle of its row.
const ROW: f32 = 18.;
const HEAD: f32 = 26.;
/// Space below the last row, in page units.
const FOOT: f32 = 6.;
/// The header band's height, in page units.
const HEADER_H: f32 = 22.;
/// Unplaced boxes: the gap between a column's boxes and between columns,
/// in page units.
const ROW_GAP: f32 = 30.;
const COLUMN_GAP: f32 = 70.;
/// Port dots' radius, in page units.
const INPUT_RADIUS: f32 = 3.;
const OUTPUT_RADIUS: f32 = 3.5;
/// Space between a box's edge and a port label or value, in page units.
const TEXT_PAD: f32 = 7.;
/// Hit radii in points: `base * max(zoom, 0.6)`.
const HIT_MIN_ZOOM: f32 = 0.6;
const INPUT_HIT: f32 = 9.;
const OUTPUT_HIT: f32 = 8.;
const STUB_HIT: f32 = 8.;
/// A stub's tail, ring and dot, in page units (NE-07).
const STUB_TAIL: f32 = 24.;
const STUB_RADIUS: f32 = 4.;
const STUB_DOT: f32 = 1.5;
/// Box corner rounding, in page units.
const CORNER: f32 = 4.;
/// Links' width, and the wire being drawn's, in points.
const WIRE_WIDTH: f32 = 1.5;
const DRAG_WIDTH: f32 = 2.;
/// Wheel and pinch stay inside these; a first-show fit inside its own.
const ZOOM: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
const FIT: FitStyle = FitStyle {
    margin: FitMargin::PadBounds(80.),
    zoom: ZoomLimits { min: 0.2, max: 1.3 },
};
/// Titles: 11 page units, held to 6-16 points.
const TITLE: TextSize = TextSize {
    size: 11.,
    min: 6.,
    max: 16.,
    small: SmallText::Clamp,
};
/// Port labels and values: 10 page units, held to 5-14 points.
const LABEL: TextSize = TextSize {
    size: 10.,
    min: 5.,
    max: 14.,
    small: SmallText::Clamp,
};
/// Value cells are edited on the box only from this zoom (NE-01).
const VALUE_MIN_ZOOM: f32 = 0.6;
/// A value cell: from this share of the box's width, this share of a
/// row tall above and below the port, and `VALUE_PAD` short of the edge.
const VALUE_LEFT: f32 = 0.48;
const VALUE_HALF_HEIGHT: f32 = 0.45;
const VALUE_PAD: f32 = 6.;
/// A dimmed box's fade (NE-14), and the least its fill fades.
const DIM: f32 = 0.45;
const FILL_MIN: f32 = 0.8;
/// Theme tints (gamma multipliers).
const UNTARGETED_PORT: f32 = 0.4;
/// A part's dot while its port has a whole wire on that side (NG-123).
const BLOCKED_PART: f32 = 0.35;
const INPUT_LABEL: f32 = 0.85;
const OUTPUT_LABEL: f32 = 0.6;
const VALUE_TEXT: f32 = 0.6;
const DRIVEN_TEXT: f32 = 0.4;
const LOCKED_WIRE: f32 = 0.35;
const PADLOCK: f32 = 0.7;
/// A split port's arrow (NG-120): half its click area's width, in page
/// units; a part row's indent under its port (NG-121).
const ARROW_HALF: f32 = 6.;
const PART_INDENT: &str = "    ";
/// The room between a port's label and its parts badge (NG-122), in
/// page units.
const BADGE_GAP: f32 = 4.;
/// The padlock (NE-05), in page units: its place left of the header's
/// right end, its shackle radius and its body; in points its stroke and
/// rounding.
const PADLOCK_INSET: f32 = 10.;
const SHACKLE: f32 = 2.5;
const PADLOCK_BODY: [f32; 2] = [8., 6.];
const PADLOCK_STROKE: f32 = 1.2;
const PADLOCK_ROUND: f32 = 1.;
/// What the board says when a gesture can't do what was asked.
const ONLY_FREE_OUTPUTS: &str =
    "Only free nodes' and kit nodes' outputs take new wires; the layers stack in the Shader Tree";
const MIXING_LOCKED: &str = "Mixing nodes are locked: reorder layers in the Shader Tree";
const TYPES_DONT_FIT: &str = "Those types don't fit: nothing was wired";
/// The one output a free node's wires leave from.
const OUT: &str = "out";

/// The canvas: boxes, rows, wires and stubs; drag to move, wire, pan.
pub(crate) fn board_canvas(
    ui: &mut Ui,
    board: &Board,
    tree: &ShaderTree,
    group: NodeId,
    w: &mut GraphWindow,
    out: &mut Vec<BoardAction>,
) {
    let mut model = board_model(board, w.board.selected.as_deref());
    for b in &mut model.boxes {
        b.opens = opens_level(tree, &b.id.0).is_some();
    }
    for wire in &mut model.wires {
        let link = link_of(board, &wire.id);
        wire.selected = link.is_some() && link == w.board.selected_wire.as_ref();
    }
    let now = ui.input(|i| i.time);
    if let Some(slide) = &w.board.slide {
        if slide.apply(&mut model, now) {
            ui.ctx().request_repaint();
        } else {
            w.board.slide = None;
        }
    }
    let before = model.clone();
    let style = board_style();
    // `zoom` 0 means "not framed yet" (opening another group resets it).
    let mut view = CanvasView {
        pan: w.pan,
        zoom: w.zoom,
        fitted: w.zoom > 0.,
    };
    let fit = (!view.fitted).then(|| fit_bounds(&model));
    let accepts = |from: &PortRef, to: &PortRef| accepts(board, tree, group, from, to);
    let input = CanvasInput {
        model: &model,
        style: &style,
        nav: &SimpleNav,
        accepts: &accepts,
        tool: w.board.cut_armed.then_some(CanvasTool::Cut),
        outside_wire: None,
        pinned: None,
    };
    // Value cells and padlocks are drawn with each box, so a box above
    // covers them as it covers the box (as the board did before the move).
    // Their actions still follow the gesture's, as before.
    let mut cell_actions = Vec::new();
    let mut extras =
        |ui: &mut Ui, f: BoxFrame| box_extras(ui, board, tree, group, &f, &mut cell_actions);
    let shown = show_with_box_extras(ui, &mut w.canvas, &mut view, &input, fit, &mut extras);
    w.pan = view.pan;
    w.zoom = view.zoom;
    let moving = moving_box(&w.canvas, &shown);
    act_on_events(board, tree, group, &mut w.board, &shown.events, out);
    if let Some((name, at)) = moving {
        out.push(BoardAction::Edit(NodeEdit::Move {
            places: vec![(name, [f64::from(at[0]), f64::from(at[1])])],
            continuing: w.board.moved,
        }));
        w.board.moved = true;
    }
    out.append(&mut cell_actions);
    // Esc over the board puts the cut line away (NG-184a).
    if shown.response.hovered() && ui.input(|i| i.key_pressed(Key::Escape)) {
        w.board.cut_armed = false;
    }
    keys(ui, &style, &shown, (board, tree, group), &w.board, out);
    board_menu(&shown.response, board, tree, group, &w.board, out);
    // NG-124: a port split or joined this frame slides its rows from
    // where they are now.
    if out
        .iter()
        .any(|a| matches!(a, BoardAction::Edit(NodeEdit::SetSplit { .. })))
    {
        w.board.slide = Some(Slide::start(&before, now));
    }
}

/// NG-124: after a port is split or joined, every row and box height
/// moves from where it was to its new place in `SLIDE` seconds (under
/// 150 ms), the box's top-left staying put; new part rows come out of
/// their port's row.
#[derive(Clone, Debug)]
pub(crate) struct Slide {
    started: f64,
    rows: std::collections::HashMap<(String, String, bool), f32>,
    heights: std::collections::HashMap<String, f32>,
}

/// How long rows slide (NG-124: under 150 ms), in seconds.
const SLIDE: f64 = 0.12;

impl Slide {
    pub(crate) fn start(model: &CanvasModel, now: f64) -> Self {
        let mut rows = std::collections::HashMap::new();
        let mut heights = std::collections::HashMap::new();
        for b in &model.boxes {
            heights.insert(b.id.0.clone(), b.rect[3]);
            for p in &b.ports {
                rows.insert((b.id.0.clone(), p.name.clone(), p.side == Side::Input), p.y);
            }
        }
        Self {
            started: now,
            rows,
            heights,
        }
    }

    /// Moves `model`'s rows and heights part of the way; false once done.
    pub(crate) fn apply(&self, model: &mut CanvasModel, now: f64) -> bool {
        let t = ((now - self.started) / SLIDE).clamp(0., 1.) as f32;
        if t >= 1. {
            return false;
        }
        // Ease out: fast start, soft landing.
        let k = 1. - (1. - t) * (1. - t);
        let lerp = |a: f32, b: f32| a + (b - a) * k;
        for b in &mut model.boxes {
            let id = b.id.0.clone();
            if let Some(h) = self.heights.get(&id) {
                b.rect[3] = lerp(*h, b.rect[3]);
            }
            for p in &mut b.ports {
                let key = |name: &str| (id.clone(), name.to_string(), p.side == Side::Input);
                let from = self.rows.get(&key(&p.name)).or_else(|| {
                    // A new part row starts on its port's row.
                    let (port, _) = operandi_core::nodes::material_parts::split(&p.name);
                    self.rows.get(&key(port))
                });
                if let Some(from) = from {
                    p.y = lerp(*from, p.y);
                }
            }
        }
        true
    }
}

/// The layer a box goes into as a level (NG-81, One Schematic 5A): a Node
/// Material layer's graph, or a Material Group inside this one.
pub(crate) fn opens_level(tree: &ShaderTree, name: &str) -> Option<NodeId> {
    let (id, false) = node_view::layer_of(name)? else {
        return None;
    };
    match tree.get(id).map(|n| &n.kind) {
        Some(NodeKind::NodeMaterial(m)) if m.graph.is_some() => Some(id),
        Some(NodeKind::Group(_)) => Some(id),
        _ => None,
    }
}

/// The box being moved and where to, while the drag is held: the board
/// moves it every frame (later frames fold into the first, NE-16). A
/// move the canvas loses (the board closed mid-drag) stops where it was
/// last moved, as before (D6).
fn moving_box(
    state: &crate::node_canvas::gesture::CanvasState,
    shown: &CanvasOutput,
) -> Option<(String, [f32; 2])> {
    match state.preview() {
        crate::node_canvas::gesture::Preview::Move { id, to } if shown.response.dragged() => {
            Some((id.0, to))
        }
        _ => None,
    }
}

/// The page area a first show frames: every box, hidden ones too. An
/// empty board frames the page origin.
fn fit_bounds(model: &CanvasModel) -> Rect {
    let bounds = model.page_bounds(|_| true);
    if bounds.is_negative() {
        Rect::from_min_max(Pos2::ZERO, Pos2::ZERO)
    } else {
        bounds
    }
}

/// The board's look and feel on the canvas. Built each frame, since the
/// theme's colours are live.
pub(crate) fn board_style() -> CanvasStyle {
    let scaled = |base| HitRadius::Scaled {
        base,
        min_zoom: HIT_MIN_ZOOM,
    };
    let mut style = CanvasStyle {
        zoom: ZOOM,
        fit: FIT,
        // `screen = page * zoom + pan`: the pan includes the panel's place.
        anchor: PanAnchor::Screen,
        input_hit: scaled(INPUT_HIT),
        output_hit: scaled(OUTPUT_HIT),
        port_pick: PortPick::OutputsFirst,
        drag_hit: DragHit::Started,
        edit_any_button: true,
        // The cut line, as on the rig (NG-184a); right-drag still moves.
        middle_cuts: true,
        drops_other_side: true,
        stub: StubStyle::Tail { length: STUB_TAIL },
        stub_hit: scaled(STUB_HIT),
        keys: KeyFocus::HoveredOrFocusedOffAreas,
        ..CanvasStyle::default()
    };
    let p = &mut style.paint;
    // The card look (plan 3.5, NG-90b): the rig's page, dot grid and node
    // cards; wires show their direction and unwired ports fade (NG-130a,
    // NG-111).
    p.background = Some(crate::node_canvas::schematic_look::CANVAS);
    p.card = Some(crate::node_canvas::schematic_look::card());
    p.wire_arrows = true;
    p.hollow_unwired = true;
    p.wire_width = WireWidth::Fixed(WIRE_WIDTH);
    p.drag_width = Some(WireWidth::Fixed(DRAG_WIDTH));
    p.drag_under = true;
    p.accent = theme::orange();
    p.refused = theme::error();
    p.stub_ring = StubRing::Scaled {
        radius: STUB_RADIUS,
        dot: STUB_DOT,
    };
    p.stub_colour = StubColour::Wire;
    p.port_radius = INPUT_RADIUS;
    p.output_radius = Some(OUTPUT_RADIUS);
    p.port_min = 0.;
    p.label_pad = TEXT_PAD;
    p.label_min_zoom = 0.;
    p.title = TITLE;
    p.label = LABEL;
    p.corner = CORNER;
    p.header_corners = HeaderCorners::Top;
    p.label_colour = Some(crate::node_canvas::schematic_look::PORT_TEXT);
    style
}

pub(crate) fn box_height(b: &NodeBox) -> f32 {
    HEAD + ROW * rows(b).max(1) as f32 + FOOT
}

/// How many rows a box has: its inputs down the left, its outputs down
/// the right, and an output's parts (plan 3.3) in rows of their own under
/// the inputs, so their names don't sit on the inputs' values.
fn rows(b: &NodeBox) -> usize {
    let parts = b.outputs.iter().filter(|o| o.contains('.')).count();
    let whole = b.outputs.len() - parts;
    if parts == 0 {
        b.inputs.len().max(whole)
    } else {
        b.inputs.len().max(whole) + parts
    }
}

/// The row output `k` (named `name`) sits on: whole outputs from the top,
/// parts under every input row.
fn output_row(b: &NodeBox, k: usize, name: &str) -> usize {
    if !name.contains('.') {
        return k;
    }
    let whole = b.outputs.iter().filter(|o| !o.contains('.')).count();
    let first = b.outputs.iter().position(|o| o.contains('.')).unwrap_or(k);
    b.inputs.len().max(whole) + (k - first)
}

/// A split port's row label (NG-120, NG-121): an arrow before a port that
/// splits, ▾ while its parts show; a part's row indented under its port.
fn row_label(b: &NodeBox, s: &Socket) -> String {
    use operandi_core::node_view_board::{shown_split, splits};
    if s.name.contains('.') {
        return format!("{PART_INDENT}{}", s.label);
    }
    if splits(b, &s.name) {
        let arrow = if shown_split(b, &s.name) {
            '▾'
        } else {
            '▸'
        };
        return format!("{arrow} {}", s.label);
    }
    s.label.clone()
}

/// Places for boxes the user hasn't placed: columns by distance from the
/// Material Output, rows in list order.
fn places(board: &Board) -> Vec<Pos2> {
    let n = board.boxes.len();
    let index = |name: &str| board.boxes.iter().position(|b| b.name == name);
    let mut depth = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for l in &board.links {
            if let (Some(a), Some(b)) = (index(&l.from), index(&l.to))
                && depth[a] < depth[b] + 1
            {
                depth[a] = depth[b] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let deepest = depth.iter().copied().max().unwrap_or(0);
    let mut rows = vec![0f32; deepest + 1];
    board
        .boxes
        .iter()
        .zip(&depth)
        .map(|(b, &d)| {
            if let Some([x, y]) = b.at {
                return pos2(x as f32, y as f32);
            }
            let y = rows[d];
            rows[d] += box_height(b) + ROW_GAP;
            pos2((deepest - d) as f32 * (NODE_W + COLUMN_GAP), y)
        })
        .collect()
}

/// The board as the canvas shows it: a box per board box where `places`
/// puts it, a wire per link (a wire to a hidden box is a stub on the
/// shown end, NE-07).
pub(crate) fn board_model(board: &Board, selected: Option<&str>) -> CanvasModel {
    let boxes = board
        .boxes
        .iter()
        .zip(places(board))
        .map(|(b, at)| board_box(board, b, at, selected == Some(b.name.as_str())))
        .collect();
    let (wires, stubs) = board_wires(board);
    CanvasModel {
        interaction: Interaction::Edit,
        boxes,
        wires,
        stubs,
        links: vec![],
        carries: Default::default(),
        fixed_sides: Default::default(),
        moves_alone: Default::default(),
    }
}

/// How much a box shows: dimmed ones fade (NE-14).
fn fade(b: &NodeBox) -> f32 {
    if b.dimmed { DIM } else { 1. }
}

fn board_box(board: &Board, b: &NodeBox, at: Pos2, selected: bool) -> CanvasBox {
    let fade = fade(b);
    let inputs = b
        .inputs
        .iter()
        .enumerate()
        .map(|(k, s)| input_port(board, b, k, s));
    let outputs = b
        .outputs
        .iter()
        .enumerate()
        .map(|(k, name)| output_port(board, b, output_row(b, k, name), name));
    CanvasBox {
        display: Default::default(),
        raised: false,
        banks: None,
        resize_min: None,
        value_w: 0.,
        id: BoxId::new(b.name.clone()),
        rect: [at.x, at.y, NODE_W, box_height(b)],
        ports: inputs.chain(outputs).collect(),
        hidden: b.hidden,
        title: b.title.clone(),
        icon: None,
        header_h: HEADER_H,
        // The card look with the box's family stripe (plan 3.5, NG-92);
        // the board draws its own padlock (`paint_extras`).
        look: material_look::node_look(
            theme::text().gamma_multiply(fade),
            material_look::family(&b.role),
            fade.max(FILL_MIN),
        ),
        selected,
        movable: true,
        // Set by `board_canvas`, which has the Shader Tree.
        opens: false,
    }
}

/// A port's centre below its box's top, in page units.
pub(crate) fn row_y(k: usize) -> f32 {
    HEAD + ROW * k as f32 + ROW * 0.5
}

/// An input row. Dragging it lifts its wire when the wire may move,
/// refuses on a locked one or a row that takes no wires (NE-05), and
/// starts a new wire on an empty row, to let go on an output (NG-180:
/// either direction, as on the rig; Sylvain 2026-12-26). A row that
/// takes no wires ignores drops (D2).
fn input_port(board: &Board, b: &NodeBox, k: usize, s: &Socket) -> Port {
    let link = board
        .links
        .iter()
        .find(|l| l.to == b.name && l.input == s.name);
    // A port shown whole whose wires all drive parts (NG-122): a drag
    // starts a new whole wire, which replaces them (NG-29a).
    let parts_only = operandi_core::node_view_board::splits(b, &s.name)
        && !operandi_core::node_view_board::shown_split(b, &s.name)
        && !s.driven;
    // A part under a whole wire takes none (NG-29a). One an older file
    // wired anyway still lifts, so it can be cut.
    let blocked = board.input_part_refusal(&b.name, &s.name);
    let drag = match (link, &s.target) {
        (Some(_), Some(_)) if parts_only => PortDrag::StartWire,
        (None, Some(_)) if blocked.is_some() => {
            PortDrag::Refuse(blocked.clone().unwrap_or_default())
        }
        (Some(l), Some(_)) if !l.locked => PortDrag::LiftWire {
            from: PortRef::new(l.from.clone(), l.output.clone(), Side::Output),
        },
        (Some(_), _) | (None, None) => PortDrag::Refuse(MIXING_LOCKED.into()),
        (None, Some(_)) => PortDrag::StartWire,
    };
    // Its MaterialX type's icon (NG-110); a row that takes no wires keeps
    // a small hollow dot (NG-111, plan 3.5).
    let (colour, shape) = match &s.target {
        Some(_) => material_look::port_look(&s.ty),
        None => (
            theme::text().gamma_multiply(UNTARGETED_PORT),
            DotShape::Circle,
        ),
    };
    let colour = part_colour(colour, blocked.is_some());
    Port {
        shape,
        name: s.name.clone(),
        side: Side::Input,
        y: row_y(k),
        label: Some(row_label(b, s)),
        indent: 0.,
        label_colour: Some(theme::text().gamma_multiply(INPUT_LABEL * fade(b))),
        colour,
        drag,
        drops_ignored: s.target.is_none(),
        removable: false,
        declared: false,
        button: false,
        value: None,
    }
}

/// A port's colour: faded for a part that takes no wire (NG-123).
fn part_colour(colour: Color32, blocked: bool) -> Color32 {
    if blocked {
        colour.gamma_multiply(BLOCKED_PART)
    } else {
        colour
    }
}

/// An output row: named only on a box with no inputs. Only a free node's
/// or a kit node's `out` starts wires (#1412); a layer's refuses. Only
/// those outputs take a wire drawn from an input (NG-180); a wire never
/// lands on its own side (`drops_other_side`, D2).
pub(crate) fn output_port(board: &Board, b: &NodeBox, k: usize, name: &str) -> Port {
    // A part of a free node's output (`out.x`, plan 3.3) starts wires too.
    let (port, part) = operandi_core::nodes::material_parts::split(name);
    let blocked = board.output_part_refusal(&b.name, name);
    let takes_drops = port == OUT && b.output_type.is_some();
    let drag = match (port, &b.output_type) {
        // A part of an output that feeds a whole wire (NG-29a).
        (OUT, Some(_)) if blocked.is_some() => {
            PortDrag::Refuse(blocked.clone().unwrap_or_default())
        }
        (OUT, Some(_)) => PortDrag::StartWire,
        (OUT, None) => PortDrag::Refuse(ONLY_FREE_OUTPUTS.into()),
        _ => PortDrag::None,
    };
    // A free or kit node's output is its type; a layer's, a shader; a
    // part, a number.
    let ty = match part {
        Some(_) => "float",
        None => b.output_type.as_deref().unwrap_or(""),
    };
    let (colour, shape) = material_look::port_look(ty);
    let colour = part_colour(colour, blocked.is_some());
    Port {
        shape,
        name: name.to_string(),
        side: Side::Output,
        y: row_y(k),
        label: match part {
            Some(p) => Some(p.to_string()),
            None => b.inputs.is_empty().then(|| name.to_string()),
        },
        indent: 0.,
        label_colour: Some(theme::text().gamma_multiply(OUTPUT_LABEL * fade(b))),
        colour,
        // A blocked part refuses a drop with its reason.
        drops_ignored: !takes_drops,
        drag,
        removable: false,
        declared: false,
        button: false,
        value: None,
    }
}

/// A wire per link between boxes that exist, and a stub at the shown end
/// of each link to a hidden box or to a box taken off the page (named by
/// that box; NE-07, NG-201).
pub(crate) fn board_wires(board: &Board) -> (Vec<Wire>, Vec<Stub>) {
    let hidden = |name: &str| board.get(name).map(|b| b.hidden);
    let mut wires = Vec::new();
    let mut stubs = Vec::new();
    for (i, l) in board.links.iter().enumerate() {
        let from = PortRef::new(l.from.clone(), l.output.clone(), Side::Output);
        let to = PortRef::new(l.to.clone(), l.input.clone(), Side::Input);
        let (Some(from_hidden), Some(to_hidden)) = (hidden(&l.from), hidden(&l.to)) else {
            // One end is off the page: a stub on the end that's shown.
            match (hidden(&l.from), hidden(&l.to)) {
                (None, Some(false)) => stubs.push(Stub {
                    id: l.from.clone(),
                    at: to,
                }),
                (Some(false), None) => stubs.push(Stub {
                    id: l.to.clone(),
                    at: from,
                }),
                _ => {}
            }
            continue;
        };
        match (from_hidden, to_hidden) {
            (true, false) => stubs.push(Stub {
                id: l.from.clone(),
                at: to.clone(),
            }),
            (false, true) => stubs.push(Stub {
                id: l.to.clone(),
                at: from.clone(),
            }),
            _ => {}
        }
        // The type's colour (NG-131); a locked wire stays grey.
        let colour = if l.locked {
            theme::text().gamma_multiply(LOCKED_WIRE)
        } else {
            let ty = board.get(&l.from).and_then(|b| b.output_type.as_deref());
            material_look::wire_colour(ty.unwrap_or(""))
        };
        wires.push(Wire {
            id: i.to_string(),
            from,
            to,
            colour,
            selected: false,
            dashed: false,
            ignores_pointer: false,
            elbows: vec![],
            selected_elbow: None,
        });
    }
    (wires, stubs)
}

/// The input row a port names.
fn socket<'b>(board: &'b Board, r: &PortRef) -> Option<&'b Socket> {
    board.get(&r.node.0)?.input(&r.port)
}

/// Whether a wire from output `from` may drive input `to` (NE-08): the
/// types fit and the input isn't on the wire's own node.
pub(crate) fn accepts(
    board: &Board,
    tree: &ShaderTree,
    group: NodeId,
    a: &PortRef,
    b: &PortRef,
) -> bool {
    let Some((from, to)) = output_first(a, b) else {
        return false;
    };
    let Some(target) = socket(board, to).and_then(|s| s.target.as_ref()) else {
        return false;
    };
    if part_refusal(board, from, to).is_some() {
        return false;
    }
    let ty = match operandi_core::nodes::material_parts::split(&from.port).1 {
        Some(_) => "float".to_string(),
        None => board
            .get(&from.node.0)
            .and_then(|b| b.output_type.clone())
            .unwrap_or_default(),
    };
    // A part of a port (plan 3.3) takes a number.
    let (whole, part) = operandi_core::node_view::split_target(target);
    let target = &whole;
    let want = match target {
        Target::Free { node, input } => tree
            .group_nodes(group)
            .and_then(|g| g.node(node))
            .and_then(|n| n.input_type(input)),
        Target::Layer { channel, layer } => match kit_links::kit_field(channel) {
            Some(field) => tree.kit_port(*layer, field),
            None => node_view::channel(channel).map(|c| node_view::channel_type(c).to_string()),
        },
    };
    let want = want
        .and_then(|w| operandi_core::nodes::material_parts::end_type(&w, part.as_deref(), "").ok());
    want.is_some_and(|want| node_view::compatible(&ty, &want))
        && kit_links::target_box(target) != from.node.0
}

/// Why a wire can't join these two ends because one is a part of a port
/// with a whole wire (NG-29a).
fn part_refusal(board: &Board, from: &PortRef, to: &PortRef) -> Option<String> {
    board
        .input_part_refusal(&to.node.0, &to.port)
        .or_else(|| board.output_part_refusal(&from.node.0, &from.port))
}

/// The board's actions for this frame's canvas events.
fn act_on_events(
    board: &Board,
    tree: &ShaderTree,
    group: NodeId,
    state: &mut BoardState,
    events: &[CanvasEvent],
    out: &mut Vec<BoardAction>,
) {
    for event in events {
        match event {
            CanvasEvent::MoveStarted { id, .. } => {
                state.selected = Some(id.0.clone());
                state.selected_wire = None;
                state.moved = false;
            }
            CanvasEvent::WireDropped { from, lifted, drop } => {
                out.extend(wire_action(board, from, lifted.as_ref(), drop));
            }
            CanvasEvent::Clicked(hits) => {
                state.selected = hits.node.as_ref().map(|n| n.0.clone());
                // A wire alone under the click selects it (NG-160).
                let alone = hits.node.is_none() && hits.port.is_none();
                let wire = hits.wire.as_deref().filter(|_| alone);
                state.selected_wire = wire.and_then(|w| link_of(board, w)).cloned();
            }
            CanvasEvent::DoubleClicked(hits) => {
                if let Some(name) = &hits.stub {
                    // A hidden box shows again; one taken off the page
                    // comes back onto it (NG-201, NG-202).
                    let edit = if board.get(name).is_some() {
                        NodeEdit::Show(vec![name.clone()])
                    } else {
                        NodeEdit::AddToPage(vec![name.clone()])
                    };
                    out.push(BoardAction::Edit(edit));
                }
            }
            // The canvas reports this only for boxes that open a level.
            CanvasEvent::OpenLevel(id) => {
                if let Some((layer, false)) = node_view::layer_of(&id.0) {
                    out.push(BoardAction::Open(layer));
                }
            }
            CanvasEvent::ContextMenu { hits, page, .. } => {
                let on = hits.node.as_ref().map(|n| n.0.clone());
                if let Some(n) = &on {
                    state.selected = Some(n.clone());
                    state.selected_wire = None;
                }
                state.menu = Some((on, *page));
            }
            CanvasEvent::Refused(message) => out.push(BoardAction::Refused(message.clone())),
            // Moves are made every frame by `moving_box`; keys are taken
            // after the value cells by `keys`.
            CanvasEvent::BoxMoved { .. }
            | CanvasEvent::MoveEnded { .. }
            | CanvasEvent::DeleteKey { .. } => {}
            CanvasEvent::Cut { wires } => {
                state.cut_armed = false;
                state.selected_wire = None;
                let links: Vec<&Link> = wires.iter().filter_map(|w| link_of(board, w)).collect();
                out.extend(cut_action(board, tree, group, &links));
            }
            // The board has no selection tool or group moves yet (node
            // graph 1.6, One Schematic step 5B: the rig level first).
            CanvasEvent::Marked { .. } | CanvasEvent::MovedWith { .. } => {}
            // The board's ports aren't removable (NG-128b is the rig's).
            CanvasEvent::RemovePort(_) => {}
            // The board has no resizable boxes (notes are the rig's, NG-184c).
            CanvasEvent::Resized { .. } | CanvasEvent::ElbowMoved { .. } => {}
        }
    }
}

/// The link a canvas wire stands for (`board_wires` numbers them).
fn link_of<'b>(board: &'b Board, wire: &str) -> Option<&'b Link> {
    board.links.get(wire.parse::<usize>().ok()?)
}

/// The inputs a drawn link's wires drive: the row's own wire, or, on a
/// port shown whole with its parts wired, the part wires gathered there
/// from the same output (NG-122).
fn link_targets(board: &Board, tree: &ShaderTree, group: NodeId, l: &Link) -> Vec<Target> {
    let split = operandi_core::nodes::material_parts::split;
    let row = board.get(&l.to).and_then(|b| b.input(&l.input));
    let (Some(target), Some(nodes)) =
        (row.and_then(|s| s.target.as_ref()), tree.group_nodes(group))
    else {
        return vec![];
    };
    if nodes.wire_into(target).is_some() {
        return vec![target.clone()];
    }
    let from_here = |output: &str| output == l.output || split(output).0 == l.output;
    nodes
        .wires
        .iter()
        .filter(|w| w.from == l.from && from_here(&w.output))
        .filter(|w| node_view::split_target(&w.to).0 == *target)
        .map(|w| w.to.clone())
        .collect()
}

/// Cuts `links` in one undo step (NG-184, NG-184a). The stack's wires are
/// locked (NE-05): they stay, and with nothing else to cut the board says
/// why. A line that crossed nothing does nothing.
pub(crate) fn cut_action(
    board: &Board,
    tree: &ShaderTree,
    group: NodeId,
    links: &[&Link],
) -> Option<BoardAction> {
    let mut targets: Vec<Target> = Vec::new();
    for l in links.iter().filter(|l| !l.locked) {
        for t in link_targets(board, tree, group, l) {
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
    }
    match targets.len() {
        0 if links.is_empty() => None,
        0 => Some(BoardAction::Refused(MIXING_LOCKED.into())),
        1 => Some(BoardAction::Edit(NodeEdit::Disconnect(targets.remove(0)))),
        _ => Some(BoardAction::Edit(NodeEdit::Cut(targets))),
    }
}

/// What letting go of a wire does: wire it, refuse a misfit, disconnect a
/// lifted wire let go elsewhere; back where it was, nothing.
/// A wire's two ends as (output, input), whichever it was drawn from
/// (NG-180); `None` when both are on the same side.
fn output_first<'r>(a: &'r PortRef, b: &'r PortRef) -> Option<(&'r PortRef, &'r PortRef)> {
    match (a.side, b.side) {
        (Side::Output, Side::Input) => Some((a, b)),
        (Side::Input, Side::Output) => Some((b, a)),
        _ => None,
    }
}

pub(crate) fn wire_action(
    board: &Board,
    from: &PortRef,
    lifted: Option<&PortRef>,
    drop: &WireDrop,
) -> Option<BoardAction> {
    let target = |r: &PortRef| socket(board, r).and_then(|s| s.target.clone());
    match drop {
        WireDrop::Compatible { to } => {
            let (output, input) = output_first(from, to)?;
            Some(BoardAction::Edit(NodeEdit::Connect {
                from: output.node.0.clone(),
                output: output.port.clone(),
                to: target(input)?,
            }))
        }
        WireDrop::Incompatible { to } => {
            let why = output_first(from, to).and_then(|(o, i)| part_refusal(board, o, i));
            Some(BoardAction::Refused(
                why.unwrap_or_else(|| TYPES_DONT_FIT.into()),
            ))
        }
        WireDrop::Empty => Some(BoardAction::Edit(NodeEdit::Disconnect(target(lifted?)?))),
        WireDrop::Unchanged | WireDrop::Cancelled(_) => None,
    }
}

/// Delete and Backspace cut the selected wire (NG-184) or delete the
/// selected box, Shift+Delete takes it off
/// the page and H hides it (NG-200..202, NG-240; NE-12), taken
/// after the value cells so a field being typed in keeps its keys. The
/// pointer picks who gets them (MN-08.2): over a 3D view they delete its
/// selection, even while the board keeps keyboard focus.
fn keys(
    ui: &mut Ui,
    style: &CanvasStyle,
    shown: &CanvasOutput,
    (board, tree, group): (&Board, &ShaderTree, NodeId),
    state: &BoardState,
    out: &mut Vec<BoardAction>,
) {
    let r = &shown.response;
    if !style
        .keys
        .applies(r.hovered(), r.has_focus(), ui.ctx().is_pointer_over_area())
    {
        return;
    }
    let (remove, delete, hide) = ui.input_mut(|i| {
        let remove = i.consume_key(Modifiers::SHIFT, Key::Delete);
        let delete = i.consume_key(Modifiers::NONE, Key::Delete)
            | i.consume_key(Modifiers::NONE, Key::Backspace);
        (remove, delete, i.consume_key(Modifiers::NONE, Key::H))
    });
    let wire = state.selected_wire.as_ref();
    if let Some(link) = wire.filter(|l| board.links.contains(l)) {
        if delete {
            out.extend(cut_action(board, tree, group, &[link]));
        }
    } else if let Some(name) = state.selected.clone() {
        if remove {
            out.push(BoardAction::Edit(NodeEdit::RemoveFromPage(vec![name])));
        } else if delete {
            out.push(BoardAction::Edit(NodeEdit::Delete(vec![name])));
        } else if hide {
            out.push(BoardAction::Edit(NodeEdit::Hide(vec![name])));
        }
    }
}

/// What the canvas doesn't draw: padlocks on mixing nodes (NE-05) and
/// each row's value, as an editable cell or as text (NE-01).
fn box_extras(
    ui: &mut Ui,
    board: &Board,
    tree: &ShaderTree,
    group: NodeId,
    f: &BoxFrame,
    out: &mut Vec<BoardAction>,
) {
    let Some(b) = board.get(&f.canvas_box.id.0) else {
        return;
    };
    let (r, t) = (f.rect, *f.transform);
    if b.locked {
        paint_padlock(f.painter, r, t.zoom);
    }
    for (k, s) in b.inputs.iter().enumerate() {
        let y = r.top() + row_y(k) * t.zoom;
        if s.name.contains('.') {
            // A part row (plan 3.3) only shows its number, faded under a
            // whole wire (NG-123): its port's row edits it.
            part_value(f.painter, (r, y, t), b, s);
            continue;
        }
        if operandi_core::node_view_board::splits(b, &s.name) {
            if let Some(a) = split_arrow(ui, f, (r, y, t), b, &s.name) {
                out.push(a);
            }
            part_badge(ui, f, (r, y, t), b, s, tree, group);
        }
        if let Some(a) = value(ui, f.painter, f.panel, (r, y, t), b, s, tree) {
            out.push(a);
        }
    }
}

/// A part row's number (NG-121, NG-123): faded, fainter still while a
/// whole wire drives its port.
fn part_value(painter: &Painter, (r, y, t): (Rect, f32, Transform), b: &NodeBox, s: &Socket) {
    let Value::Numbers(v) = &s.value else {
        return;
    };
    let tint = if s.driven && !board_part_wired(b, s) {
        DRIVEN_TEXT
    } else {
        VALUE_TEXT
    };
    let size = LABEL.at(t.zoom).unwrap_or(LABEL.min);
    painter.text(
        pos2(r.right() - TEXT_PAD * t.zoom, y),
        Align2::RIGHT_CENTER,
        value_text(&Value::Numbers(v.clone())),
        FontId::proportional(size),
        theme::text().gamma_multiply(tint * fade(b)),
    );
}

/// Whether part row `s` has a wire of its own (its port's whole wire
/// doesn't count).
fn board_part_wired(b: &NodeBox, s: &Socket) -> bool {
    let (port, _) = operandi_core::nodes::material_parts::split(&s.name);
    s.driven && b.input(port).is_some_and(|whole| !whole.driven)
}

/// NG-122: a port shown whole while some of its parts are wired names
/// those parts beside its label (`r b`); hovering lists what drives each.
fn part_badge(
    ui: &mut Ui,
    f: &BoxFrame,
    (r, y, t): (Rect, f32, Transform),
    b: &NodeBox,
    s: &Socket,
    tree: &ShaderTree,
    group: NodeId,
) {
    if operandi_core::node_view_board::shown_split(b, &s.name) {
        return;
    }
    let Some(whole) = &s.target else {
        return;
    };
    let drivers = tree
        .group_nodes(group)
        .map(|g| g.part_drivers(whole, &s.ty))
        .unwrap_or_default();
    if drivers.is_empty() {
        return;
    }
    let zoom = t.zoom;
    let size = LABEL.at(zoom).unwrap_or(LABEL.min);
    let font = FontId::proportional(size);
    let label = row_label(b, s);
    let after = f
        .painter
        .layout_no_wrap(label, font.clone(), theme::text())
        .size()
        .x;
    let text: Vec<&str> = drivers.iter().map(|(p, _)| p.as_str()).collect();
    let at = pos2(r.left() + (TEXT_PAD + BADGE_GAP) * zoom + after, y);
    let painted = f.painter.text(
        at,
        Align2::LEFT_CENTER,
        text.join(" "),
        font,
        theme::orange(),
    );
    if zoom < VALUE_MIN_ZOOM || !f.panel.contains_rect(painted) {
        return;
    }
    let tip = std::iter::once("Driven part by part:".to_string())
        .chain(drivers.iter().map(|(p, from)| format!("{p} ← {from}")))
        .collect::<Vec<_>>()
        .join("\n");
    let id = ui.id().with(("board-part-badge", &b.name, &s.name));
    ui.interact(painted, id, eframe::egui::Sense::hover())
        .on_hover_text(tip);
}

/// The arrow before a port that splits (NG-120): clicking it shows the
/// port split or whole, one undo step (`operandi.nodes.setSplit`).
fn split_arrow(
    ui: &mut Ui,
    f: &BoxFrame,
    (r, y, t): (Rect, f32, Transform),
    b: &NodeBox,
    port: &str,
) -> Option<BoardAction> {
    let zoom = t.zoom;
    let hit = Rect::from_center_size(
        pos2(r.left() + (TEXT_PAD + ARROW_HALF) * zoom, y),
        vec2(ARROW_HALF * 2., ROW) * zoom,
    );
    if zoom < VALUE_MIN_ZOOM || !f.panel.contains_rect(hit) {
        return None;
    }
    let split = !operandi_core::node_view_board::shown_split(b, port);
    let id = ui.id().with(("board-split", &b.name, port));
    let response = ui
        .interact(hit, id, eframe::egui::Sense::click())
        .on_hover_text(if split {
            "Split into parts, to wire one of them"
        } else {
            "Show whole"
        });
    response.clicked().then(|| {
        BoardAction::Edit(operandi_core::node_view::NodeEdit::SetSplit {
            port: format!("{}.{port}", b.name),
            split,
        })
    })
}

/// NE-05: a padlock on the header's right.
fn paint_padlock(painter: &Painter, r: Rect, zoom: f32) {
    let header = Rect::from_min_size(r.min, vec2(r.width(), HEADER_H * zoom));
    let c = header.right_center() - vec2(PADLOCK_INSET * zoom, -zoom);
    let [w, h] = PADLOCK_BODY;
    let body = Rect::from_center_size(c + vec2(0., 2. * zoom), vec2(w, h) * zoom);
    let colour = theme::text().gamma_multiply(PADLOCK);
    painter.circle_stroke(
        c - vec2(0., 2. * zoom),
        SHACKLE * zoom,
        Stroke::new(PADLOCK_STROKE, colour),
    );
    painter.rect_filled(body, PADLOCK_ROUND, colour);
}

fn value_text(v: &Value) -> String {
    match v {
        Value::None => String::new(),
        Value::Numbers(n) => n
            .iter()
            .map(|x| format!("{x:.2}"))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Choice(options, i) => options.get(*i).copied().unwrap_or_default().to_string(),
    }
}

/// One row's value. Values edit on the box itself (a drag folds into one
/// undo step on release, UIC-224/226); mixing nodes edit only their
/// opacity and blend (NE-05). Zoomed far out, or off the panel, the
/// values only show; a driven one stays in place, greyed (UIC-92).
fn value(
    ui: &mut Ui,
    painter: &Painter,
    panel: Rect,
    (r, y, t): (Rect, f32, Transform),
    b: &NodeBox,
    s: &Socket,
    tree: &ShaderTree,
) -> Option<BoardAction> {
    let zoom = t.zoom;
    let cell = Rect::from_min_max(
        pos2(
            r.left() + r.width() * VALUE_LEFT,
            y - ROW * zoom * VALUE_HALF_HEIGHT,
        ),
        pos2(
            r.right() - VALUE_PAD * zoom,
            y + ROW * zoom * VALUE_HALF_HEIGHT,
        ),
    );
    let editable = !s.driven
        && (s.target.is_some() || matches!(b.role, Role::Mix(_)))
        && !matches!(s.value, Value::None);
    if editable && zoom >= VALUE_MIN_ZOOM && panel.contains_rect(cell) {
        return box_value(ui, cell, b, s, tree);
    }
    let shown = if s.driven {
        format!("{} (driven)", value_text(&s.value))
    } else {
        value_text(&s.value)
    };
    if !shown.is_empty() {
        let tint = if s.driven { DRIVEN_TEXT } else { VALUE_TEXT };
        let size = LABEL.at(zoom).unwrap_or(LABEL.min);
        painter.text(
            pos2(r.right() - TEXT_PAD * zoom, y),
            Align2::RIGHT_CENTER,
            shown,
            FontId::proportional(size),
            theme::text().gamma_multiply(tint * fade(b)),
        );
    }
    None
}
