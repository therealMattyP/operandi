//! Value nodes (NG-253): Math, Clamp, Expression, Linear Blend and Switch.
//!
//! One shared set every domain offers, with the same names, inputs,
//! settings and behaviour (Sylvain, 2026-12-13, Q23), so a mesh level would
//! compute a bevel width the way the rig computes a channel. Each domain
//! only decides how they're stored and evaluated: the rig keeps them as
//! `mod.<id>` pieces (`rigging/rig.rs`), materials save them as the
//! matching MaterialX nodes ([`ValueNode::materialx`], [`MathOp::materialx`]).
//!
//! They work on value types only (NG-21): every input and the output is a
//! `number`.

use super::graph_types::PortType;

/// The output every value node has.
pub const OUTPUT: &str = "out";

/// An input a value node always shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    /// The port name (`A`, `Min`...).
    pub name: &'static str,
    pub ty: PortType,
    /// The setting it reads while unwired (`Min` reads `min`); `None`
    /// reads 0.
    pub setting: Option<&'static str>,
}

/// Inputs a node can take beyond its fixed ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreInputs {
    None,
    /// Switch: any number of choices; it picks among its wired inputs other
    /// than `Index`, in name order.
    Choices,
    /// Expression: one input per variable its formula reads.
    Formula,
}

/// A number setting and its default.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub name: &'static str,
    pub default: f64,
}

/// One kind of value node.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueNode {
    /// The kind's id in every domain (`math`); the rig stores `mod.<id>`.
    pub id: &'static str,
    /// The name every domain shows.
    pub name: &'static str,
    /// What it does, in one line: the Add menu's tooltip in every domain.
    pub about: &'static str,
    pub inputs: &'static [Input],
    pub more: MoreInputs,
    pub settings: &'static [Setting],
    /// The MaterialX node it saves as on materials; `None` when there is
    /// none (an expression), or when it depends on the setting (Math: see
    /// [`MathOp::materialx`]).
    pub materialx: Option<&'static str>,
}

const fn num(name: &'static str, setting: Option<&'static str>) -> Input {
    Input {
        name,
        ty: PortType::Number,
        setting,
    }
}

/// The shared set, in Add menu order.
pub const SET: &[ValueNode] = &[
    ValueNode {
        id: "expression",
        name: "Expression",
        about: "Out is a formula of its inputs, one per variable (time and frame built in).",
        inputs: &[],
        more: MoreInputs::Formula,
        settings: &[],
        materialx: None,
    },
    ValueNode {
        id: "blend",
        name: "Linear Blend",
        about: "Out goes from A to B as Blend goes from 0 to 1.",
        inputs: &[num("A", None), num("B", None), num("Blend", Some("blend"))],
        more: MoreInputs::None,
        settings: &[Setting {
            name: "blend",
            default: 0.,
        }],
        materialx: Some("mix"),
    },
    ValueNode {
        id: "math",
        name: "Math",
        about: "Out is A and B combined by one operation: add, subtract, multiply, divide, min, max or power.",
        inputs: &[num("A", None), num("B", None)],
        more: MoreInputs::None,
        settings: &[],
        materialx: None,
    },
    ValueNode {
        id: "clamp",
        name: "Clamp",
        about: "Out is A held between Min and Max.",
        inputs: &[
            num("A", None),
            num("Min", Some("min")),
            num("Max", Some("max")),
        ],
        more: MoreInputs::None,
        settings: &[
            Setting {
                name: "min",
                default: 0.,
            },
            Setting {
                name: "max",
                default: 1.,
            },
        ],
        materialx: Some("clamp"),
    },
    ValueNode {
        id: "switch",
        name: "Switch",
        about: "Out is the input Index picks among the others, in name order, counting from 0.",
        inputs: &[num("Index", Some("index")), num("A", None), num("B", None)],
        more: MoreInputs::Choices,
        settings: &[Setting {
            name: "index",
            default: 0.,
        }],
        materialx: Some("switch"),
    },
];

/// The value node with this id.
pub fn get(id: &str) -> Option<&'static ValueNode> {
    SET.iter().find(|n| n.id == id)
}

/// A Math operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MathOp {
    /// The `op` setting's value.
    pub name: &'static str,
    /// What every domain's menu calls it (NG-253).
    pub label: &'static str,
    /// What it computes, written with its inputs (#1193).
    pub formula: &'static str,
    /// The MaterialX node it saves as.
    pub materialx: &'static str,
}

/// Math's operations, in menu order; the first is the default.
pub const MATH_OPS: &[MathOp] = &[
    MathOp {
        name: "add",
        label: "Add",
        formula: "A + B",
        materialx: "add",
    },
    MathOp {
        name: "subtract",
        label: "Subtract",
        formula: "A − B",
        materialx: "subtract",
    },
    MathOp {
        name: "multiply",
        label: "Multiply",
        formula: "A × B",
        materialx: "multiply",
    },
    MathOp {
        name: "divide",
        label: "Divide",
        formula: "A ÷ B",
        materialx: "divide",
    },
    MathOp {
        name: "min",
        label: "Minimum",
        formula: "min(A, B)",
        materialx: "min",
    },
    MathOp {
        name: "max",
        label: "Maximum",
        formula: "max(A, B)",
        materialx: "max",
    },
    MathOp {
        name: "power",
        label: "Power",
        formula: "A ^ B",
        materialx: "power",
    },
];

/// The Math operation named `op`; the default (add) for any other name.
pub fn math_op(op: Option<&str>) -> &'static MathOp {
    op.and_then(|o| MATH_OPS.iter().find(|m| m.name == o))
        .unwrap_or(&MATH_OPS[0])
}

/// A setting's default; `None` when the kind has no such setting.
pub fn default_setting(id: &str, setting: &str) -> Option<f64> {
    get(id)?
        .settings
        .iter()
        .find(|s| s.name == setting)
        .map(|s| s.default)
}

/// What a value node reads while it's evaluated. Each domain fills it from
/// its own storage.
pub struct Eval<'a> {
    /// A wired input's value; `None` while unwired.
    pub input: &'a dyn Fn(&str) -> Option<f64>,
    /// A stored number setting (`blend`, `min`...), its default when unset.
    pub setting: &'a dyn Fn(&str) -> f64,
    /// Math's `op` setting.
    pub op: Option<&'a str>,
    /// The names of the wired inputs (Switch picks among them).
    pub wired: &'a [String],
    /// The domain's expression result (the formula, with its own built-ins
    /// such as `time`); 0 when it doesn't parse.
    pub expression: &'a dyn Fn() -> f64,
}

/// The node's output from its inputs (NG-253; RG-60..62). Unwired inputs
/// read their setting, or 0.
pub fn evaluate(id: &str, ev: &Eval) -> Option<f64> {
    let node = get(id)?;
    let read = |name: &str| -> f64 {
        (ev.input)(name).unwrap_or_else(|| {
            node.inputs
                .iter()
                .find(|i| i.name == name)
                .and_then(|i| i.setting)
                .map_or(0., |s| (ev.setting)(s))
        })
    };
    Some(match id {
        "blend" => {
            let t = read("Blend").clamp(0., 1.);
            read("A") + (read("B") - read("A")) * t
        }
        "math" => {
            let (a, b) = (read("A"), read("B"));
            match math_op(ev.op).name {
                "subtract" => a - b,
                "multiply" => a * b,
                "divide" => a / b,
                "min" => a.min(b),
                "max" => a.max(b),
                "power" => a.powf(b),
                _ => a + b,
            }
        }
        "clamp" => {
            let (lo, hi) = (read("Min"), read("Max"));
            read("A").max(lo.min(hi)).min(hi.max(lo))
        }
        "switch" => {
            let index = read("Index").round().max(0.) as usize;
            let mut names: Vec<&String> = ev.wired.iter().filter(|n| *n != "Index").collect();
            names.sort();
            names.get(index).map_or(0., |n| read(n))
        }
        "expression" => (ev.expression)(),
        _ => return None,
    })
}
