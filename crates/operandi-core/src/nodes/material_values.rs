//! The shared value nodes on materials (NG-271, plan 3.4; NG-253).
//!
//! On a Material Group's board, Math, Clamp, Linear Blend and Switch keep
//! the rig's names and ports but are saved as one MaterialX `float` node
//! each, so the file stays standard. This file is the mapping both ways:
//! which MaterialX node a shared node is saved as, which shared node a
//! MaterialX node reads back as, and the port names shown for the saved
//! ones. They calculate as MaterialX does (Sylvain, 2026-12-25).
//!
//! Expression has no MaterialX node, so it isn't offered on materials.

use super::value_nodes::{self, MATH_OPS, MathOp, ValueNode};

/// The MaterialX output type every shared value node is saved with.
pub const TYPE: &str = "float";

/// Math: A and B are `in1` and `in2` whatever the operation.
const MATH_PORTS: &[(&str, &str)] = &[("A", "in1"), ("B", "in2")];
const CLAMP_PORTS: &[(&str, &str)] = &[("A", "in"), ("Min", "low"), ("Max", "high")];
/// MaterialX `mix` goes from `bg` to `fg` as `mix` goes from 0 to 1.
const BLEND_PORTS: &[(&str, &str)] = &[("A", "bg"), ("B", "fg"), ("Blend", "mix")];
/// MaterialX `switch` has ten choices, picked by position.
const SWITCH_PORTS: &[(&str, &str)] = &[
    ("Index", "which"),
    ("A", "in1"),
    ("B", "in2"),
    ("C", "in3"),
    ("D", "in4"),
    ("E", "in5"),
    ("F", "in6"),
    ("G", "in7"),
    ("H", "in8"),
    ("I", "in9"),
    ("J", "in10"),
];

/// The Math operation a MaterialX node of `category` is, if any.
pub fn math_op(category: &str) -> Option<&'static MathOp> {
    MATH_OPS.iter().find(|m| m.materialx == category)
}

/// The shared value node a MaterialX node reads back as (NG-271): any
/// `float` node of a kind the set saves as, whoever wrote it.
pub fn shared(category: &str, ty: &str) -> Option<&'static ValueNode> {
    if ty != TYPE {
        return None;
    }
    if math_op(category).is_some() {
        return value_nodes::get("math");
    }
    value_nodes::SET
        .iter()
        .find(|n| n.materialx == Some(category))
}

/// Shown and saved port names of a shared node on materials.
fn ports(node: &ValueNode) -> &'static [(&'static str, &'static str)] {
    match node.id {
        "math" => MATH_PORTS,
        "clamp" => CLAMP_PORTS,
        "blend" => BLEND_PORTS,
        "switch" => SWITCH_PORTS,
        _ => &[],
    }
}

/// The name shown for saved input `input` of a MaterialX node (`in1` of a
/// Math node shows as A); `None` when it isn't a shared node's.
pub fn shown_port(category: &str, ty: &str, input: &str) -> Option<&'static str> {
    let node = shared(category, ty)?;
    ports(node)
        .iter()
        .find(|(_, saved)| *saved == input)
        .map(|(shown, _)| *shown)
}

/// Where saved input `input` sits among a shared node's ports (A before B,
/// Index first on Switch), so the board shows them in the rig's order;
/// other inputs keep their definition's order after them.
pub fn port_rank(category: &str, ty: &str, input: &str) -> usize {
    shared(category, ty)
        .and_then(|node| ports(node).iter().position(|(_, saved)| *saved == input))
        .unwrap_or(usize::MAX)
}

/// The MaterialX node definition of a shared node saved as `category`
/// (`ND_subtract_float`), for its inputs and defaults.
pub fn nodedef(category: &str, ty: &str) -> Option<String> {
    shared(category, ty).map(|_| format!("ND_{category}_{TYPE}"))
}

/// The title a saved shared node shows: Math names its operation
/// ("Math (subtract)"), the others their shared name.
pub fn title(category: &str, ty: &str) -> Option<String> {
    let node = shared(category, ty)?;
    Some(match math_op(category) {
        Some(op) => format!("{} ({})", node.name, op.name),
        None => node.name.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ng271_every_math_operation_reads_back_as_math() {
        for op in MATH_OPS {
            assert_eq!(shared(op.materialx, "float").unwrap().id, "math");
            assert_eq!(shown_port(op.materialx, "float", "in1"), Some("A"));
            assert_eq!(shown_port(op.materialx, "float", "in2"), Some("B"));
        }
        assert_eq!(
            title("subtract", "float").as_deref(),
            Some("Math (subtract)")
        );
        assert_eq!(math_op("min").unwrap().name, "min");
    }

    #[test]
    fn ng271_clamp_blend_and_switch_keep_the_rigs_port_names() {
        assert_eq!(shown_port("clamp", "float", "low"), Some("Min"));
        assert_eq!(shown_port("clamp", "float", "high"), Some("Max"));
        assert_eq!(shown_port("mix", "float", "bg"), Some("A"));
        assert_eq!(shown_port("mix", "float", "fg"), Some("B"));
        assert_eq!(shown_port("mix", "float", "mix"), Some("Blend"));
        assert_eq!(title("mix", "float").as_deref(), Some("Linear Blend"));
        assert_eq!(shown_port("switch", "float", "which"), Some("Index"));
        assert_eq!(shown_port("switch", "float", "in10"), Some("J"));
        // Every saved port is a real input of the standard definition.
        for (cat, node) in [
            ("add", "math"),
            ("clamp", "clamp"),
            ("mix", "blend"),
            ("switch", "switch"),
        ] {
            let def = crate::materialx::stdlib::standard_def(&nodedef(cat, "float").unwrap())
                .unwrap_or_else(|| panic!("ND_{cat}_float is a standard node"));
            for (_, saved) in ports(value_nodes::get(node).unwrap()) {
                assert!(def.inputs.iter().any(|i| i.name == *saved), "{cat}.{saved}");
            }
        }
    }

    #[test]
    fn ng271_colour_nodes_and_expressions_stay_raw() {
        assert!(shared("add", "color3").is_none());
        assert!(shared("mix", "color3").is_none());
        assert!(shared("noise3d", "float").is_none());
        assert!(shown_port("add", "color3", "in1").is_none());
    }
}

#[cfg(test)]
#[path = "material_values_board_tests.rs"]
mod board_tests;
