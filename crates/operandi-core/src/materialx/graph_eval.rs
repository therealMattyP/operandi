//! A small MaterialX evaluator for the tests of converted graphs
//! (`from_cycles`, `tree_graph_layer`), written from the MaterialX
//! specification. The noises and `rotate3d` follow MaterialX 1.39.4's own
//! shader code (genglsl/lib/mx_noise.glsl, mx_rotate_vector3.glsl,
//! Apache-2.0), so that Cycles' sums are checked against what a MaterialX
//! renderer runs, not against themselves.
use super::doc::{Document, Element, Port};
use super::stdlib;

/// Where a graph is evaluated. Object and world space are the same.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub position: [f64; 3],
    pub normal: [f64; 3],
    /// From the viewer to the surface.
    pub view: [f64; 3],
    pub uv: [f64; 2],
}

fn numbers(v: &str) -> Vec<f64> {
    match v {
        "true" => vec![1.],
        "false" => vec![0.],
        _ => super::doc::numbers(v).unwrap_or_else(|| panic!("no numbers in '{v}'")),
    }
}

/// Checks that every node of `elements` is a standard one used as its
/// nodedef says, reading nodes of the type it wants.
pub fn assert_standard(d: &Document) {
    for el in &d.elements {
        if matches!(
            el.category.as_str(),
            "open_pbr_surface" | "surfacematerial" | "nodedef" | "nodegraph"
        ) || el.category.starts_with("operandi_")
        {
            continue;
        }
        assert!(
            stdlib::standard_nodedef(el).is_some(),
            "not a standard node as used: {el:#?}"
        );
        for p in &el.inputs {
            assert_wire(d, el, p);
        }
    }
    for s in d.all("open_pbr_surface") {
        let defaults = stdlib::defaults("open_pbr_surface");
        for p in &s.inputs {
            assert_eq!(defaults[&p.name].ty, p.ty, "{}", p.name);
            assert_wire(d, s, p);
        }
    }
    let mut names: Vec<&str> = d.elements.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    let all = names.len();
    names.dedup();
    assert_eq!(names.len(), all, "names are used once");
}

fn assert_wire(d: &Document, el: &Element, p: &Port) {
    let Some(n) = &p.nodename else {
        assert!(p.value.is_some(), "{}.{} has nothing", el.name, p.name);
        return;
    };
    let from = d
        .element(n)
        .unwrap_or_else(|| panic!("{} reads missing {n}", el.name));
    assert_eq!(from.ty, p.ty, "{}.{} reads {n}", el.name, p.name);
}

/// `mx_hash_int` of two to four numbers (`mx_bjmix` takes in the fourth).
fn hash_words(cell: &[i32]) -> u32 {
    let [x, y, z, w] = cell else {
        return hash(cell);
    };
    let start = 0xdeadbeef_u32.wrapping_add(4 << 2).wrapping_add(13);
    let [mut a, mut b, mut c] = [x, y, z].map(|k| start.wrapping_add(*k as u32));
    for (first, second, third) in [(4, 6, 8), (16, 19, 4)] {
        a = a.wrapping_sub(c) ^ c.rotate_left(first);
        c = c.wrapping_add(b);
        b = b.wrapping_sub(a) ^ a.rotate_left(second);
        a = a.wrapping_add(c);
        c = c.wrapping_sub(b) ^ b.rotate_left(third);
        b = b.wrapping_add(a);
    }
    finish(a.wrapping_add(*w as u32), b, c)
}

fn hash(cell: &[i32]) -> u32 {
    let start = 0xdeadbeef_u32
        .wrapping_add((cell.len() as u32) << 2)
        .wrapping_add(13);
    let at = |i: usize| start.wrapping_add(cell.get(i).map_or(0, |c| *c as u32));
    finish(at(0), at(1), at(2))
}

/// `mx_bjfinal`.
fn finish(mut a: u32, mut b: u32, mut c: u32) -> u32 {
    c = (c ^ b).wrapping_sub(b.rotate_left(14));
    a = (a ^ c).wrapping_sub(c.rotate_left(11));
    b = (b ^ a).wrapping_sub(a.rotate_left(25));
    c = (c ^ b).wrapping_sub(b.rotate_left(16));
    a = (a ^ c).wrapping_sub(c.rotate_left(4));
    b = (b ^ a).wrapping_sub(a.rotate_left(14));
    (c ^ b).wrapping_sub(b.rotate_left(24))
}

fn sign_if(v: f64, on: u32) -> f64 {
    if on != 0 { -v } else { v }
}
fn gradient2(h: u32, x: f64, y: f64) -> f64 {
    let h = h & 7;
    let (u, v) = if h < 4 { (x, y) } else { (y, x) };
    sign_if(u, h & 1) + sign_if(2. * v, h & 2)
}
fn gradient3(h: u32, x: f64, y: f64, z: f64) -> f64 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    sign_if(u, h & 1) + sign_if(v, h & 2)
}
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6. - 15.) + 10.)
}

/// `mx_perlin_noise_float` of two or three dimensions.
pub fn perlin(p: &[f64]) -> f64 {
    let mut sum = 0.;
    for corner in 0..1usize << p.len() {
        let mut weight = 1.;
        let (mut cell, mut d) = (Vec::new(), Vec::new());
        for (k, x) in p.iter().enumerate() {
            let bit = (corner >> k & 1) as f64;
            let f = x - x.floor();
            weight *= if bit == 1. { fade(f) } else { 1. - fade(f) };
            cell.push((x.floor() + bit) as i32);
            d.push(f - bit);
        }
        let h = hash(&cell);
        sum += weight
            * match d[..] {
                [x, y] => gradient2(h, x, y),
                [x, y, z] => gradient3(h, x, y, z),
                _ => panic!("two or three dimensions"),
            };
    }
    sum * if p.len() == 2 { 0.6616 } else { 0.982 }
}

/// `mx_cell_noise_float`.
fn cell_noise(p: &[f64]) -> f64 {
    let cell: Vec<i32> = p.iter().map(|x| x.floor() as i32).collect();
    f64::from(hash(&cell)) / f64::from(u32::MAX)
}

/// `mx_cell_noise_vec3`.
fn cell_noise3(p: &[f64]) -> [f64; 3] {
    let mut cell: Vec<i32> = p.iter().map(|x| x.floor() as i32).collect();
    cell.push(0);
    [0, 1, 2].map(|k| {
        *cell.last_mut().unwrap() = k;
        f64::from(hash_words(&cell)) / f64::from(u32::MAX)
    })
}

/// `mx_worley_noise_vec2` and `_vec3`'s distances (`style` 0) and cell
/// values (1), of two or three dimensions.
fn worley(p: &[f64], jitter: f64, style: f64) -> [f64; 3] {
    let mut near = [f64::MAX; 3];
    let mut closest = Vec::new();
    for k in 0..3usize.pow(p.len() as u32) {
        let mut rest = k;
        let cell: Vec<f64> = p
            .iter()
            .map(|x| {
                let step = (rest % 3) as f64 - 1.;
                rest /= 3;
                x.floor() + step
            })
            .collect();
        let off = cell_noise3(&cell);
        let at: Vec<f64> = (0..p.len())
            .map(|i| cell[i] + (off[i] - 0.5) * jitter + 0.5)
            .collect();
        let d: f64 = at.iter().zip(p).map(|(a, b)| (a - b).powi(2)).sum();
        if d < near[0] {
            closest = at;
        }
        near = match near {
            [a, b, _] if d < a => [d, a, b],
            [a, b, _] if d < b => [a, d, b],
            [a, b, c] => [a, b, c.min(d)],
        };
    }
    if style == 1. {
        cell_noise3(&closest)
    } else {
        near.map(f64::sqrt)
    }
}

fn broadcast(a: &[f64], b: &[f64], f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    let at = |v: &[f64], i: usize| v[if v.len() == 1 { 0 } else { i }];
    (0..a.len().max(b.len()))
        .map(|i| f(at(a, i), at(b, i)))
        .collect()
}

pub struct Eval<'a> {
    pub doc: &'a Document,
    pub at: Point,
}

/// A node with the caller whose inputs its `interfacename`s read.
type Caller<'a> = Option<(&'a Element, &'a [Element])>;

impl<'a> Eval<'a> {
    /// OpenPBR input `name` of the document's surface, or its default.
    pub fn surface(&self, name: &str) -> Vec<f64> {
        let s = self.doc.all("open_pbr_surface").next().expect("a surface");
        self.input(s, name, &self.doc.elements, None)
    }

    fn input(
        &self,
        el: &'a Element,
        name: &str,
        nodes: &'a [Element],
        caller: Caller<'a>,
    ) -> Vec<f64> {
        let Some(p) = el.input(name) else {
            return self.unset(el, name);
        };
        if let Some(n) = &p.nodename {
            let from = nodes
                .iter()
                .find(|e| &e.name == n)
                .unwrap_or_else(|| panic!("no node {n}"));
            return self.element(from, nodes, caller);
        }
        if let Some(i) = &p.interfacename {
            let (el, outer) = caller.expect("an interface inside a nodegraph");
            return self.input(el, i, outer, None);
        }
        numbers(p.value.as_deref().unwrap_or_default())
    }

    /// What an input nobody sets reads.
    fn unset(&self, el: &Element, name: &str) -> Vec<f64> {
        let def = if el.category == "open_pbr_surface" {
            stdlib::defaults("open_pbr_surface").remove(name)
        } else {
            let own = self
                .doc
                .all("nodedef")
                .find(|d| d.attrs.get("node") == Some(&el.category));
            own.or_else(|| stdlib::standard_nodedef(el).and_then(stdlib::standard_def))
                .and_then(|d| d.input(name).cloned())
        };
        let p = def.unwrap_or_else(|| panic!("{} has no input {name}", el.category));
        match p.value.as_deref() {
            Some(v) => numbers(v),
            None if name.contains("normal") => self.at.normal.to_vec(),
            None if p.ty == "vector2" => self.at.uv.to_vec(),
            None => self.at.position.to_vec(),
        }
    }

    fn element(&self, el: &'a Element, nodes: &'a [Element], caller: Caller<'a>) -> Vec<f64> {
        let n = |k: &str| self.input(el, k, nodes, caller);
        let one = |k: &str| n(k)[0];
        // The rest (arithmetic, combine, compare, mix) as the converter
        // folds constants.
        let constant = |inputs: &[&str]| {
            let folded = Element {
                inputs: inputs
                    .iter()
                    .map(|k| Port {
                        name: (*k).into(),
                        ty: String::new(),
                        value: Some(
                            n(k).iter()
                                .map(|x| format!("{x}"))
                                .collect::<Vec<_>>()
                                .join(", "),
                        ),
                        ..Port::default()
                    })
                    .collect(),
                ..el.clone()
            };
            super::constants::element(&folded)
                .unwrap_or_else(|| panic!("the test evaluator can't do {folded:#?}"))
        };
        match el.category.as_str() {
            "position" => self.at.position.to_vec(),
            "normal" => self.at.normal.to_vec(),
            "viewdirection" => self.at.view.to_vec(),
            "texcoord" => self.at.uv.to_vec(),
            "constant" => n("value"),
            "convert" | "extract" | "combine3" | "mix" | "ifgreater" | "ifgreatereq"
            | "ifequal" | "dotproduct" => {
                let names: Vec<&str> = match el.category.as_str() {
                    "convert" => vec!["in"],
                    "extract" => vec!["in", "index"],
                    "combine3" => vec!["in1", "in2", "in3"],
                    "mix" => vec!["bg", "fg", "mix"],
                    "dotproduct" => vec!["in1", "in2"],
                    _ => vec!["value1", "value2", "in1", "in2"],
                };
                constant(&names)
            }
            "add" | "subtract" | "multiply" | "divide" | "min" | "max" | "power" | "modulo" => {
                constant(&["in1", "in2"])
            }
            "combine2" => vec![one("in1"), one("in2")],
            "combine4" => ["in1", "in2", "in3", "in4"].map(one).to_vec(),
            "invert" => broadcast(&n("amount"), &n("in"), |a, b| a - b),
            "clamp" => {
                let v = broadcast(&n("in"), &n("low"), f64::max);
                broadcast(&v, &n("high"), f64::min)
            }
            "atan2" => vec![one("iny").atan2(one("inx"))],
            "magnitude" => vec![n("in").iter().map(|x| x * x).sum::<f64>().sqrt()],
            "normalize" => {
                let v = n("in");
                let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                v.iter().map(|x| x / l).collect()
            }
            "crossproduct" => {
                let (a, b) = (n("in1"), n("in2"));
                (0..3)
                    .map(|k| {
                        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                        a[i] * b[j] - a[j] * b[i]
                    })
                    .collect()
            }
            "luminance" => {
                let l: f64 = n("in")
                    .iter()
                    .zip(n("lumacoeffs"))
                    .map(|(a, b)| a * b)
                    .sum();
                vec![l; 3]
            }
            "rgbtohsv" => {
                let c = n("in");
                crate::process_occlusion::rgb_to_hsv([c[0], c[1], c[2]]).to_vec()
            }
            "hsvtorgb" => {
                let c = n("in");
                crate::process_occlusion::hsv_to_rgb([c[0], c[1], c[2]]).to_vec()
            }
            "rotate3d" => self.rotate(&n("in"), one("amount"), &n("axis")),
            "noise2d" => vec![perlin(&n("texcoord")) * one("amplitude") + one("pivot")],
            "noise3d" => vec![perlin(&n("position")) * one("amplitude") + one("pivot")],
            "fractal3d" => {
                let (mut p, mut amp, mut sum) = (n("position"), 1., 0.);
                for _ in 0..one("octaves") as usize {
                    sum += amp * perlin(&p);
                    amp *= one("diminish");
                    let k = one("lacunarity");
                    p.iter_mut().for_each(|x| *x *= k);
                }
                vec![sum * one("amplitude")]
            }
            cat @ ("worleynoise2d" | "worleynoise3d") => {
                let at = n(if cat == "worleynoise2d" {
                    "texcoord"
                } else {
                    "position"
                });
                let size = match el.ty.as_str() {
                    "float" => 1,
                    "vector2" => 2,
                    _ => 3,
                };
                worley(&at, one("jitter"), one("style"))[..size].to_vec()
            }
            "smoothstep" => {
                let (low, high) = (one("low"), one("high"));
                n("in")
                    .iter()
                    .map(|x| crate::procedural::smoothstep(low, high, *x))
                    .collect()
            }
            "cellnoise2d" => vec![cell_noise(&n("texcoord"))],
            "cellnoise3d" => vec![cell_noise(&n("position"))],
            cat if cat.starts_with("operandi_") => {
                let def = self
                    .doc
                    .all("nodedef")
                    .find(|d| d.attrs.get("node").is_some_and(|n| n == cat))
                    .unwrap_or_else(|| panic!("no nodedef for {cat}"));
                let g = self
                    .doc
                    .all("nodegraph")
                    .find(|g| g.attrs.get("nodedef") == Some(&def.name))
                    .unwrap_or_else(|| panic!("no nodegraph for {cat}"));
                let out = g.outputs[0].nodename.as_deref().expect("a wired output");
                let out = g.child(out).expect("its node");
                self.element(out, &g.children, Some((el, nodes)))
            }
            _ => constant(&["in"]),
        }
    }

    /// `mx_rotate_vector3`: its matrix is the transpose of a turn by
    /// `amount` (GLSL's mat4 takes columns), so it turns the other way.
    fn rotate(&self, v: &[f64], amount: f64, axis: &[f64]) -> Vec<f64> {
        let (s, c) = amount.to_radians().sin_cos();
        let oc = 1. - c;
        let (x, y, z) = (axis[0], axis[1], axis[2]);
        let columns = [
            [oc * x * x + c, oc * x * y - z * s, oc * z * x + y * s],
            [oc * x * y + z * s, oc * y * y + c, oc * y * z - x * s],
            [oc * z * x - y * s, oc * y * z + x * s, oc * z * z + c],
        ];
        (0..3)
            .map(|row| (0..3).map(|k| columns[k][row] * v[k]).sum())
            .collect()
    }
}
