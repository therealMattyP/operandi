//! Component wires on a Material Group's board (plan 3.3, #1400; NG-27,
//! NG-29..29c, NG-270).
//!
//! A colour, UV or vector port splits into its parts (`r g b a`, `u v`,
//! `x y z w`). A wire end names a part after a dot: the input `in1.r`,
//! the channel `diffuse_color.g`, the output `out.x`. Only a part name
//! after the last dot counts (a texture setting's key, `texture.color`,
//! has a dot of its own), and only free node inputs, material channels
//! and free node outputs take parts.
//!
//! MaterialX has no wire to one part of a port, so when the board's nodes
//! become MaterialX (render, 3D view, .mtlx) each part wire goes through
//! standard nodes: an `extract` takes one part of an output, a
//! `combine2/3/4` builds an input from its parts (the undriven ones keep
//! the input's own value, NG-24). Their names start with `_part`, which
//! the Add menu never makes (free node names come from catalog labels).

use crate::materialx::doc::{Element, Port};

/// The prefix of every helper node the board writes for part wires.
pub const HELPER: &str = "_part";

/// The parts a MaterialX type splits into, in order (NG-27). `None`
/// for a type that doesn't split (a float, a shader, a filename).
pub fn parts(ty: &str) -> Option<&'static [&'static str]> {
    match ty {
        "color3" => Some(&["r", "g", "b"]),
        "color4" => Some(&["r", "g", "b", "a"]),
        // A material's vector2 is a UV: its parts are u and v (NG-27).
        "vector2" => Some(&["u", "v"]),
        "vector3" => Some(&["x", "y", "z"]),
        "vector4" => Some(&["x", "y", "z", "w"]),
        _ => None,
    }
}

/// Every part name a port may have.
const PART_NAMES: [&str; 10] = ["r", "g", "b", "a", "u", "v", "x", "y", "z", "w"];

/// A port name split into the port and its part: `in1.r` → (`in1`,
/// `Some("r")`), `in1` → (`in1`, `None`). Only a part name after the last
/// dot counts, so a texture setting's key (`texture.color`) stays whole.
pub fn split(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((port, part)) if PART_NAMES.contains(&part) => (port, Some(part)),
        _ => (name, None),
    }
}

/// The type at a wire end: the port's own type, or a part's (always a
/// float), or why the part doesn't exist.
pub fn end_type(port_ty: &str, part: Option<&str>, port: &str) -> crate::Result<String> {
    let Some(part) = part else {
        return Ok(port_ty.to_string());
    };
    match parts(port_ty) {
        Some(list) if list.contains(&part) => Ok("float".into()),
        Some(list) => Err(format!(
            "{port} has no part {part} (its parts are {})",
            list.join(", ")
        )),
        None => Err(format!("{port} is a {port_ty} and doesn't split")),
    }
}

/// Why `part` takes no wire while `whole`, its port, has a whole one on
/// that side (NG-29a).
pub fn under_whole(part: &str, whole: &str) -> String {
    format!(
        "{part} is part of {whole}, which has a whole wire on that side: cut it to wire its parts"
    )
}

fn index(ty: &str, part: &str) -> Option<usize> {
    parts(ty)?.iter().position(|p| *p == part)
}

/// The helper node that takes part `part` of `node`'s output `output`.
pub fn extract_name(node: &str, output: &str, part: &str) -> String {
    format!("{HELPER}_{node}_{output}_{part}")
}

/// The helper node that builds input `input` of `node` from its parts.
pub fn combine_name(node: &str, input: &str) -> String {
    format!("{HELPER}s_{node}_{input}")
}

/// An `extract` of part `part` of `node`'s `output`, whose type is `ty`.
pub fn extract(node: &str, output: &str, ty: &str, part: &str) -> Option<Element> {
    let k = index(ty, part)?;
    Some(Element {
        category: "extract".into(),
        name: extract_name(node, output, part),
        ty: "float".into(),
        inputs: vec![
            Port {
                name: "in".into(),
                ty: ty.into(),
                nodename: Some(node.into()),
                output: (output != "out").then(|| output.to_string()),
                ..Port::default()
            },
            Port {
                name: "index".into(),
                ty: "integer".into(),
                value: Some(k.to_string()),
                ..Port::default()
            },
        ],
        ..Element::default()
    })
}

/// One part of a split input: driven by node `Some(name)`, else its own
/// value.
pub struct Part {
    pub source: Option<String>,
    pub value: f64,
}

/// A `combine2/3/4` named `name` building a `ty` value from `parts`, in
/// order.
pub fn combine(name: String, ty: &str, parts: Vec<Part>) -> Element {
    let inputs = parts
        .into_iter()
        .enumerate()
        .map(|(k, p)| Port {
            name: format!("in{}", k + 1),
            ty: "float".into(),
            value: p.source.is_none().then(|| p.value.to_string()),
            nodename: p.source,
            ..Port::default()
        })
        .collect::<Vec<_>>();
    Element {
        category: format!("combine{}", inputs.len()),
        name,
        ty: ty.into(),
        inputs,
        ..Element::default()
    }
}

/// The numbers of a MaterialX value ("0.5, 0.2, 1"), padded with zeros
/// to `n` (a single number fills every part).
pub fn numbers(value: &str, n: usize) -> Vec<f64> {
    let v: Vec<f64> = value
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    match v.as_slice() {
        [one] => vec![*one; n],
        _ => (0..n).map(|k| v.get(k).copied().unwrap_or(0.)).collect(),
    }
}

/// Whether a scene saves a part wire or a split port (scene-features).
pub(crate) fn has_component_wires(scene: &crate::Scene) -> bool {
    scene.shader_tree.node_views.values().any(|g| {
        !g.display.is_empty()
            || g.wires.iter().any(|w| {
                split(&w.output).1.is_some()
                    || split(super::node_view::target_port(&w.to)).1.is_some()
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ng27_material_types_split_into_named_parts() {
        assert_eq!(parts("color3"), Some(&["r", "g", "b"][..]));
        assert_eq!(parts("vector2"), Some(&["u", "v"][..]));
        assert_eq!(parts("float"), None);
        assert_eq!(split("in1.r"), ("in1", Some("r")));
        assert_eq!(split("diffuse_color"), ("diffuse_color", None));
        assert_eq!(split("texture.color"), ("texture.color", None));
        assert_eq!(split("texture.color.g"), ("texture.color", Some("g")));
        assert_eq!(end_type("color3", Some("g"), "base").unwrap(), "float");
        assert!(end_type("color3", Some("x"), "base").is_err());
        assert!(end_type("float", Some("r"), "amount").is_err());
        assert_eq!(numbers("0.5, 0.25", 3), [0.5, 0.25, 0.]);
        assert_eq!(numbers("2", 3), [2.; 3]);
    }
}

#[cfg(test)]
#[path = "material_parts_tests.rs"]
mod board_tests;
