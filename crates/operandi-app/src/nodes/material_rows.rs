//! The rows of a node on a Node Material's graph (S2, #2725; NG-311b): its
//! ports, the parts of a vector or a colour under them (NG-121, NG-270), and
//! the value field each unwired input has (NG-95). What the user does to a
//! field is `rigging/material_values.rs`.
//!
//! A colour's row shows its swatch, as a Material Group's board does; a
//! vector's shows nothing until it is opened (Sylvain, 2026-12-28). A wired
//! input shows no value: what it receives changes across the surface.
use crate::node_canvas::model::{BoxId, CanvasBox, CanvasModel, Side};
use crate::node_canvas::value_cell::{CellKind, ValueCell};
use crate::nodes::material_columns::is_end;
use crate::nodes::material_level::NODE_W;
use operandi_core::nodes::graph_model::{Direction, Node, NodeKey, NodeRole, PortRef, PortType};
use operandi_core::nodes::mtlx_graph::{GROUP, GraphLevel, OwnValue};
use operandi_core::rigging::node_rows::{self, ARROW_W};
use std::collections::{BTreeMap, BTreeSet};

/// How far a part's name is set in under its port's (NG-121).
const PART_INDENT: &str = "    ";
/// A value shows at most this many decimals.
const DECIMALS: f64 = 1e4;

/// What the panel itself decides about the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    /// The inputs opened into their parts.
    pub open: BTreeSet<PortRef>,
    /// A default being given a value: it isn't among the inputs in use
    /// until the gesture is over, so nothing moves under the pointer
    /// (Sylvain, 2026-12-28).
    pub held: Option<PortRef>,
}

/// One row of a box: a port, or one part of it.
pub(crate) struct Row {
    pub name: String,
    pub label: String,
    pub ty: PortType,
    /// It opens into parts (NG-120), and whether it is open.
    pub arrow: Option<bool>,
}

/// A colour's swatch on its row, across the value column.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Swatch {
    pub y: f32,
    pub span: [f32; 2],
    pub rgb: [f64; 3],
    /// Why it can't be edited.
    pub locked: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Field {
    Cell(ValueCell),
    Swatch(Swatch),
}

/// An input that opens into its parts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Arrow {
    pub input: PortRef,
    pub y: f32,
    pub open: bool,
}

/// What one box holds beside its ports.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BoxFields {
    pub values: Vec<(PortRef, Field)>,
    pub arrows: Vec<Arrow>,
}

/// Every box's fields.
pub(crate) type Fields = BTreeMap<BoxId, BoxFields>;

/// The ends of the level's wires on node `key`, facing `direction`.
fn ends<'a>(
    level: &'a GraphLevel,
    key: &'a NodeKey,
    direction: Direction,
) -> impl Iterator<Item = &'a PortRef> {
    let wires = level.graph.wires.iter();
    let ends = wires.map(move |w| match direction {
        Direction::Input => &w.to,
        Direction::Output => &w.from,
    });
    ends.filter(move |p| p.node == *key)
}

/// Whether input `name` of `n` is one the graph uses: wired, whole or in
/// parts, or given a value.
pub(crate) fn used(level: &GraphLevel, n: &Node, name: &str) -> bool {
    let set = |v: &OwnValue| v.set;
    let own = PortRef::new(n.key.clone(), name);
    level.values.get(&own).is_some_and(set)
        || ends(level, &n.key, Direction::Input).any(|p| p.port == name)
}

/// Whether a wire drives `input`: its own, or its whole port's.
pub(crate) fn driven(level: &GraphLevel, input: &PortRef) -> bool {
    ends(level, &input.node, Direction::Input)
        .any(|p| p.port == input.port && (p.component.is_none() || p.component == input.component))
}

/// The rows `n` shows on one side: its ports in order, each followed by
/// the parts wires use, or by every part when it is open. A node's
/// inputs are those in use; a group's card and the level's own ends show
/// every one, since they are its interface.
pub(crate) fn rows(level: &GraphLevel, n: &Node, direction: Direction, shown: &Shown) -> Vec<Row> {
    let end = is_end(level, n);
    let whole_interface = n.kind == GROUP || end;
    let input = direction == Direction::Input;
    let mut out = Vec::new();
    for p in n.ports.iter().filter(|p| p.direction == direction) {
        let whole = PortRef::new(n.key.clone(), &p.name);
        let listed = used(level, n, &p.name) && shown.held.as_ref() != Some(&whole);
        if input && !whole_interface && !listed {
            continue;
        }
        let wired: BTreeSet<&str> = ends(level, &n.key, direction)
            .filter(|e| e.port == p.name)
            .filter_map(|e| e.component.as_deref())
            .collect();
        let parts = p.ty.components();
        let opens = input && !end && wired.len() < parts.len() && !driven(level, &whole);
        let arrow = opens.then(|| shown.open.contains(&whole));
        out.push(Row {
            name: p.name.clone(),
            label: p.label.clone(),
            ty: p.ty.clone(),
            arrow,
        });
        // In the vector's own order: r g b a, x y z w.
        let rows = parts
            .iter()
            .filter(|(part, _)| arrow == Some(true) || wired.contains(part));
        out.extend(rows.map(|(part, ty)| Row {
            name: format!("{}.{part}", p.name),
            label: format!("{PART_INDENT}{part}"),
            ty: ty.clone(),
            arrow: None,
        }));
    }
    out
}

/// The input a row of `key` stands for.
fn row_input(key: &NodeKey, name: &str, ty: &PortType) -> PortRef {
    match name.rsplit_once('.') {
        Some((port, part)) if *ty == PortType::Number => PortRef {
            component: Some(part.to_owned()),
            ..PortRef::new(key.clone(), port)
        },
        _ => PortRef::new(key.clone(), name),
    }
}

/// The room a value of type `ty` needs; 0 for one that shows none.
fn width_of(ty: &PortType) -> f32 {
    match ty {
        PortType::Color3 | PortType::Color4 => node_rows::value_width(&PortType::Number),
        ty => node_rows::value_width(ty),
    }
}

/// The room the values of `ins` need; 0 when none shows one.
pub(crate) fn value_width(level: &GraphLevel, n: &Node, ins: &[Row]) -> f32 {
    if n.role == NodeRole::Locked {
        return 0.;
    }
    ins.iter()
        .filter(|r| !driven(level, &row_input(&n.key, &r.name, &r.ty)))
        .map(|r| width_of(&r.ty))
        .fold(0., f32::max)
}

/// A box's width: its names and values, never under the design's.
pub(crate) fn box_width(level: &GraphLevel, n: &Node, ins: &[Row], outs: &[Row]) -> f32 {
    let wide = |r: &Row| node_rows::name_width(&r.label) + r.arrow.map_or(0., |_| ARROW_W);
    let value = value_width(level, n, ins);
    let columns = node_rows::columns_wide(ins.iter().map(wide), value, outs.iter().map(wide));
    node_rows::body_width(columns).max(NODE_W)
}

/// `text` as MaterialX writes numbers, read.
pub(crate) fn numbers(text: &str) -> Option<Vec<f64>> {
    text.split(',').map(|n| n.trim().parse().ok()).collect()
}

/// A number as a field shows it and an edit writes it.
pub(crate) fn number_text(v: f64) -> String {
    ((v * DECIMALS).round() / DECIMALS).to_string()
}

/// What a picture's field shows: the file's name, in either system's
/// spelling, or that there is none yet.
fn file_name(path: &str) -> String {
    match path.rsplit(['/', '\\']).next() {
        None | Some("") => "Choose…".to_owned(),
        Some(name) => name.to_owned(),
    }
}

/// The number `input` holds: its own, or its part of the whole's.
pub(crate) fn number(level: &GraphLevel, input: &PortRef) -> Option<f64> {
    let whole = input.whole();
    let list = numbers(&level.values.get(&whole)?.text)?;
    let Some(part) = &input.component else {
        return list.first().copied();
    };
    let port = level
        .graph
        .node(&input.node)?
        .port(Direction::Input, &input.port)?;
    let k = (port.ty.components().iter()).position(|(name, _)| name == part)?;
    list.get(k).copied()
}

/// A colour's red, green and blue. One the graph gives in another colour
/// space than the renderer's shows as its parts only.
pub(crate) fn colour(value: &OwnValue) -> Option<[f64; 3]> {
    if (value.colorspace.as_deref()).is_some_and(|space| space != "lin_rec709") {
        return None;
    }
    let list = numbers(&value.text)?;
    Some([*list.first()?, *list.get(1)?, *list.get(2)?])
}

/// The field of `input`, of type `ty`, on the row at `y`.
fn field(
    level: &GraphLevel,
    input: &PortRef,
    ty: &PortType,
    (y, span): (f32, [f32; 2]),
) -> Option<Field> {
    let locked = level.read_only.clone();
    let own = level.values.get(&input.whole())?;
    let (text, kind) = match ty {
        PortType::Color3 | PortType::Color4 => {
            let rgb = colour(own)?;
            return Some(Field::Swatch(Swatch {
                y,
                span,
                rgb,
                locked,
            }));
        }
        PortType::Number | PortType::Integer => {
            (number_text(number(level, input)?), CellKind::Number)
        }
        PortType::Boolean => (
            own.text.clone(),
            CellKind::Switch(own.text.trim() == "true"),
        ),
        PortType::Text if own.file => (file_name(&own.text), CellKind::File(own.text.clone())),
        PortType::Text => (own.text.clone(), CellKind::Text),
        _ => return None,
    };
    Some(Field::Cell(ValueCell {
        y,
        span,
        text,
        kind,
        locked,
    }))
}

/// The fields and arrows of one box.
fn box_fields(level: &GraphLevel, n: &Node, b: &CanvasBox, shown: &Shown) -> BoxFields {
    let ins = rows(level, n, Direction::Input, shown);
    let wide = |side: Side| {
        let on = b.ports.iter().filter(move |p| p.side == side);
        on.map(|p| node_rows::name_width(p.label.as_deref().unwrap_or(&p.name)) + p.indent)
    };
    let columns = node_rows::columns_wide(wide(Side::Input), b.value_w, wide(Side::Output));
    let span = node_rows::value_span(columns, b.rect[2]);
    let mut out = BoxFields::default();
    for row in &ins {
        let Some(p) = b.port(&row.name, Side::Input) else {
            continue;
        };
        let input = row_input(&n.key, &row.name, &row.ty);
        if let Some(is_open) = row.arrow {
            out.arrows.push(Arrow {
                input: input.clone(),
                y: p.y,
                open: is_open,
            });
        }
        if driven(level, &input) {
            continue;
        }
        let found = span.and_then(|span| field(level, &input, &row.ty, (p.y, span)));
        out.values.extend(found.map(|f| (input, f)));
    }
    out
}

/// The fields of every box of `model`.
pub(crate) fn fields(level: &GraphLevel, shown: &Shown, model: &CanvasModel) -> Fields {
    let boxes = level.graph.nodes.iter().zip(&model.boxes);
    boxes
        .filter(|(n, _)| n.role != NodeRole::Locked)
        .map(|(n, b)| (b.id.clone(), box_fields(level, n, b, shown)))
        .collect()
}
