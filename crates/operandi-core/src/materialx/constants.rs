//! Standard MaterialX nodes on constant inputs, worked out while a graph
//! is converted (`from_cycles`, `expand`): a graph of plain values gives
//! plain values, and what is off in a surface can be told from its inputs
//! (`openpbr_mix`).
use super::doc::{Element, Port, numbers};

/// MaterialX text for numbers.
pub(super) fn text(v: &[f64]) -> String {
    v.iter()
        .map(|x| format!("{}", *x as f32))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How many numbers a MaterialX type holds.
pub(super) fn width(ty: &str) -> usize {
    match ty {
        "vector2" => 2,
        "color3" | "vector3" => 3,
        "color4" | "vector4" => 4,
        _ => 1,
    }
}

/// The numbers a port is set to, when it isn't wired. A colour in
/// another colour space than the renderer's is left for the reader to
/// convert, like a wire.
pub(super) fn value(p: &Port) -> Option<Vec<f64>> {
    let foreign = p.ty.starts_with("color")
        && p.colorspace
            .as_deref()
            .is_some_and(|c| !matches!(c, "lin_rec709" | "none" | ""));
    if foreign || p.nodename.is_some() || p.nodegraph.is_some() || p.interfacename.is_some() {
        return None;
    }
    p.value.as_deref().and_then(numbers)
}

/// A one-input node (`in`) on one component; `None` outside its domain or
/// for another category.
pub(super) fn one(category: &str, x: f64) -> Option<f64> {
    let v = match category {
        "absval" => x.abs(),
        "acos" => x.acos(),
        "asin" => x.asin(),
        "ceil" => x.ceil(),
        "cos" => x.cos(),
        "dot" => x,
        "exp" => x.exp(),
        "floor" => x.floor(),
        "ln" => x.ln(),
        "sign" => {
            if x == 0. {
                0.
            } else {
                x.signum()
            }
        }
        "sin" => x.sin(),
        "sqrt" => x.sqrt(),
        "tan" => x.tan(),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

/// A two-input node (`in1`, `in2`) on one component.
pub(super) fn two(category: &str, a: f64, b: f64) -> Option<f64> {
    let v = match category {
        "add" => a + b,
        "divide" => a / b,
        "max" => a.max(b),
        "min" => a.min(b),
        // MaterialX's modulo is floored, as GLSL's and OSL's are.
        "modulo" => a - b * (a / b).floor(),
        "multiply" => a * b,
        "power" => a.powf(b),
        "subtract" => a - b,
        _ => return None,
    };
    v.is_finite().then_some(v)
}

/// `f` over two values, a single number repeating.
pub(super) fn broadcast(
    a: &[f64],
    b: &[f64],
    f: impl Fn(f64, f64) -> Option<f64>,
) -> Option<Vec<f64>> {
    let at = |v: &[f64], i: usize| v.get(if v.len() == 1 { 0 } else { i }).copied();
    (0..a.len().max(b.len()))
        .map(|i| f(at(a, i)?, at(b, i)?))
        .collect()
}

/// What `el` gives when every input it needs is a value.
pub(super) fn element(el: &Element) -> Option<Vec<f64>> {
    let get = |k: &str| el.input(k).and_then(value);
    let size = width(&el.ty);
    match el.category.as_str() {
        "constant" => get("value"),
        "convert" => {
            let v = get("in")?;
            match v.len() {
                1 => Some(vec![v[0]; size]),
                n if n >= size => Some(v[..size].to_vec()),
                _ => None,
            }
        }
        "extract" => {
            let i = get("index")?.first().copied()?;
            Some(vec![*get("in")?.get(i as usize)?])
        }
        "combine3" => Some(vec![get("in1")?[0], get("in2")?[0], get("in3")?[0]]),
        "dotproduct" => Some(vec![
            get("in1")?
                .iter()
                .zip(get("in2")?)
                .map(|(a, b)| a * b)
                .sum(),
        ]),
        "mix" => {
            let m = get("mix")?;
            let fg = broadcast(&get("fg")?, &m, |x, m| Some(x * m))?;
            let bg = broadcast(&get("bg")?, &m, |x, m| Some(x * (1. - m)))?;
            broadcast(&fg, &bg, |x, y| Some(x + y))
        }
        cat @ ("ifequal" | "ifgreater" | "ifgreatereq") => {
            let (a, b) = (get("value1")?[0], get("value2")?[0]);
            let on = match cat {
                "ifequal" => a == b,
                "ifgreater" => a > b,
                _ => a >= b,
            };
            get(if on { "in1" } else { "in2" })
        }
        cat => match (get("in1"), get("in2")) {
            (Some(a), Some(b)) => broadcast(&a, &b, |x, y| two(cat, x, y)),
            _ => get("in")?.iter().map(|x| one(cat, *x)).collect(),
        },
    }
}
