use super::*;
use crate::graph_view::{self, GraphSpace};
use crate::materialx::graph_eval::{Eval, Point, assert_standard, perlin};
use crate::node_graph::{FlatLink, FlatNode};
use crate::shader_eval::ShadingPoint;
use crate::shader_func::Func;

/// Cycles computes these in f32, the evaluator in f64.
const CLOSE: f64 = 2e-3;

fn word(s: &str) -> FlatValue {
    FlatValue::Text(s.into())
}
fn num(v: f64) -> FlatValue {
    FlatValue::Float(v)
}

fn node(cycles: &'static str, name: &str, values: Vec<(&str, FlatValue)>) -> FlatNode {
    FlatNode {
        cycles,
        name: name.into(),
        values: values
            .into_iter()
            .map(|(s, v)| (s.to_string(), v))
            .collect(),
    }
}
fn link(from: usize, fs: &str, to: usize, ts: &str) -> FlatLink {
    FlatLink {
        from,
        from_socket: fs.into(),
        to,
        to_socket: ts.into(),
    }
}

const PRINCIPLED: usize = 1;
/// The object position, a colour ramping with it and its parts.
const PLACE: usize = 2;
const PARTS: usize = 3;
const FIRST: usize = 4;

/// A graph whose node `FIRST` (then `rest`) feeds Base Color from
/// `socket`, with varying leaves: the position's vector on `PLACE`
/// "Object" and its components on `PARTS` "X", "Y", "Z".
fn graph(nodes: Vec<FlatNode>, links: Vec<FlatLink>, socket: &str) -> FlatGraph {
    let mut all = vec![
        node("output", "Material Output", vec![]),
        node("principled_bsdf", "Principled", vec![]),
        node("texture_coordinate", "Place", vec![]),
        node("separate_xyz", "Parts", vec![]),
    ];
    all.extend(nodes);
    let mut wires = vec![
        link(PRINCIPLED, "BSDF", 0, "Surface"),
        link(PLACE, "Object", PARTS, "Vector"),
        link(FIRST, socket, PRINCIPLED, "Base Color"),
    ];
    wires.extend(links);
    FlatGraph {
        nodes: all,
        links: wires,
    }
}

fn points() -> Vec<Point> {
    [
        [0.31, 0.77, 0.12],
        [-0.42, 0.23, 0.58],
        [1.63, -0.85, 0.94],
        [0.05, 0.5, -1.27],
        [2.2, 1.9, 0.4],
    ]
    .into_iter()
    .map(|p| Point {
        position: p,
        normal: [0., 0., 1.],
        view: [0.6, 0., -0.8],
        uv: [p[0] * 0.7, p[1] + 0.2],
    })
    .collect()
}

/// The converted Base Color of `flat` against what the viewport draws
/// (`graph_view`, the renderer's sums).
fn check(flat: &FlatGraph, socket: &str, what: &str) -> Vec<String> {
    let (doc, notes) = document(flat, "Test");
    assert_standard(&doc);
    let e = graph_view::output_expr(flat, FIRST, socket, true, &GraphSpace::default())
        .unwrap_or_else(|| panic!("{what}: the viewport can't draw it"));
    for at in points() {
        let want = e.eval_at(
            &ShadingPoint {
                position: at.position,
                uv: at.uv,
                normal: at.normal,
            },
            &|_, _| [0.; 4],
        );
        let got = Eval { doc: &doc, at }.surface("base_color");
        for k in 0..3 {
            let (g, w) = (got[k], want[k]);
            assert!(
                (g - w).abs() <= CLOSE * w.abs().max(1.),
                "{what} at {:?}: {got:?}, not {want:?}",
                at.position
            );
        }
    }
    notes
}

#[test]
fn mx_noise_is_cycles_noise() {
    use crate::cycles_noise::snoise;
    for i in 0..400 {
        let p = [0.37, -0.61, 0.93].map(|k| (f64::from(i) - 200.) * k + 0.11);
        let f = p.map(|c| c as f32);
        let ours = f64::from(snoise(3, [f[0], f[1], f[2], 0.]));
        assert!((perlin(&p) - ours).abs() < CLOSE, "{p:?}");
        let ours = f64::from(snoise(2, [f[0], f[1], 0., 0.]));
        assert!((perlin(&p[..2]) - ours).abs() < CLOSE, "{p:?}");
    }
}

#[test]
fn math_nodes_match() {
    for op in [
        "add",
        "subtract",
        "multiply",
        "divide",
        "multiply_add",
        "power",
        "logarithm",
        "sqrt",
        "inversesqrt",
        "absolute",
        "exponent",
        "minimum",
        "maximum",
        "less_than",
        "greater_than",
        "sign",
        "compare",
        "smoothmin",
        "smoothmax",
        "round",
        "floor",
        "ceil",
        "trunc",
        "fraction",
        "modulo",
        "floored_modulo",
        "wrap",
        "snap",
        "pingpong",
        "sine",
        "cosine",
        "tangent",
        "arcsine",
        "arccosine",
        "arctangent",
        "arctan2",
        "sinh",
        "cosh",
        "tanh",
        "radians",
        "degrees",
    ] {
        for (b, clamp) in [(Some(3.), false), (Some(0.), false), (None, true)] {
            let mut values = vec![
                ("Type", word(op)),
                ("Value3", num(0.4)),
                ("Use Clamp", FlatValue::Bool(clamp)),
            ];
            let mut links = vec![link(PARTS, "X", FIRST, "Value1")];
            match b {
                Some(b) => values.push(("Value2", num(b))),
                None => links.push(link(PARTS, "Y", FIRST, "Value2")),
            }
            let g = graph(vec![node("math", "Math", values)], links, "Value");
            let notes = check(&g, "Value", &format!("{op} by {b:?}"));
            assert!(notes.is_empty(), "{op}: {notes:?}");
        }
    }
}

#[test]
fn vector_math_nodes_match() {
    for op in [
        "add",
        "subtract",
        "multiply",
        "divide",
        "cross_product",
        "project",
        "reflect",
        "refract",
        "faceforward",
        "multiply_add",
        "dot_product",
        "distance",
        "length",
        "scale",
        "normalize",
        "snap",
        "round",
        "floor",
        "ceil",
        "modulo",
        "wrap",
        "fraction",
        "absolute",
        "power",
        "sign",
        "minimum",
        "maximum",
        "sine",
        "cosine",
        "tangent",
    ] {
        let values = vec![
            ("Type", word(op)),
            ("Vector2", FlatValue::Vec3([0.3, -0.7, 0.9])),
            ("Vector3", FlatValue::Vec3([0.5, 0.1, 0.2])),
            ("Scale", num(0.8)),
        ];
        let links = vec![link(PLACE, "Object", FIRST, "Vector1")];
        let socket = match op {
            "dot_product" | "distance" | "length" => "Value",
            _ => "Vector",
        };
        let g = graph(vec![node("vector_math", "VM", values)], links, socket);
        check(&g, socket, op);
    }
}

#[test]
fn map_range_and_mapping_match() {
    for (kind, ends) in ["linear", "stepped", "smoothstep", "smootherstep"]
        .into_iter()
        .flat_map(|k| [(k, [-0.5, 1.5]), (k, [1.2, 0.1])])
    {
        for clamp in [false, true] {
            let values = vec![
                ("Type", word(kind)),
                ("From Min", num(ends[0])),
                ("From Max", num(ends[1])),
                ("To Min", num(0.9)),
                ("To Max", num(-0.4)),
                ("Clamp", FlatValue::Bool(clamp)),
            ];
            let links = vec![link(PARTS, "X", FIRST, "Value")];
            let g = graph(vec![node("map_range", "MR", values)], links, "Result");
            check(&g, "Result", &format!("map range {kind} {ends:?} {clamp}"));
        }
    }
    for kind in ["point", "texture", "vector", "normal"] {
        let values = vec![
            ("Type", word(kind)),
            ("Location", FlatValue::Vec3([0.2, -0.3, 0.5])),
            ("Rotation", FlatValue::Vec3([0.4, -0.9, 1.3])),
            ("Scale", FlatValue::Vec3([1.5, 0.7, -2.])),
        ];
        let links = vec![link(PLACE, "Object", FIRST, "Vector")];
        let g = graph(vec![node("mapping", "Map", values)], links, "Vector");
        check(&g, "Vector", &format!("mapping {kind}"));
    }
}

/// Two colours in 0..1 that vary with the position, feeding `a` and `b`
/// of node `FIRST`.
fn colours(a: &str, b: &str) -> (Vec<FlatNode>, Vec<FlatLink>) {
    let wave = |name: &str, k: f64| {
        node(
            "vector_math",
            name,
            vec![
                ("Type", word("fraction")),
                ("Vector1", FlatValue::Vec3([k; 3])),
            ],
        )
    };
    let nodes = vec![
        wave("CA", 0.),
        wave("CB", 0.),
        node(
            "vector_math",
            "Twice",
            vec![
                ("Type", word("multiply")),
                ("Vector2", FlatValue::Vec3([1.7, 2.3, -1.9])),
            ],
        ),
    ];
    let links = vec![
        link(PLACE, "Object", FIRST + 1, "Vector1"),
        link(PLACE, "Object", FIRST + 3, "Vector1"),
        link(FIRST + 3, "Vector", FIRST + 2, "Vector1"),
        link(FIRST + 1, "Vector", FIRST, a),
        link(FIRST + 2, "Vector", FIRST, b),
    ];
    (nodes, links)
}

#[test]
fn colour_mixes_match() {
    for mode in [
        "mix",
        "add",
        "multiply",
        "subtract",
        "screen",
        "divide",
        "difference",
        "darken",
        "lighten",
        "overlay",
        "dodge",
        "burn",
        "soft_light",
        "hue",
        "saturation",
        "value",
        "color",
        "linear_light",
        "exclusion",
    ] {
        for (cycles, fac, names, out) in [
            ("mix", "Fac", ["Color1", "Color2"], "Color"),
            ("mix_color", "Factor", ["A", "B"], "Result"),
        ] {
            let (more, links) = colours(names[0], names[1]);
            let mut nodes = vec![node(
                cycles,
                "Mix",
                vec![("Type", word(mode)), (fac, num(0.65))],
            )];
            nodes.extend(more);
            check(&graph(nodes, links, out), out, &format!("{cycles} {mode}"));
        }
    }
}

#[test]
fn colour_nodes_match() {
    let one = |n: FlatNode, socket: &str| {
        let (more, links) = colours("Color", "Unused");
        let mut nodes = vec![n];
        nodes.extend(more);
        check(&graph(nodes, links, socket), socket, socket)
    };
    one(
        node(
            "hsv",
            "HSV",
            vec![
                ("Hue", num(0.8)),
                ("Saturation", num(1.4)),
                ("Value", num(0.7)),
                ("Fac", num(0.6)),
            ],
        ),
        "Color",
    );
    one(node("gamma", "Gamma", vec![("Gamma", num(2.2))]), "Color");
    one(node("invert", "Invert", vec![("Fac", num(0.7))]), "Color");
    for mode in ["rgb", "hsv", "hsl"] {
        for socket in ["Red", "Green", "Blue"] {
            one(
                node("separate_color", "Sep", vec![("Type", word(mode))]),
                socket,
            );
        }
        let links = ["Red", "Green", "Blue"]
            .iter()
            .zip(["X", "Y", "Z"])
            .map(|(to, from)| link(PARTS, from, FIRST, to))
            .collect();
        let n = node("combine_color", "Com", vec![("Type", word(mode))]);
        check(&graph(vec![n], links, "Color"), "Color", mode);
    }
}

#[test]
fn a_ramp_matches_its_table() {
    let table: Vec<[f64; 4]> = (0..256)
        .map(|i| {
            let x = f64::from(i) / 255.;
            let step = if x < 0.4 {
                x / 0.4
            } else {
                1. - (x - 0.4) / 0.6
            };
            [step, x * x, 0.25, 1. - 0.5 * x]
        })
        .collect();
    for smooth in [true, false] {
        for socket in ["Color", "Alpha"] {
            let table = if smooth {
                table.clone()
            } else {
                // Constant interpolation: three plain steps.
                (0..256)
                    .map(|i| [[0.1, 0.2, 0.3, 1.], [0.9, 0.5, 0.1, 0.5]][usize::from(i > 99)])
                    .collect()
            };
            let n = node(
                "rgb_ramp",
                "Ramp",
                vec![
                    ("Ramp", FlatValue::Ramp(table.clone())),
                    ("Interpolate", FlatValue::Bool(smooth)),
                ],
            );
            let g = graph(vec![n], vec![link(PARTS, "X", FIRST, "Fac")], socket);
            let (doc, _) = document(&g, "Test");
            assert_standard(&doc);
            for at in points() {
                let x = at.position[0].clamp(0., 1.) * 255.;
                let i = x as usize;
                let (a, b) = (table[i], table[(i + 1).min(255)]);
                let t = if smooth { x - i as f64 } else { 0. };
                let want: [f64; 4] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                let got = Eval { doc: &doc, at }.surface("base_color");
                for (k, g) in got.iter().enumerate() {
                    let w = if socket == "Alpha" { want[3] } else { want[k] };
                    assert!((g - w).abs() < 0.004, "{socket} {smooth}: {got:?} {want:?}");
                }
            }
        }
    }
}

fn textured(cycles: &'static str, values: Vec<(&str, FlatValue)>, socket: &str) -> FlatGraph {
    graph(
        vec![node(cycles, "Tex", values)],
        vec![link(PLACE, "Object", FIRST, "Vector")],
        socket,
    )
}

#[test]
fn noise_matches() {
    for kind in [
        "fBM",
        "multifractal",
        "hybrid_multifractal",
        "ridged_multifractal",
        "hetero_terrain",
    ] {
        for (dims, detail, distortion, normalize, socket) in [
            (3, 2., 0., true, "Fac"),
            (3, 0., 0., true, "Fac"),
            (3, 3.4, 0.8, false, "Color"),
            (2, 2.5, 0.5, true, "Color"),
        ] {
            let g = textured(
                "noise_texture",
                vec![
                    ("Type", word(kind)),
                    ("Dimensions", FlatValue::Int(dims)),
                    ("Scale", num(3.)),
                    ("Detail", num(detail)),
                    ("Roughness", num(0.6)),
                    ("Lacunarity", num(2.1)),
                    ("Offset", num(0.7)),
                    ("Gain", num(1.2)),
                    ("Distortion", num(distortion)),
                    ("Normalize", FlatValue::Bool(normalize)),
                ],
                socket,
            );
            let notes = check(&g, socket, &format!("{kind} {dims}D {detail} {distortion}"));
            assert!(notes.is_empty(), "{notes:?}");
        }
    }
}

#[test]
fn wave_gradient_and_checker_match() {
    for (kind, profile, direction) in [
        ("bands", "sine", "x"),
        ("bands", "saw", "diagonal"),
        ("bands", "tri", "z"),
        ("rings", "sine", "y"),
        ("rings", "saw", "spherical"),
    ] {
        for distortion in [0., 1.5] {
            let g = textured(
                "wave_texture",
                vec![
                    ("Type", word(kind)),
                    ("Profile", word(profile)),
                    ("Bands Direction", word(direction)),
                    ("Rings Direction", word(direction)),
                    ("Scale", num(0.8)),
                    ("Distortion", num(distortion)),
                    ("Detail", num(1.5)),
                    ("Detail Scale", num(1.2)),
                    ("Phase Offset", num(0.4)),
                ],
                "Fac",
            );
            check(&g, "Fac", &format!("wave {kind} {profile} {distortion}"));
        }
    }
    for kind in [
        "linear",
        "quadratic",
        "easing",
        "diagonal",
        "radial",
        "quadratic_sphere",
        "spherical",
    ] {
        check(
            &textured("gradient_texture", vec![("Type", word(kind))], "Fac"),
            "Fac",
            kind,
        );
    }
    let values = vec![
        ("Color1", FlatValue::Vec3([0.9, 0.2, 0.1])),
        ("Color2", FlatValue::Vec3([0.1, 0.3, 0.8])),
        ("Scale", num(3.)),
    ];
    for socket in ["Color", "Fac"] {
        check(
            &textured("checker_texture", values.clone(), socket),
            socket,
            "checker",
        );
    }
}

#[test]
fn facing_nodes_match() {
    // The angle the test points are seen at.
    let incidence = 0.8f64.acos().to_degrees();
    for (cycles, socket, setting, func) in [
        ("fresnel", "Fac", ("IOR", 1.6), Func::Fresnel),
        (
            "layer_weight",
            "Fresnel",
            ("Blend", 0.3),
            Func::LayerWeight { facing: false },
        ),
        (
            "layer_weight",
            "Facing",
            ("Blend", 0.3),
            Func::LayerWeight { facing: true },
        ),
        (
            "layer_weight",
            "Facing",
            ("Blend", 0.8),
            Func::LayerWeight { facing: true },
        ),
    ] {
        let n = node(cycles, "F", vec![(setting.0, num(setting.1))]);
        let (doc, _) = document(&graph(vec![n], vec![], socket), "Test");
        assert_standard(&doc);
        let want = func.eval(&[[setting.1; 3], [incidence; 3]])[0];
        let at = points()[0];
        let got = Eval { doc: &doc, at }.surface("base_color")[0];
        assert!(
            (got - want).abs() < 1e-5,
            "{cycles} {socket}: {got}, not {want}"
        );
    }
}

/// Nodes that come out approximately: standard nodes, a note each.
#[test]
fn approximate_nodes_are_standard_and_noted() {
    let color = |c: &'static str, values: Vec<(&str, FlatValue)>, s: &str| textured(c, values, s);
    let mut cases = vec![
        color("white_noise_texture", vec![], "Color"),
        color("brick_texture", vec![], "Color"),
        color(
            "noise_texture",
            vec![("Dimensions", FlatValue::Int(4))],
            "Fac",
        ),
        color(
            "noise_texture",
            vec![("Dimensions", FlatValue::Int(1))],
            "Fac",
        ),
        color("rgb_curves", vec![], "Color"),
        color("attribute", vec![], "Fac"),
    ];
    for feature in [
        "f1",
        "f2",
        "smooth_f1",
        "distance_to_edge",
        "n_sphere_radius",
    ] {
        for metric in ["euclidean", "manhattan", "chebychev", "minkowski"] {
            for socket in ["Distance", "Color", "Position", "W", "Radius"] {
                for dims in 1..=4 {
                    let values = vec![
                        ("Feature", word(feature)),
                        ("Distance Metric", word(metric)),
                        ("Dimensions", FlatValue::Int(dims)),
                        ("Detail", num(1.5)),
                        ("Normalize", FlatValue::Bool(true)),
                        ("Randomness", num(0.8)),
                    ];
                    cases.push(color("voronoi_texture", values, socket));
                }
            }
        }
    }
    for g in &cases {
        let (doc, notes) = document(g, "Test");
        assert_standard(&doc);
        assert!(notes.iter().any(|n| n.contains("Tex")), "{notes:?}");
    }
}

/// The surface of a graph whose Material Output reads node 1.
fn shaded(nodes: Vec<FlatNode>, links: Vec<FlatLink>) -> (Document, Vec<String>) {
    let mut all = vec![node("output", "Material Output", vec![])];
    all.extend(nodes);
    let mut wires = vec![link(1, "BSDF", 0, "Surface")];
    wires.extend(links);
    let (doc, notes) = document(
        &FlatGraph {
            nodes: all,
            links: wires,
        },
        "Test",
    );
    assert_standard(&doc);
    (doc, notes)
}

fn colour(c: [f64; 3]) -> (&'static str, FlatValue) {
    ("Color", FlatValue::Vec3(c))
}

fn read(doc: &Document, name: &str) -> Vec<f64> {
    let at = points()[0];
    Eval { doc, at }.surface(name)
}
fn close(doc: &Document, name: &str, want: &[f64]) {
    let got = read(doc, name);
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6),
        "{name}: {got:?}, not {want:?}"
    );
}

#[test]
fn a_mix_of_glass_and_diffuse_mixes_their_inputs() {
    let sides = || {
        vec![
            node(
                "glass_bsdf",
                "Glass",
                vec![
                    colour([0.9, 1., 0.8]),
                    ("Roughness", num(0.2)),
                    ("IOR", num(1.4)),
                ],
            ),
            node("diffuse_bsdf", "Diffuse", vec![colour([0.6, 0.2, 0.1])]),
        ]
    };
    let sockets = vec![
        link(2, "BSDF", 1, "Closure1"),
        link(3, "BSDF", 1, "Closure2"),
    ];
    let mut nodes = vec![node("mix_closure", "Mix", vec![("Fac", num(0.25))])];
    nodes.extend(sides());
    let (doc, notes) = shaded(nodes, sockets.clone());
    assert!(notes.iter().any(|n| n.contains("approximate")), "{notes:?}");
    close(&doc, "transmission_weight", &[0.75]);
    // Only one side has each of these, so it keeps them whole.
    close(&doc, "base_color", &[0.6, 0.2, 0.1]);
    close(&doc, "transmission_color", &[0.9, 1., 0.8]);
    close(&doc, "specular_roughness", &[0.2]);
    close(&doc, "specular_weight", &[0.75]);

    // The same with a factor from a node.
    let mut nodes = vec![node("mix_closure", "Mix", vec![])];
    nodes.extend(sides());
    nodes.push(node("value", "Value", vec![]));
    nodes.push(node("texture_coordinate", "Place", vec![]));
    nodes.push(node("separate_xyz", "Parts", vec![]));
    let mut links = sockets;
    links.push(link(5, "Object", 6, "Vector"));
    links.push(link(6, "X", 1, "Fac"));
    let (doc, _) = shaded(nodes, links);
    let x = points()[0].position[0];
    close(&doc, "transmission_weight", &[1. - x]);
    close(&doc, "specular_weight", &[1. - x]);
}

#[test]
fn single_shaders_and_sums_become_one_openpbr() {
    let (doc, notes) = shaded(
        vec![node("transparent_bsdf", "T", vec![colour([0.25; 3])])],
        vec![],
    );
    close(&doc, "geometry_opacity", &[0.75]);
    assert!(notes.is_empty(), "{notes:?}");
    let (doc, _) = shaded(
        vec![node("transparent_bsdf", "T", vec![colour([0.2, 0.5, 0.9])])],
        vec![],
    );
    close(&doc, "transmission_color", &[0.2, 0.5, 0.9]);
    // A cut-out: the surface keeps its look and is let through in part.
    let (doc, notes) = shaded(
        vec![
            node("mix_closure", "Mix", vec![("Fac", num(0.3))]),
            node("diffuse_bsdf", "D", vec![colour([0.6, 0.2, 0.1])]),
            node("transparent_bsdf", "T", vec![colour([1.; 3])]),
        ],
        vec![
            link(2, "BSDF", 1, "Closure1"),
            link(3, "BSDF", 1, "Closure2"),
        ],
    );
    close(&doc, "geometry_opacity", &[0.7]);
    close(&doc, "base_color", &[0.6, 0.2, 0.1]);
    assert!(notes.is_empty(), "{notes:?}");
    // Light added to a surface.
    let (doc, notes) = shaded(
        vec![
            node("add_closure", "Add", vec![]),
            node("diffuse_bsdf", "D", vec![colour([0.6, 0.2, 0.1])]),
            node(
                "emission",
                "E",
                vec![colour([1., 0.5, 0.]), ("Strength", num(4.))],
            ),
        ],
        vec![
            link(2, "BSDF", 1, "Closure1"),
            link(3, "Emission", 1, "Closure2"),
        ],
    );
    close(&doc, "base_color", &[0.6, 0.2, 0.1]);
    close(&doc, "emission_color", &[4., 2., 0.]);
    close(&doc, "emission_luminance", &[1.]);
    assert!(notes.is_empty(), "{notes:?}");
    for cycles in [
        "refraction_bsdf",
        "glossy_bsdf",
        "translucent_bsdf",
        "subsurface_scattering",
        "sheen_bsdf",
        "metallic_bsdf",
        "hair_bsdf",
    ] {
        shaded(
            vec![node(cycles, "S", vec![colour([0.6, 0.2, 0.1])])],
            vec![],
        );
    }
}

#[test]
fn a_driver_feeds_its_input() {
    let flat = FlatGraph {
        nodes: vec![
            node("output", "Material Output", vec![]),
            node(
                "principled_bsdf",
                "P",
                vec![
                    ("Base Color", FlatValue::Driven(0)),
                    ("Roughness", FlatValue::Driven(1)),
                ],
            ),
        ],
        links: vec![link(1, "BSDF", 0, "Surface")],
    };
    let drivers = [
        Port {
            ty: "color3".into(),
            nodename: Some("mask".into()),
            ..Port::default()
        },
        Port {
            ty: "color3".into(),
            value: Some("1, 0, 0".into()),
            ..Port::default()
        },
    ];
    let s = surface(
        &flat,
        Options {
            prefix: "g_",
            drivers: &drivers,
            ..Options::default()
        },
    );
    let get = |n: &str| s.inputs.iter().find(|p| p.name == n).unwrap();
    assert_eq!(get("base_color").nodename.as_deref(), Some("mask"));
    // A colour read as a number is its luminance.
    assert_eq!(get("specular_roughness").value.as_deref(), Some("0.2126"));
}

#[test]
fn bump_and_normal_maps_are_standard_nodes() {
    let nodes = |space: &str| {
        vec![
            node("principled_bsdf", "P", vec![]),
            node(
                "bump",
                "Bump",
                vec![
                    ("Strength", num(0.5)),
                    ("Distance", num(0.2)),
                    ("Invert", FlatValue::Bool(true)),
                ],
            ),
            node("noise_texture", "Noise", vec![]),
            node(
                "normal_map",
                "Normal Map",
                vec![("Space", word(space)), ("Convention", word("directx"))],
            ),
            node("noise_texture", "Other", vec![]),
        ]
    };
    for space in [
        "tangent",
        "object",
        "world",
        "blender_object",
        "blender_world",
    ] {
        let (doc, _) = shaded(
            nodes(space),
            vec![
                link(2, "Normal", 1, "Normal"),
                link(3, "Fac", 2, "Height"),
                link(4, "Normal", 2, "Normal"),
                link(5, "Color", 4, "Color"),
            ],
        );
        let bump = doc.all("bump").next().expect("a bump node");
        // Strength × Distance, inverted, with the Sobel filter's 16.
        assert_eq!(bump.input("scale").unwrap().value.as_deref(), Some("-1.6"));
        assert!(bump.input("normal").unwrap().nodename.is_some());
    }
}
