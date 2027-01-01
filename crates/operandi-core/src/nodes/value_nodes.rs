//! Value nodes (NG-253): Math, Clamp, Expression, Linear Blend, Switch and
//! the rest of [`SET`].
//!
//! One shared set every domain offers, with the same names, inputs,
//! settings and behaviour (Sylvain, 2026-12-13, Q23), so a mesh level would
//! compute a bevel width the way the rig computes a channel. Each domain
//! only decides how they're stored and evaluated: the rig keeps them as
//! `mod.<id>` pieces (`rigging/rig.rs`), materials save them as the
//! matching MaterialX nodes ([`ValueNode::materialx`], [`MathOp::materialx`]).
//!
//! They work on value types only (NG-21): every input and the output is a
//! `number`. A truth value is a number too: 0 is false, anything else true.
//! A point is three of them named like an item's parts (`A.X`, `A.Y`, `A.Z`),
//! so one wire can carry it whole later (NG-27).
//! A node with no MaterialX counterpart (Logic...) isn't offered on materials.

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
    /// than `Index`, in name order. Math Multi: it combines all of them.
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

const fn set(name: &'static str, default: f64) -> Setting {
    Setting { name, default }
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
        inputs: &[
            num("A", Some("a")),
            num("B", Some("b")),
            num("Blend", Some("blend")),
        ],
        more: MoreInputs::None,
        settings: &[set("a", 0.), set("b", 0.), set("blend", 0.)],
        materialx: Some("mix"),
    },
    ValueNode {
        id: "math",
        name: "Math",
        about: "Out is A and B combined by one operation: add, subtract, multiply, divide, min, max or power.",
        inputs: &[num("A", Some("a")), num("B", Some("b"))],
        more: MoreInputs::None,
        settings: &[set("a", 0.), set("b", 0.)],
        materialx: None,
    },
    ValueNode {
        id: "mathMulti",
        name: "Math Multi",
        about: "Out is all wired inputs combined by one operation, in name order: add, subtract, multiply, divide, min, max or average.",
        inputs: &[num("A", None), num("B", None)],
        more: MoreInputs::Choices,
        settings: &[],
        materialx: None,
    },
    ValueNode {
        id: "logic",
        name: "Logic",
        about: "Out is True when the comparison of A and B holds, False when it doesn't.",
        inputs: &[
            num("A", Some("a")),
            num("B", Some("b")),
            num("True", Some("true")),
            num("False", Some("false")),
        ],
        more: MoreInputs::None,
        settings: &[
            set("a", 0.),
            set("b", 0.),
            set("true", 1.),
            set("false", 0.),
        ],
        materialx: None,
    },
    ValueNode {
        id: "clamp",
        name: "Clamp",
        about: "Out is A held between Min and Max.",
        inputs: &[
            num("A", Some("a")),
            num("Min", Some("min")),
            num("Max", Some("max")),
        ],
        more: MoreInputs::None,
        settings: &[set("a", 0.), set("min", 0.), set("max", 1.)],
        materialx: Some("clamp"),
    },
    ValueNode {
        id: "switch",
        name: "Switch",
        about: "Out is the input Index picks among the others, in name order, counting from 0.",
        inputs: &[num("Index", Some("index")), num("A", None), num("B", None)],
        more: MoreInputs::Choices,
        settings: &[set("index", 0.)],
        materialx: Some("switch"),
    },
    ValueNode {
        id: "measureDistance",
        name: "Measure Distance",
        about: "Out is the distance between point A and point B, each given as X, Y and Z.",
        inputs: &[
            num("A.X", Some("a.X")),
            num("A.Y", Some("a.Y")),
            num("A.Z", Some("a.Z")),
            num("B.X", Some("b.X")),
            num("B.Y", Some("b.Y")),
            num("B.Z", Some("b.Z")),
        ],
        more: MoreInputs::None,
        settings: &[
            set("a.X", 0.),
            set("a.Y", 0.),
            set("a.Z", 0.),
            set("b.X", 0.),
            set("b.Y", 0.),
            set("b.Z", 0.),
        ],
        materialx: None,
    },
    ValueNode {
        id: "random",
        name: "Random",
        about: "Out is a random number from Min to Max; the same Seed always gives the same one.",
        inputs: &[
            num("Seed", Some("seed")),
            num("Min", Some("min")),
            num("Max", Some("max")),
        ],
        more: MoreInputs::None,
        settings: &[set("seed", 0.), set("min", 0.), set("max", 1.)],
        materialx: None,
    },
];

/// The value node with this id.
pub fn get(id: &str) -> Option<&'static ValueNode> {
    SET.iter().find(|n| n.id == id)
}

/// An operation of Math, Math Multi or Logic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MathOp {
    /// The `op` setting's value.
    pub name: &'static str,
    /// What every domain's menu calls it (NG-253).
    pub label: &'static str,
    /// What it computes, written with its inputs (#1193).
    pub formula: &'static str,
    /// The MaterialX node it saves as; empty when there is none.
    pub materialx: &'static str,
}

const fn op(name: &'static str, label: &'static str, formula: &'static str) -> MathOp {
    MathOp {
        name,
        label,
        formula,
        materialx: "",
    }
}

/// Math Multi's operations, in menu order; the first is the default.
pub const MULTI_OPS: &[MathOp] = &[
    op("add", "Add", "A + B + …"),
    op("subtract", "Subtract", "A − B − …"),
    op("multiply", "Multiply", "A × B × …"),
    op("divide", "Divide", "A ÷ B ÷ …"),
    op("min", "Minimum", "min(A, B, …)"),
    op("max", "Maximum", "max(A, B, …)"),
    op("average", "Average", "(A + B + …) ÷ count"),
];

/// Logic's comparisons, in menu order; the first is the default.
pub const LOGIC_OPS: &[MathOp] = &[
    op("equal", "Equal", "A = B"),
    op("notEqual", "Not Equal", "A ≠ B"),
    op("greaterThan", "Greater Than", "A > B"),
    op("greaterThanOrEqual", "Greater Than or Equal", "A ≥ B"),
    op("lessThan", "Less Than", "A < B"),
    op("lessThanOrEqual", "Less Than or Equal", "A ≤ B"),
    op("and", "And", "A and B"),
    op("or", "Or", "A or B"),
];

/// The operations a kind of node offers, in menu order; none for a kind
/// without an `op` setting.
pub fn ops(id: &str) -> &'static [MathOp] {
    match id {
        "math" => MATH_OPS,
        "mathMulti" => MULTI_OPS,
        "logic" => LOGIC_OPS,
        _ => &[],
    }
}

/// The operation a node of kind `id` runs with its `op` setting: the
/// kind's default (its first) for any other name, `None` for a kind
/// without one.
pub fn operation(id: &str, op: Option<&str>) -> Option<&'static MathOp> {
    let all = ops(id);
    op.and_then(|o| all.iter().find(|m| m.name == o))
        .or(all.first())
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
    /// A wired input's value; `None` while unwired, or when what it is wired
    /// to gives none.
    pub input: &'a dyn Fn(&str) -> Option<f64>,
    /// A stored number setting (`blend`, `min`...), its default when unset.
    pub setting: &'a dyn Fn(&str) -> f64,
    /// The `op` setting of Math, Math Multi or Logic.
    pub op: Option<&'a str>,
    /// The names of the wired inputs (Switch picks among them).
    pub wired: &'a [String],
    /// The domain's expression result (the formula, with its own built-ins
    /// such as `time`); 0 when it doesn't parse.
    pub expression: &'a dyn Fn() -> f64,
}

/// The node's output from its inputs (NG-253; RG-60..62). Unwired inputs
/// read their setting, or 0. `None` when the node gives no value.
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
                "divide" => divide(a, b),
                "min" => a.min(b),
                "max" => a.max(b),
                "power" => a.powf(b),
                _ => a + b,
            }
        }
        "mathMulti" => {
            let mut names: Vec<&String> = ev.wired.iter().collect();
            names.sort();
            // One whose source gives no value isn't counted, like an unwired one.
            let values: Vec<f64> = names.iter().filter_map(|n| (ev.input)(n)).collect();
            combine(operation(id, ev.op)?.name, &values)
        }
        "logic" => {
            let port = if holds(operation(id, ev.op)?.name, read("A"), read("B")) {
                "True"
            } else {
                "False"
            };
            read(port)
        }
        "measureDistance" => ["X", "Y", "Z"]
            .iter()
            .map(|c| read(&format!("A.{c}")) - read(&format!("B.{c}")))
            .fold(0., f64::hypot),
        "random" => {
            // Either way round, the same seed gives the same number.
            let (a, b) = (read("Min"), read("Max"));
            let (lo, hi) = (a.min(b), a.max(b));
            lo + (hi - lo) * random(read("Seed"))
        }
        "clamp" => {
            let (lo, hi) = (read("Min"), read("Max"));
            read("A").max(lo.min(hi)).min(hi.max(lo))
        }
        "switch" => {
            // A fraction is cut off; outside the choices it gives 0.
            let index = read("Index").floor();
            if index < 0. {
                return Some(0.);
            }
            let index = index as usize;
            let mut names: Vec<&String> = ev.wired.iter().filter(|n| *n != "Index").collect();
            names.sort();
            match names.get(index) {
                // The choice's source may give no value: then Switch gives none.
                Some(n) => (ev.input)(n)?,
                None => 0.,
            }
        }
        "expression" => (ev.expression)(),
        _ => return None,
    })
}

/// A divisor this small counts as 0 (RNB-20: measured at this size; where
/// the limit is isn't known).
const DIVISOR_ZERO: f64 = 1e-12;

/// Math's Divide: 0 when the divisor is 0 (RNB-20).
fn divide(a: f64, b: f64) -> f64 {
    if b.abs() <= DIVISOR_ZERO { 0. } else { a / b }
}

/// Math Multi: `values` combined from the first to the last; 0 for none.
fn combine(op: &str, values: &[f64]) -> f64 {
    let step: fn(f64, f64) -> f64 = match op {
        "subtract" => |a, b| a - b,
        "multiply" => |a, b| a * b,
        "divide" => divide,
        "min" => f64::min,
        "max" => f64::max,
        _ => |a, b| a + b,
    };
    let all = values.iter().copied().reduce(step).unwrap_or(0.);
    if op == "average" && !values.is_empty() {
        all / values.len() as f64
    } else {
        all
    }
}

/// Two numbers closer than this are equal for Logic, whatever their size,
/// and so are two closer than [`EQUAL_SHARE`] of the larger one (measured,
/// RLN-Q01).
const EQUAL_WITHIN: f64 = 1e-10;
const EQUAL_SHARE: f64 = 2.97619e-7;

/// Whether Logic's comparison holds. Every comparison takes nearly equal
/// numbers as equal, so 0.1 + 0.2 equals 0.3; And and Or take anything but
/// exactly 0 as true.
fn holds(op: &str, a: f64, b: f64) -> bool {
    let same = (a - b).abs() <= EQUAL_WITHIN.max(EQUAL_SHARE * a.abs().max(b.abs()));
    match op {
        "notEqual" => !same,
        "greaterThan" => a > b && !same,
        "greaterThanOrEqual" => a > b || same,
        "lessThan" => a < b && !same,
        "lessThanOrEqual" => a < b || same,
        "and" => a != 0. && b != 0.,
        "or" => a != 0. || b != 0.,
        _ => same,
    }
}

/// A number from 0 up to 1 that depends on `seed` alone (SplitMix64's
/// mixing steps, public domain), the same on every computer.
fn random(seed: f64) -> f64 {
    // -0 and 0 are the same seed.
    let mut z = (seed + 0.).to_bits().wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}
