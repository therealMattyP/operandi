//! A surface's bump and normal map in standard MaterialX nodes, for the
//! renderers a render snapshot goes to (`tree_standard`,
//! `document_for_renderer`).
//!
//! MaterialX's own bump node needs UVs and measures heights against them.
//! Operandi's heights are in metres, and surfaces often have no UVs. So
//! `heighttonormal`, which compares how a height changes with how a pair
//! of coordinates changes, gets the world position as those coordinates:
//! once for each pair of axes, keeping the pair the surface faces most.
//! What it answers is the height's slope in metres per metre, which tilts
//! the normal as Cycles' Bump node does (Distance 1).
//!
//! OpenUSD works through everything under a node again for each input that
//! reads it (hdMtlx's `_GatherUpstreamNodes`), and a height can have many
//! layers under it. So each step here reads the one before it once: the
//! height is read three times in all, for the three pairs of axes. That is
//! why the tilt is a matrix, not sums over the answer's parts.
use super::tree_standard::{Surface, normal_map_node};
use std::fmt::Write as _;

/// `heighttonormal` divides its scale by this ("parity with Sobel
/// filtering", mx_heighttonormal_vector3.glsl).
const SOBEL: f64 = 16.;
/// Metres go in as millimetres: the node takes a pixel's step across the
/// surface for no step at all when its square is below 1e-8, which a
/// close-up in metres reaches.
const PER_METRE: f64 = 1000.;
/// A clear coat that follows the bump at least this much shares the
/// surface's normal (operandi_cycles.cpp).
const COAT_FOLLOWS: f64 = 0.999;

/// Sets the surface's normal from its normal map and bump height, and the
/// clear coat's, which follows them by `coat` (0..1).
pub(super) fn add(s: &mut Surface, coat: f64) {
    let map = normal_map_node(s);
    // A constant height has no slope.
    let height = s
        .port("bump")
        .filter(|p| p.nodename.is_some())
        .cloned()
        .map(|p| s.float(&p, 1.));
    if map.is_none() && height.is_none() {
        return;
    }
    let world = node(s, "normal", "vector3", &[SPACE]);
    let bump = height.map(|h| bumped(s, &h, &world));
    let coated = s.port("coat_weight").is_some();
    let normal = relief(s, 1., map.as_deref(), bump.as_deref(), &world);
    let coat_normal = match coat {
        c if !coated || c <= 0. => None,
        c if c >= COAT_FOLLOWS => Some(normal.clone()),
        c => Some(relief(s, c, map.as_deref(), bump.as_deref(), &world)),
    };
    set(s, "geometry_normal", &normal);
    if let Some(n) = coat_normal {
        set(s, "geometry_coat_normal", &n);
    }
}

const SPACE: (&str, &str, &str) = ("space", "string", "value=\"world\"");

fn set(s: &mut Surface, input: &str, node: &str) {
    s.inputs.push((
        input.into(),
        "vector3".into(),
        format!("nodename=\"{node}\""),
    ));
}

/// Writes a node with `inputs` (name, type, what it reads as an XML
/// attribute) and gives its name.
fn node(s: &mut Surface, category: &str, ty: &str, inputs: &[(&str, &str, &str)]) -> String {
    let name = s.fresh("relief");
    let _ = writeln!(s.nodes, "  <{category} name=\"{name}\" type=\"{ty}\">");
    for (input, ty, reads) in inputs {
        let _ = writeln!(
            s.nodes,
            "    <input name=\"{input}\" type=\"{ty}\" {reads} />"
        );
    }
    let _ = writeln!(s.nodes, "  </{category}>");
    name
}

fn from(node: &str) -> String {
    format!("nodename=\"{node}\"")
}

fn value(v: f64) -> String {
    format!("value=\"{v}\"")
}

/// `a` op `b` for nodes of one type.
fn two(s: &mut Surface, category: &str, ty: &str, a: &str, b: &str) -> String {
    node(
        s,
        category,
        ty,
        &[("in1", ty, &from(a)), ("in2", ty, &from(b))],
    )
}

fn scaled(s: &mut Surface, vector: &str, by: &str) -> String {
    node(
        s,
        "multiply",
        "vector3",
        &[("in1", "vector3", &from(vector)), ("in2", "float", by)],
    )
}

fn part(s: &mut Surface, vector: &str, k: usize) -> String {
    let index = format!("value=\"{k}\"");
    node(
        s,
        "extract",
        "float",
        &[
            ("in", "vector3", &from(vector)),
            ("index", "integer", &index),
        ],
    )
}

fn parts(s: &mut Surface, vector: &str) -> [String; 3] {
    [0, 1, 2].map(|k| part(s, vector, k))
}

fn normalized(s: &mut Surface, vector: &str) -> String {
    node(
        s,
        "normalize",
        "vector3",
        &[("in", "vector3", &from(vector))],
    )
}

fn dot(s: &mut Surface, a: &str, b: &str) -> String {
    node(
        s,
        "dotproduct",
        "float",
        &[("in1", "vector3", &from(a)), ("in2", "vector3", &from(b))],
    )
}

/// The surface's own normal `world` tilted by `height`; not made one long.
fn bumped(s: &mut Surface, height: &str, world: &str) -> String {
    let position = node(s, "position", "vector3", &[SPACE]);
    let position = scaled(s, &position, &value(PER_METRE));
    let p = parts(s, &position);
    // Each world axis with only its part along the surface left.
    let along = ["1, 0, 0", "0, 1, 0", "0, 0, 1"].map(|axis| {
        let axis = format!("value=\"{axis}\"");
        let facing = node(
            s,
            "dotproduct",
            "float",
            &[("in1", "vector3", &from(world)), ("in2", "vector3", &axis)],
        );
        let off = scaled(s, world, &from(&facing));
        node(
            s,
            "subtract",
            "vector3",
            &[("in1", "vector3", &axis), ("in2", "vector3", &from(&off))],
        )
    });
    let [x, y, z] = [0, 1, 2].map(|away| {
        // The other two axes, in turn.
        let (u, v) = ((away + 1) % 3, (away + 2) % 3);
        plane_bump(s, height, [&p[u], &p[v]], [&along[u], &along[v], world])
    });
    // Each pair is worked out everywhere and picked last: the node looks
    // at the pixels next to it, which must be using the same pair.
    let facing = node(s, "absval", "vector3", &[("in", "vector3", &from(world))]);
    let [fx, fy, fz] = parts(s, &facing);
    let xy = two(s, "max", "float", &fx, &fy);
    let side = pick(s, [&fx, &fy], [&x, &y]);
    pick(s, [&fz, &xy], [&z, &side])
}

/// `then[0]` where `when[0]` ≥ `when[1]`, else `then[1]`.
fn pick(s: &mut Surface, when: [&str; 2], then: [&str; 2]) -> String {
    node(
        s,
        "ifgreatereq",
        "vector3",
        &[
            ("value1", "float", &from(when[0])),
            ("value2", "float", &from(when[1])),
            ("in1", "vector3", &from(then[0])),
            ("in2", "vector3", &from(then[1])),
        ],
    )
}

/// The tilted normal as the two world coordinates `at` see the height.
/// `axes`: the way each goes along the surface, then the surface's normal.
fn plane_bump(s: &mut Surface, height: &str, at: [&str; 2], axes: [&str; 3]) -> String {
    let at = node(
        s,
        "combine2",
        "vector2",
        &[
            ("in1", "float", &from(at[0])),
            ("in2", "float", &from(at[1])),
        ],
    );
    let packed = node(
        s,
        "heighttonormal",
        "vector3",
        &[
            ("in", "float", height),
            ("scale", "float", &value(SOBEL * PER_METRE)),
            ("texcoord", "vector2", &from(&at)),
        ],
    );
    // The answer is (−dh/du, −dh/dv, 1), made one long and moved to 0..1.
    let doubled = scaled(s, &packed, &value(2.));
    let answer = node(
        s,
        "subtract",
        "vector3",
        &[
            ("in1", "vector3", &from(&doubled)),
            ("in2", "float", &value(1.)),
        ],
    );
    // Its three parts along `axes`, added up.
    let [u, v, up] = axes.map(from);
    let axes = node(
        s,
        "creatematrix",
        "matrix33",
        &[
            ("in1", "vector3", &u),
            ("in2", "vector3", &v),
            ("in3", "vector3", &up),
        ],
    );
    node(
        s,
        "transformmatrix",
        "vector3",
        &[
            ("in", "vector3", &from(&answer)),
            ("mat", "matrix33", &from(&axes)),
        ],
    )
}

/// The normal with a normal map and a bump at `strength` (0..1), as
/// Cycles' Normal Map and Bump nodes give it one after the other.
fn relief(
    s: &mut Surface,
    strength: f64,
    map: Option<&str>,
    bump: Option<&str>,
    world: &str,
) -> String {
    let under = match map {
        Some(map) if strength < 1. => weaker(s, map, world, strength),
        Some(map) => map.to_owned(),
        None => world.to_owned(),
    };
    let Some(bump) = bump else { return under };
    let tilted = match map {
        Some(_) => over_map(s, bump, &under, world),
        None => bump.to_owned(),
    };
    let tilted = normalized(s, &tilted);
    if strength < 1. {
        weaker(s, &tilted, &under, strength)
    } else {
        tilted
    }
}

/// The bump of the surface's normal `world`, `bump`, on the normal `under`
/// instead: `under` tilted by as much slope along the surface. With B, N
/// and W those three it is N (B·W) (N·W) + N × (B × W), not one long.
fn over_map(s: &mut Surface, bump: &str, under: &str, world: &str) -> String {
    let up = dot(s, bump, world);
    let facing = dot(s, under, world);
    let size = two(s, "multiply", "float", &up, &facing);
    let kept = scaled(s, under, &from(&size));
    let turn = two(s, "crossproduct", "vector3", bump, world);
    let tilt = two(s, "crossproduct", "vector3", under, &turn);
    two(s, "add", "vector3", &kept, &tilt)
}

/// `normal` at `strength`, over the normal `under`.
fn weaker(s: &mut Surface, normal: &str, under: &str, strength: f64) -> String {
    let mixed = node(
        s,
        "mix",
        "vector3",
        &[
            ("fg", "vector3", &from(normal)),
            ("bg", "vector3", &from(under)),
            ("mix", "float", &value(strength)),
        ],
    );
    normalized(s, &mixed)
}

#[cfg(test)]
#[path = "tree_relief_tests.rs"]
mod tests;
