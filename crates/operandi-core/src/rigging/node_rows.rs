//! An expanded node's rows and columns (NG-90, NG-91, NG-94; Sylvain,
//! 2026-12-26): one row per channel, its input's dot upstream and its
//! output's downstream, in three columns (the input's name, the value,
//! the output's name), each as wide as its widest entry. Plain sizes, no
//! GUI: Arrange and the canvas read the same numbers.
use super::title_metrics::title_width;
use crate::nodes::graph_model::PortType;

/// Space either side of a node's rows, and between two columns.
const SIDE_PAD: f32 = 12.;
const COLUMN_GAP: f32 = 8.;
/// A port name's size against a title's: 11 to 13 points.
const LABEL_SHARE: f32 = 11. / 13.;

/// A value cell's least width by type (NG-95, *provisional*): a number
/// with its unit, a count, a switch, a text.
const NUMBER_W: f32 = 56.;
const COUNT_W: f32 = 40.;
const SWITCH_W: f32 = 20.;
const TEXT_W: f32 = 80.;

/// The room a port's value takes in the middle column; 0 for a port that
/// shows none: a composed channel (its components have their own rows,
/// NG-121), a transform, a mesh and the other domain ports.
pub fn value_width(ty: &PortType) -> f32 {
    match ty {
        PortType::Number => NUMBER_W,
        PortType::Integer => COUNT_W,
        PortType::Boolean => SWITCH_W,
        PortType::Text => TEXT_W,
        _ => 0.,
    }
}

/// One row: the places of its input and its output in the node's lists.
/// At least one is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortRow {
    pub input: Option<usize>,
    pub output: Option<usize>,
}

/// Whether a port is its node's mesh chain, whose row comes first: `mesh`
/// on a stack node, `out:mesh` on a rig node.
pub fn is_mesh(port: &str) -> bool {
    matches!(port, "mesh" | "out:mesh")
}

/// The rows of a node with these ports: the mesh first, then the inputs in
/// their order, each facing the output of the same name, then the outputs
/// left over.
pub fn port_rows<S: AsRef<str>>(inputs: &[S], outputs: &[S]) -> Vec<PortRow> {
    let facing = |name: &str| outputs.iter().position(|o| o.as_ref() == name);
    let mut rows: Vec<PortRow> = inputs
        .iter()
        .enumerate()
        .map(|(i, name)| PortRow {
            input: Some(i),
            output: facing(name.as_ref()),
        })
        .collect();
    for (o, name) in outputs.iter().enumerate() {
        if !inputs.iter().any(|i| i.as_ref() == name.as_ref()) {
            rows.push(PortRow {
                input: None,
                output: Some(o),
            });
        }
    }
    let mesh = |r: &PortRow| {
        r.input.is_some_and(|i| is_mesh(inputs[i].as_ref()))
            || r.output.is_some_and(|o| is_mesh(outputs[o].as_ref()))
    };
    // A stable sort: the others keep their order.
    rows.sort_by_key(|r| !mesh(r));
    rows
}

/// The row a port sits on.
pub fn row_of(rows: &[PortRow], port: usize, output: bool) -> Option<usize> {
    rows.iter()
        .position(|r| if output { r.output } else { r.input } == Some(port))
}

/// The name a port shows on its own node (NG-94): a step value's key,
/// `inset` for `op102.inset`; any other name whole (`pos.X` is a channel's
/// component, not a node's port).
pub fn short_name(port: &str) -> &str {
    crate::stack_values::split(port).map_or(port, |(_, key)| key)
}

/// The room of a composed port's ▸ or ▾ before its name (NG-120), and how
/// far its parts' names are set in under it (NG-121).
pub const ARROW_W: f32 = 11.;
pub const PART_INDENT: f32 = 18.;

/// What a port shows in its column: its name and how far it is set in. In
/// an open composed port, a part shows its letter.
pub struct RowName<'a> {
    pub text: &'a str,
    pub indent: f32,
}

/// [`RowName`] of `port` on a side listing `list`; `arrow`: this side holds
/// the ▸ of its composed ports, `composed`.
pub fn row_name<'a>(
    port: &'a str,
    list: &[String],
    composed: &[String],
    arrow: bool,
) -> RowName<'a> {
    match super::composed_ports::split(port) {
        Some((_, part)) if super::composed_ports::head(list, port).is_some() => RowName {
            text: part,
            indent: PART_INDENT,
        },
        _ => RowName {
            text: short_name(port),
            indent: if arrow && composed.iter().any(|c| c == port) {
                ARROW_W
            } else {
                0.
            },
        },
    }
}

/// How wide a port's name is in its column, in page units.
pub fn name_width(name: &str) -> f32 {
    title_width(name) * LABEL_SHARE
}

/// The width of a body whose columns hold entries this wide at most: the
/// input names, the values and the output names. An empty column takes no
/// room.
pub fn body_width(columns: [f32; 3]) -> f32 {
    let used = columns.iter().filter(|w| **w > 0.).count();
    2. * SIDE_PAD + columns.iter().sum::<f32>() + COLUMN_GAP * used.saturating_sub(1) as f32
}

/// Where the value column runs across a node `width` wide, from its left
/// edge: all the room between the two name columns, so a node wider than
/// its columns gives it to the values. `None` with no value to show.
pub fn value_span([inputs, value, outputs]: [f32; 3], width: f32) -> Option<[f32; 2]> {
    let past = |names: f32| SIDE_PAD + if names > 0. { names + COLUMN_GAP } else { 0. };
    (value > 0.).then(|| [past(inputs), width - past(outputs)])
}

/// The three columns' widths for ports shown as these names.
pub fn columns<'a>(
    inputs: impl Iterator<Item = &'a str>,
    value: f32,
    outputs: impl Iterator<Item = &'a str>,
) -> [f32; 3] {
    columns_wide(inputs.map(name_width), value, outputs.map(name_width))
}

/// [`columns`] from the entries' widths.
pub fn columns_wide(
    inputs: impl Iterator<Item = f32>,
    value: f32,
    outputs: impl Iterator<Item = f32>,
) -> [f32; 3] {
    [inputs.fold(0., f32::max), value, outputs.fold(0., f32::max)]
}

/// The columns of a node with these ports, composed ones with their arrow
/// on the input side when they have one.
pub fn node_columns(
    [inputs, outputs]: [&[String]; 2],
    composed: &[String],
    value: f32,
) -> [f32; 3] {
    let width = |r: RowName| name_width(r.text) + r.indent;
    let arrow = |p: &String| !inputs.contains(p);
    columns_wide(
        inputs
            .iter()
            .map(|p| width(row_name(p, inputs, composed, true))),
        value,
        (outputs.iter()).map(|p| width(row_name(p, outputs, composed, arrow(p)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(inputs: &[&str], outputs: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
        let rows = port_rows(inputs, outputs);
        rows.iter().map(|r| (r.input, r.output)).collect()
    }

    #[test]
    fn ng90_a_channel_in_and_out_shares_a_row() {
        assert_eq!(
            rows(&["pos", "rot"], &["scl", "rot"]),
            [(Some(0), None), (Some(1), Some(1)), (None, Some(0))]
        );
        assert!(rows(&[], &[]).is_empty());
    }

    #[test]
    fn ng90_the_mesh_row_comes_first() {
        assert_eq!(
            rows(&["count", "mesh"], &["mesh"]),
            [(Some(1), Some(0)), (Some(0), None)]
        );
        assert_eq!(
            rows(&["pos"], &["out:mesh"]),
            [(None, Some(0)), (Some(0), None)]
        );
    }

    #[test]
    fn ng94_a_step_value_reads_its_key() {
        assert_eq!(short_name("op102.inset"), "inset");
        assert_eq!(short_name("pos.X"), "pos.X");
        assert_eq!(short_name("world"), "world");
    }

    #[test]
    fn ng95_the_value_column_fills_what_the_names_leave() {
        let columns = [40., 56., 30.];
        let [from, to] = value_span(columns, body_width(columns)).unwrap();
        assert_eq!((from, to - from), (SIDE_PAD + 40. + COLUMN_GAP, 56.));
        // A wider node widens the values, never the names.
        let [_, wide] = value_span(columns, body_width(columns) + 50.).unwrap();
        assert_eq!(wide - to, 50.);
        assert_eq!(value_span([40., 0., 30.], 200.), None);
        assert_eq!(value_width(&PortType::Vector3), 0.);
    }

    #[test]
    fn ng91_a_body_is_as_wide_as_the_columns_it_uses() {
        assert_eq!(body_width([40., 0., 0.]), 40. + 2. * SIDE_PAD);
        assert_eq!(
            body_width([40., 56., 30.]),
            126. + 2. * SIDE_PAD + 2. * COLUMN_GAP
        );
    }
}
