//! Standard MaterialX for the shader tree's nodes whose sums depend on
//! their settings: procedural patterns and their per-cell randoms,
//! gradient ramps and view inputs. A nodegraph can't choose nodes by a
//! setting, so each use gets a definition of its own
//! (`operandi_pattern_1`), its settings written in as numbers.
//!
//! The sums are `meshops/procedural.rs`'s and `shader_eval.rs`'s,
//! rearranged to read `in` seldom: OpenUSD walks everything below a node
//! again for each wire that leads to it. A setting only decides which
//! nodes are written, never a node that compares it.
//!
//! What has no standard form (a distance to the camera, or Gabor Noise,
//! occlusion and stitch holes that weren't baked to pictures, see
//! `baked.rs`) becomes one flat value and a note naming it, so one such
//! layer doesn't cost the material its other layers.
//!
//! MaterialX's `noise3d` is Cycles' Perlin noise, so Noise and Wood give
//! the picture a render gives. Its cell noises place their cells by
//! another hash than Cycles: the same kind of cells, elsewhere.
use super::doc::{self, Element, Port};
use super::tree_library::{self, G, S, f};
use crate::Result;
use crate::procedural::{
    CellularType, CheckerType, DotsType, GridType, MAX_OCTAVES, MAX_SOURCES, NoiseSettings,
    NoiseType, POISSON_RANDOMNESS, Pattern, YARNS, poisson_scale, ripple_source,
};
use std::f64::consts::{PI, SQRT_2, TAU};

/// How far a ramp's straight pieces may stray from its table, as a part of
/// the table's range: half a step of an 8-bit colour.
const RAMP_TOLERANCE: f64 = 1. / 512.;
/// The most straight pieces a ramp is written with; a wigglier one is
/// drawn coarser.
const RAMP_PIECES: usize = 32;
/// Points a side a pattern's average is taken over.
const AVERAGE_POINTS: u32 = 48;
/// How far apart those points are, in the pattern's own units: off its
/// whole and half numbers.
const AVERAGE_STEP: f64 = 0.137;
/// Where Flow Noise reads its second noise, away from the first.
const FLOW_OFFSET: [f64; 3] = [37.3, 11.9, 53.1];
/// How far apart the three randoms of a cell are read.
const RANDOM_OFFSET: f64 = 64.;

/// The definitions made for one document's nodes, and what they can't show.
#[derive(Default)]
pub(super) struct PerUse {
    /// The definitions, as MaterialX elements.
    pub definitions: String,
    /// What was drawn another way, each once.
    pub notes: Vec<String>,
    /// The settings that have a definition already, and its category.
    made: Vec<(String, String)>,
}

/// How a node is written.
enum Form {
    /// As this graph, reading `in`.
    Graph(G, S),
    /// As one value everywhere.
    Flat([f64; 3]),
}

impl PerUse {
    /// Node `el`, one `tree_library` has no implementation of, as a node
    /// with one.
    pub fn element(&mut self, el: &Element) -> Result<Element> {
        // Uses with equal settings share a definition.
        let settings = Element {
            name: String::new(),
            attrs: Default::default(),
            inputs: el
                .inputs
                .iter()
                .filter(|p| p.name != "in")
                .cloned()
                .collect(),
            ..el.clone()
        };
        let key = format!("{settings:?}");
        let mut out = el.clone();
        out.inputs.retain(|p| p.name == "in");
        if let Some((_, category)) = self.made.iter().find(|(k, _)| *k == key) {
            out.category.clone_from(category);
            return Ok(out);
        }
        match self.form(el)? {
            Form::Graph(g, s) => {
                let category = format!("{}_{}", el.category, self.made.len() + 1);
                self.definitions
                    .push_str(&tree_library::one_use(&category, g, s));
                out.category.clone_from(&category);
                self.made.push((key, category));
            }
            Form::Flat(v) => {
                out.category = "constant".into();
                out.inputs = vec![Port {
                    name: "value".into(),
                    ty: "color3".into(),
                    value: Some(v.map(|x| x.to_string()).join(", ")),
                    ..Port::default()
                }];
            }
        }
        Ok(out)
    }

    fn note(&mut self, text: &str) {
        if !self.notes.iter().any(|n| n == text) {
            self.notes.push(text.into());
        }
    }

    fn form(&mut self, el: &Element) -> Result<Form> {
        let mut g = G::default();
        let out = match el.category.as_str() {
            "operandi_pattern" => {
                let (pattern, axis) = lookup(el)?;
                if matches!(pattern, Pattern::Gabor { .. }) {
                    self.note("Gabor Noise (drawn as its average)");
                    return Ok(Form::Flat([average(&pattern, axis); 3]));
                }
                self.pattern_notes(&pattern);
                let t = pattern_value(&mut g, &pattern, axis);
                g.grey(t)
            }
            "operandi_cell_random" => {
                let (pattern, axis) = lookup(el)?;
                match cell_random(&mut g, &pattern, axis) {
                    Some(out) => {
                        self.note("which cells get which variation (other cells than in a render)");
                        out
                    }
                    None => return Ok(Form::Flat([0.5; 3])),
                }
            }
            "operandi_ramp" => {
                let stops = numbers(el, "stops")?;
                let stops: Vec<[f64; 4]> = stops.as_chunks::<4>().0.to_vec();
                let range = [number(el, "lo")?, number(el, "hi")?];
                match ramp(&mut g, &stops, range, text(el, "alpha")? == "true") {
                    Ok(out) => out,
                    Err(flat) => return Ok(Form::Flat(flat)),
                }
            }
            "operandi_geometry" => {
                let (value, what) = match text(el, "kind")? {
                    "incidence" => return Ok(facing(g, Facing::Degrees)),
                    "back_facing" => return Ok(facing(g, Facing::Back)),
                    "slope" => {
                        let n = g.normal();
                        let up = g.ext(n, "vector3", 1);
                        let a = degrees(&mut g, up);
                        let out = g.grey(a);
                        return Ok(Form::Graph(g, out));
                    }
                    "camera_distance" => (0., "Camera Distance (read as 0)"),
                    "screen_x" | "screen_y" => (0.5, "Screen X and Y (read at the middle)"),
                    "screen_r" => (0., "Screen R (read at the middle)"),
                    _ => (0.5, "Particle variation (every copy the same)"),
                };
                self.note(what);
                return Ok(Form::Flat([value; 3]));
            }
            "operandi_occlusion" => {
                self.note("Occlusion (drawn as fully open)");
                return Ok(Form::Flat([1.; 3]));
            }
            "operandi_dots" => {
                self.note("Stitch Holes");
                return Ok(Form::Flat([0.; 3]));
            }
            // The general projections, which only out-of-range numbers in
            // a damaged file reach.
            other => {
                let kind = other.trim_start_matches("operandi_").replace('_', " ");
                self.note(&format!("a {kind} step with settings out of range"));
                return Ok(Form::Flat([0.; 3]));
            }
        };
        Ok(Form::Graph(g, out))
    }

    fn pattern_notes(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Noise(n) if n.flow => {
                self.note("Flow Noise's exact shapes (it flows the same way)");
            }
            Pattern::Cellular { .. } => {
                self.note("where Cellular's cells lie (other places than in a render)");
            }
            Pattern::Poisson { .. } => {
                self.note("where Poisson Cells' cells lie (other places than in a render)");
            }
            _ => {}
        }
    }
}

fn text<'a>(el: &'a Element, input: &str) -> Result<&'a str> {
    el.input(input)
        .and_then(|p| p.value.as_deref())
        .ok_or_else(|| format!("{} has no {input}", el.category))
}

fn numbers(el: &Element, input: &str) -> Result<Vec<f64>> {
    doc::numbers(text(el, input)?).ok_or_else(|| format!("{}: bad {input}", el.category))
}

fn number(el: &Element, input: &str) -> Result<f64> {
    let v = numbers(el, input)?;
    v.first()
        .copied()
        .ok_or_else(|| format!("{}: no {input}", el.category))
}

/// A pattern node's pattern and projection axis.
fn lookup(el: &Element) -> Result<(Pattern, u8)> {
    let pattern =
        serde_json::from_str(text(el, "pattern")?).map_err(|e| format!("{}: {e}", el.category))?;
    let axis = number(el, "axis")?;
    Ok((pattern, axis.clamp(0., 2.) as u8))
}

/// The mean of a pattern over a piece of its plane.
fn average(pattern: &Pattern, axis: u8) -> f64 {
    let at = |k: u32| f64::from(k) * AVERAGE_STEP;
    let sum: f64 = (0..AVERAGE_POINTS * AVERAGE_POINTS)
        .map(|k| (at(k % AVERAGE_POINTS), at(k / AVERAGE_POINTS)))
        .map(|(u, v)| {
            // The point `in_plane` reads as (u, v).
            let p = match axis {
                0 => [0., v, -u],
                1 => [u, 0., -v],
                _ => [u, v, 0.],
            };
            pattern.value(axis, p)
        })
        .sum();
    sum / f64::from(AVERAGE_POINTS * AVERAGE_POINTS)
}

/// The node sums these graphs share. "One read" ones read their input
/// once.
impl G {
    /// `in` as a vector.
    fn point(&mut self) -> S {
        self.convert(S::I("in"), "color3", "vector3")
    }
    fn vector(&mut self, category: &str, a: S, b: S) -> S {
        self.node(
            category,
            "vector3",
            &[("in1", "vector3", a), ("in2", "vector3", b)],
        )
    }
    fn times(&mut self, p: S, k: f64) -> S {
        if k == 1. {
            return p;
        }
        self.node(
            "multiply",
            "vector3",
            &[("in1", "vector3", p), ("in2", "float", f(k))],
        )
    }
    /// Component `k` of `in`.
    fn axis(&mut self, k: usize) -> S {
        self.ext(S::I("in"), "color3", k)
    }
    /// One coordinate of the plane across `axis` (`in_plane`), times
    /// `scale` plus `offset`.
    fn plane(&mut self, axis: u8, k: usize, scale: f64, offset: f64) -> S {
        let (from, sign) = match (axis, k) {
            (0, 0) => (2, -1.),
            (1, 1) => (2, -1.),
            _ => (k, 1.),
        };
        let c = self.axis(from);
        self.line(c, sign * scale, offset)
    }
    /// `x` × `scale` + `offset`.
    fn line(&mut self, x: S, scale: f64, offset: f64) -> S {
        let x = if scale == 1. {
            x
        } else {
            self.mul(x, f(scale))
        };
        if offset == 0. {
            x
        } else {
            self.add(x, f(offset))
        }
    }
    fn modulo(&mut self, x: S, by: f64) -> S {
        self.op("modulo", x, f(by))
    }
    /// How far `x` is from the middle of its unit, signed (one read).
    fn off_middle(&mut self, x: S) -> S {
        let m = self.modulo(x, 1.);
        self.sub(m, f(0.5))
    }
    fn length2(&mut self, x: S, y: S) -> S {
        let v = self.node(
            "combine2",
            "vector2",
            &[("in1", "float", x), ("in2", "float", y)],
        );
        self.node("magnitude", "float", &[("in", "vector2", v)])
    }
    fn length3(&mut self, v: S) -> S {
        self.node("magnitude", "float", &[("in", "vector3", v)])
    }
    /// `procedural::smoothstep` (one read).
    fn smooth(&mut self, e0: f64, e1: f64, x: S) -> S {
        if e1 <= e0 {
            return self.cond("ifgreater", "float", x, f(e0), f(1.), f(0.));
        }
        self.node(
            "smoothstep",
            "float",
            &[
                ("in", "float", x),
                ("low", "float", f(e0)),
                ("high", "float", f(e1)),
            ],
        )
    }
    /// 1 − `line_cover` (one read).
    fn uncover(&mut self, dist: S, half: f64, transition: f64) -> S {
        self.smooth(half - transition * 0.5, half + transition * 0.5, dist)
    }
    /// One octave of signed noise at `p`, times `amplitude`.
    fn noise(&mut self, p: S, amplitude: f64) -> S {
        self.node(
            "noise3d",
            "float",
            &[
                ("amplitude", "float", f(amplitude)),
                ("position", "vector3", p),
            ],
        )
    }
    /// The sum of the terms, 0 for none.
    fn sum(&mut self, terms: Vec<S>) -> S {
        terms
            .into_iter()
            .reduce(|a, b| self.add(a, b))
            .unwrap_or_else(|| f(0.))
    }
}

fn pattern_value(g: &mut G, pattern: &Pattern, axis: u8) -> S {
    match pattern {
        Pattern::Checker {
            kind, transition, ..
        } => checker(g, *kind, *transition, axis),
        Pattern::Grid {
            kind,
            line_width,
            transition,
            ..
        } => grid(g, *kind, [*line_width, *transition], axis),
        Pattern::Dots {
            kind,
            dot_width,
            transition,
            ..
        } => {
            let r = dot_distance(g, *kind, axis);
            g.uncover(r, dot_width * 0.5, *transition)
        }
        Pattern::Noise(n) => noise(g, n),
        Pattern::Cellular { .. } | Pattern::Poisson { .. } => cells(g, pattern, axis),
        Pattern::Wood { .. } => wood(g, pattern, axis),
        Pattern::Ripples {
            sources,
            wavelength,
            phase,
        } => ripples(g, *sources, *wavelength, *phase),
        Pattern::Weave {
            yarn_width,
            roundness,
            measured,
        } => {
            let shade = if *measured { yarns } else { weave };
            shade(g, *yarn_width, *roundness, axis)
        }
        Pattern::Gabor { .. } => unreachable!("Gabor Noise has no standard form"),
    }
}

/// `procedural::soft_parity` of coordinate `x` (twice the coordinate).
fn parity(g: &mut G, p: S, width: f64) -> S {
    // How deep inside its square the point is: above 0 in even ones, below
    // in odd ones, ½ in the middle.
    let m = g.line(p, 1., 0.5);
    let m = g.modulo(m, 2.);
    let m = g.sub(m, f(1.));
    let m = g.unary("absval", m);
    let depth = g.sub(f(0.5), m);
    let half = width * 0.5;
    if half <= 0. {
        return g.cond("ifgreater", "float", depth, f(0.), f(1.), f(-1.));
    }
    // sign · smoothstep(0, half, |depth|) = c·|c|·(3 − 2|c|).
    let c = g.mul(depth, f(1. / half));
    let c = g.clamp(c, -1., 1.);
    let a = g.unary("absval", c.clone());
    let k = g.line(a.clone(), -2., 3.);
    let k = g.mul(a, k);
    g.mul(c, k)
}

fn checker(g: &mut G, kind: CheckerType, width: f64, axis: u8) -> S {
    let sides: Vec<S> = match kind {
        CheckerType::Square => (0..2).map(|k| g.plane(axis, k, 2., 0.)).collect(),
        CheckerType::Cube => (0..3)
            .map(|k| {
                let c = g.axis(k);
                g.mul(c, f(2.))
            })
            .collect(),
    };
    let s = sides
        .into_iter()
        .map(|p| parity(g, p, width))
        .collect::<Vec<_>>()
        .into_iter()
        .reduce(|a, b| g.mul(a, b))
        .expect("two sides or three");
    g.line(s, 0.5, 0.5)
}

/// 1 on the filler, 0 on the lines: the least of each line's, as `Pattern`
/// takes the most covered.
fn grid(g: &mut G, kind: GridType, [width, transition]: [f64; 2], axis: u8) -> S {
    let half = width * 0.5;
    // `line_dist` of a coordinate.
    let clear = |g: &mut G, x: S, scale: f64| {
        let m = g.off_middle(x);
        let d = g.unary("absval", m);
        let d = g.line(d, scale, 0.);
        g.uncover(d, half, transition)
    };
    let lines: Vec<S> = match kind {
        GridType::Line | GridType::Square | GridType::Triangle => {
            let sides = if kind == GridType::Line { 1 } else { 2 };
            let mut lines: Vec<S> = (0..sides)
                .map(|k| {
                    let x = g.plane(axis, k, 1., 0.);
                    clear(g, x, 1.)
                })
                .collect();
            if kind == GridType::Triangle {
                let d = diagonal(g, axis);
                lines.push(clear(g, d, 1. / SQRT_2));
            }
            lines
        }
        GridType::Hexagon => {
            let [a, b] = hex_depths(g, axis);
            let d = g.op("max", a, b);
            return g.uncover(d, half, transition);
        }
        GridType::Cube => (0..3)
            .map(|k| {
                let x = g.axis(k);
                clear(g, x, 1.)
            })
            .collect(),
    };
    lines
        .into_iter()
        .reduce(|a, b| g.op("min", a, b))
        .expect("a grid has lines")
}

/// u − v + ½.
fn diagonal(g: &mut G, axis: u8) -> S {
    let u = g.plane(axis, 0, 1., 0.5);
    let v = g.plane(axis, 1, 1., 0.);
    g.sub(u, v)
}

/// How deep inside the nearest hexagon of each of the two lattices of
/// centres the point is; only the one it lies in is above 0, so the most
/// is `hex_edge_dist`.
fn hex_depths(g: &mut G, axis: u8) -> [S; 2] {
    let tall = 3f64.sqrt();
    [0., 0.5].map(|shift| {
        let x = g.plane(axis, 0, 1., -shift);
        let x = g.off_middle(x);
        let x = g.unary("absval", x);
        let y = g.plane(axis, 1, 1., -shift * tall);
        let y = g.modulo(y, tall);
        let y = g.sub(y, f(tall * 0.5));
        let y = g.unary("absval", y);
        let slant_x = g.mul(x.clone(), f(0.5));
        let slant_y = g.mul(y, f(tall * 0.5));
        let slant = g.add(slant_x, slant_y);
        let out = g.op("max", x, slant);
        g.sub(f(0.5), out)
    })
}

/// The row of a hexagonal dot (its v) and how far along the row it is,
/// counted from half a cell before a dot.
fn hex_row(g: &mut G, axis: u8) -> [S; 2] {
    let v = g.plane(axis, 1, 1., 0.5);
    let row = g.unary("floor", v.clone());
    let odd = g.modulo(row, 2.);
    let shift = g.mul(odd, f(0.5));
    let u = g.plane(axis, 0, 1., 0.5);
    let u = g.sub(u, shift);
    [u, v]
}

/// How far the point is from the nearest dot's centre.
fn dot_distance(g: &mut G, kind: DotsType, axis: u8) -> S {
    let [u, v] = match kind {
        DotsType::Square => [0, 1].map(|k| g.plane(axis, k, 1., 0.5)),
        DotsType::Hexagon => hex_row(g, axis),
        DotsType::Cube => {
            let p = g.point();
            let half = || S::V("0.5, 0.5, 0.5".into());
            let p = g.vector("add", p, half());
            let p = g.vector("modulo", p, S::V("1, 1, 1".into()));
            let p = g.vector("subtract", p, half());
            return g.length3(p);
        }
    };
    let (x, y) = (g.off_middle(u), g.off_middle(v));
    g.length2(x, y)
}

/// The octaves of a fractal pattern: each one's frequency and amplitude.
fn octaves(count: u32, frequency_ratio: f64, amplitude_ratio: f64) -> Vec<(f64, f64)> {
    let count = count.clamp(1, MAX_OCTAVES);
    std::iter::successors(Some((1., 1.)), |(frequency, amplitude)| {
        Some((frequency * frequency_ratio, amplitude * amplitude_ratio))
    })
    .take(count as usize)
    .collect()
}

/// `(first + k · rest) / total`, the finer octaves held back by the first
/// one's level `t0` under Smooth Tops.
fn fold_octaves(
    g: &mut G,
    terms: Vec<S>,
    smooth_tops: f64,
    total: f64,
    t0: impl Fn(&mut G, S) -> S,
) -> S {
    let mut terms = terms.into_iter();
    let first = terms.next().expect("at least one octave");
    let rest: Vec<S> = terms.collect();
    let sum = if rest.is_empty() {
        first
    } else {
        let mut rest = g.sum(rest);
        if smooth_tops != 0. {
            let t = t0(g, first.clone());
            let t = g.clamp(t, 0., 1.);
            let k = g.line(t, -smooth_tops, 1.);
            rest = g.mul(rest, k);
        }
        g.add(first, rest)
    };
    g.line(sum, 1. / total.max(1e-12), 0.)
}

/// `noise_value`, with the render's noise.
fn noise(g: &mut G, n: &NoiseSettings) -> S {
    let turbulent = n.kind == NoiseType::Turbulence;
    let count = match n.kind {
        NoiseType::Simple => 1,
        _ => n.frequencies,
    };
    let octaves = octaves(count, n.frequency_ratio, n.amplitude_ratio);
    // Flow turns one noise into another and back over a phase of 1, as the
    // viewport turns its noise's gradients round.
    let phase = if n.flow {
        n.flow_phase.rem_euclid(1.)
    } else {
        0.
    };
    let (sin, cos) = (phase * TAU).sin_cos();
    let mut terms = Vec::new();
    for (frequency, amplitude) in &octaves {
        // |a·x| is a·|x|: amplitudes aren't below 0.
        let p = g.point();
        let p = g.times(p, *frequency);
        let s = if phase == 0. {
            g.noise(p, *amplitude)
        } else {
            let one = g.noise(p, amplitude * cos);
            let q = g.point();
            let q = g.times(q, *frequency);
            let q = g.vector("add", q, vector(FLOW_OFFSET));
            let two = g.noise(q, amplitude * sin);
            g.add(one, two)
        };
        terms.push(if turbulent { g.unary("absval", s) } else { s });
    }
    let total = octaves.iter().map(|(_, a)| a).sum();
    let sum = fold_octaves(g, terms, n.smooth_tops, total, |g, first| {
        if turbulent {
            g.mul(first, f(2.))
        } else {
            g.line(first, 0.5, 0.5)
        }
    });
    if turbulent {
        let t = g.mul(sum, f(2.));
        g.clamp(t, 0., 1.)
    } else {
        g.line(sum, 0.5, 0.5)
    }
}

fn vector(v: [f64; 3]) -> S {
    S::V(v.map(|x| x.to_string()).join(", "))
}

/// Where a cell noise reads its cells: the node and its place input.
fn cell_noise(
    g: &mut G,
    flat: Option<u8>,
    scale: f64,
) -> (&'static str, (&'static str, &'static str, S)) {
    match flat {
        Some(axis) => {
            let [u, v] = [0, 1].map(|k| g.plane(axis, k, scale, 0.));
            let at = g.node(
                "combine2",
                "vector2",
                &[("in1", "float", u), ("in2", "float", v)],
            );
            ("worleynoise2d", ("texcoord", "vector2", at))
        }
        None => {
            let p = g.point();
            let p = g.times(p, scale);
            ("worleynoise3d", ("position", "vector3", p))
        }
    }
}

/// Cellular and Poisson Cells: how far the point is from a cell's middle
/// (Round) or its edge (Angular), per octave.
fn cells(g: &mut G, pattern: &Pattern, axis: u8) -> S {
    let (kind, width, transition, octaves, smooth_tops, flat, scale, jitter, profile) =
        match pattern {
            Pattern::Cellular {
                kind,
                cell_width,
                transition,
                frequencies,
                frequency_ratio,
                amplitude_ratio,
                smooth_tops,
                ..
            } => (
                *kind,
                *cell_width,
                *transition,
                octaves(*frequencies, *frequency_ratio, *amplitude_ratio),
                *smooth_tops,
                None,
                1.,
                1.,
                false,
            ),
            Pattern::Poisson {
                kind,
                cell_width,
                transition,
                density,
                level,
                solid,
                frequencies,
                frequency_ratio,
                amplitude_ratio,
                profile_gradient,
                ..
            } => (
                *kind,
                cell_width * density,
                *transition,
                octaves(*frequencies, *frequency_ratio, *amplitude_ratio),
                0.,
                (!solid).then_some(axis),
                poisson_scale(*level),
                POISSON_RANDOMNESS,
                *profile_gradient,
            ),
            _ => unreachable!("only the two cell patterns"),
        };
    let total = octaves.iter().map(|(_, a)| a).sum();
    let mut terms = Vec::new();
    for (frequency, amplitude) in octaves {
        let (node, at) = cell_noise(g, flat, scale * frequency);
        let jitter = ("jitter", "float", f(jitter));
        let d = match kind {
            // 1 − clamp(2 (F2 − F1)), the two distances in one read.
            CellularType::Angular => {
                let near = g.node(node, "vector2", &[at, jitter]);
                let apart = g.node(
                    "dotproduct",
                    "float",
                    &[
                        ("in1", "vector2", near),
                        ("in2", "vector2", S::V("-2, 2".into())),
                    ],
                );
                let apart = g.clamp(apart, 0., 1.);
                g.sub(f(1.), apart)
            }
            CellularType::Round => {
                let near = g.node(node, "float", &[at, jitter]);
                g.mul(near, f(2.))
            }
        };
        let t = if profile {
            g.smooth(0., width.max(1e-6), d)
        } else {
            // The cell's width is the line's half width here.
            g.uncover(d, width, transition)
        };
        terms.push(g.line(t, amplitude, 0.));
    }
    fold_octaves(g, terms, smooth_tops, total, |_, first| first)
}

fn wood(g: &mut G, pattern: &Pattern, axis: u8) -> S {
    let Pattern::Wood {
        ring_scale,
        waviness,
        wave_scale,
        graininess,
        grain_scale,
    } = pattern
    else {
        unreachable!("only Wood")
    };
    let noise_at = |g: &mut G, scale: f64, amplitude: f64| {
        let p = g.point();
        let p = g.times(p, 1. / scale.max(1e-6));
        g.noise(p, amplitude)
    };
    let [u, v] = [0, 1].map(|k| g.plane(axis, k, 1., 0.));
    let mut r = g.length2(u, v);
    if *waviness != 0. {
        let wave = noise_at(g, *wave_scale, waviness * ring_scale);
        r = g.add(r, wave);
    }
    let turn = g.mul(r, f(TAU / ring_scale.max(1e-6)));
    let ring = g.unary("cos", turn);
    // (½ + ½ ring)(1 − grain) + (½ + ½ noise) grain.
    let grain = graininess * 0.5;
    let ring = g.line(ring, 0.5 * (1. - grain), 0.5);
    if grain == 0. {
        return ring;
    }
    let fine = noise_at(g, *grain_scale, 0.5 * grain);
    g.add(ring, fine)
}

fn ripples(g: &mut G, sources: u32, wavelength: f64, phase: f64) -> S {
    let n = sources.clamp(1, MAX_SOURCES);
    let waves = (0..n)
        .map(|i| {
            let p = g.point();
            let away = g.vector("subtract", p, vector(ripple_source(i)));
            let d = g.length3(away);
            let a = g.line(d, TAU / wavelength.max(1e-6), TAU * phase);
            g.unary("cos", a)
        })
        .collect();
    let sum = g.sum(waves);
    g.line(sum, -0.5 / f64::from(n), 0.5)
}

/// 1 − `weave_shade`.
fn weave(g: &mut G, width: f64, roundness: f64, axis: u8) -> S {
    let half = (width * 0.5).max(1e-6);
    // The yarn lying across coordinate `k`: whether it covers the point,
    // and its shading there (0 where it doesn't).
    let yarn = |g: &mut G, k: usize| {
        let x = g.plane(axis, k, 2., 0.);
        let x = g.off_middle(x);
        let x = g.unary("absval", x);
        let x = g.mul(x, f(1. / half));
        let on = g.cond("ifgreatereq", "float", x.clone(), f(1.), f(0.), f(1.));
        let sq = g.op("power", x, f(2.));
        let rest = g.sub(f(1.), sq);
        let rest = g.op("max", rest, f(0.));
        let tube = g.unary("sqrt", rest);
        let shade = g.line(tube, roundness, 1. - roundness);
        (on.clone(), g.mul(on, shade))
    };
    // The horizontal yarn runs along u, so v says where it is.
    let (on_h, h) = yarn(g, 1);
    let (on_v, v) = yarn(g, 0);
    // The one on top, and the other where that one has a gap.
    let over = |g: &mut G, top: S, on_top: S, under: S| {
        let gap = g.sub(f(1.), on_top);
        let through = g.mul(under, gap);
        g.add(top, through)
    };
    let h_over = over(g, h.clone(), on_h, v.clone());
    let v_over = over(g, v, on_v, h);
    let [cu, cv] = [0, 1].map(|k| {
        let x = g.plane(axis, k, 2., 0.);
        g.unary("floor", x)
    });
    let sum = g.add(cu, cv);
    let odd = g.modulo(sum, 2.);
    let shade = g.cond("ifgreater", "float", odd, f(0.5), v_over, h_over);
    g.sub(f(1.), shade)
}

/// 1 − `yarn_height`.
fn yarns(g: &mut G, width: f64, roundness: f64, axis: u8) -> S {
    let half = (width * 0.5).max(1e-6);
    let round = roundness.max(1e-6);
    // The yarns side by side along coordinate `k`: `over` is 1 where even
    // ones lie on top.
    let yarn = |g: &mut G, k: usize, over: f64| {
        let across = g.plane(axis, k, YARNS, 0.);
        let cell = g.unary("floor", across.clone());
        let t = g.off_middle(across);
        let t = g.unary("absval", t);
        let t = g.mul(t, f(1. / half));
        let on = g.cond("ifgreatereq", "float", t.clone(), f(1.), f(0.), f(1.));
        let odd = g.modulo(cell, 2.);
        let side = g.line(odd, -2. * over, over);
        let along = g.plane(axis, 1 - k, YARNS * PI, 0.);
        let swing = g.unary("sin", along);
        let wave = g.mul(side, swing);
        // The part of the yarn that rounds off toward its edge.
        let s = g.line(t, 1. / round, (roundness - 1.) / round);
        let s = g.op("max", s, f(0.));
        let sq = g.op("power", s, f(2.));
        let rest = g.sub(f(1.), sq);
        let rest = g.op("max", rest, f(0.));
        let tube = g.unary("sqrt", rest);
        let drop = roundness * width;
        let body = g.line(tube, drop, 0.75 - drop);
        let wave = g.mul(wave, f(0.25));
        let height = g.add(body, wave);
        g.mul(on, height)
    };
    let upright = yarn(g, 0, 1.);
    let flat = yarn(g, 1, -1.);
    let top = g.op("max", upright, flat);
    let top = g.op("max", top, f(0.));
    g.sub(f(1.), top)
}

/// `Pattern::cell_random`: three randoms for the cell the point is in;
/// `None` for a pattern without cells. `cellnoise3d` takes the whole part
/// of where it reads, so the cell is given by a point inside it.
fn cell_random(g: &mut G, pattern: &Pattern, axis: u8) -> Option<S> {
    let flat = |g: &mut G, scale: f64, offset: f64| {
        let [u, v] = [0, 1].map(|k| g.plane(axis, k, scale, offset));
        g.combine3("vector3", [u, v, f(0.5)])
    };
    let solid = |g: &mut G, scale: f64, offset: f64| {
        let p = g.point();
        let p = g.times(p, scale);
        g.vector("add", p, vector([offset; 3]))
    };
    let worley = match pattern {
        Pattern::Cellular { .. } => Some((None, 1., 1.)),
        Pattern::Poisson { level, solid, .. } => Some((
            (!solid).then_some(axis),
            poisson_scale(*level),
            POISSON_RANDOMNESS,
        )),
        _ => None,
    };
    if let Some((flat, scale, jitter)) = worley {
        let (node, at) = cell_noise(g, flat, scale);
        let cell = S::V("1".into());
        let r = g.node(
            node,
            "vector3",
            &[
                at,
                ("jitter", "float", f(jitter)),
                ("style", "integer", cell),
            ],
        );
        return Some(g.convert(r, "vector3", "color3"));
    }
    let at = match pattern {
        Pattern::Checker { kind, .. } => match kind {
            CheckerType::Square => flat(g, 2., 0.),
            CheckerType::Cube => solid(g, 2., 0.),
        },
        Pattern::Grid { kind, .. } => match kind {
            GridType::Line => {
                let u = g.plane(axis, 0, 1., 0.5);
                g.combine3("vector3", [u, f(0.5), f(0.5)])
            }
            GridType::Square => flat(g, 1., 0.5),
            GridType::Triangle => {
                let [u, v] = [0, 1].map(|k| g.plane(axis, k, 1., 0.5));
                let d = diagonal(g, axis);
                let d = g.modulo(d, 1.);
                let half = g.mul(d, f(2.));
                g.combine3("vector3", [u, v, half])
            }
            GridType::Hexagon => hex_cell(g, axis),
            GridType::Cube => solid(g, 1., 0.5),
        },
        Pattern::Dots { kind, .. } => match kind {
            DotsType::Square => flat(g, 1., 0.5),
            DotsType::Hexagon => {
                let [u, v] = hex_row(g, axis);
                g.combine3("vector3", [u, v, f(0.5)])
            }
            DotsType::Cube => solid(g, 1., 0.5),
        },
        _ => return None,
    };
    let randoms = [0., 1., 2.].map(|k| {
        let p = if k == 0. {
            at.clone()
        } else {
            g.vector("add", at.clone(), vector([k * RANDOM_OFFSET; 3]))
        };
        g.node("cellnoise3d", "float", &[("position", "vector3", p)])
    });
    Some(g.combine3("color3", randoms))
}

/// A point inside the lattice cell of the hexagon the point is in, the two
/// lattices apart along z.
fn hex_cell(g: &mut G, axis: u8) -> S {
    let tall = 3f64.sqrt();
    let [near, far] = [(0., 0.5), (0.5, 1.5)].map(|(shift, z)| {
        let u = g.plane(axis, 0, 1., -shift);
        let v = g.plane(axis, 1, 1. / tall, -shift);
        g.combine3("vector3", [u, v, f(z)])
    });
    let [a, b] = hex_depths(g, axis);
    g.cond("ifgreater", "vector3", a, b, near, far)
}

/// The angle whose cosine is `c`, in degrees.
fn degrees(g: &mut G, c: S) -> S {
    let c = g.clamp(c, -1., 1.);
    let a = g.unary("acos", c);
    g.mul(a, f(180. / std::f64::consts::PI))
}

enum Facing {
    /// The angle between the surface and the viewer.
    Degrees,
    /// 1 on the side facing away.
    Back,
}

fn facing(mut g: G, what: Facing) -> Form {
    // From the viewer to the point, so it runs against a normal that faces
    // the viewer.
    let view = g.node(
        "viewdirection",
        "vector3",
        &[("space", "string", S::V("world".into()))],
    );
    let normal = g.normal();
    let c = g.node(
        "dotproduct",
        "float",
        &[("in1", "vector3", view), ("in2", "vector3", normal)],
    );
    let v = match what {
        // Cycles' normal always faces the viewer.
        Facing::Degrees => {
            let c = g.unary("absval", c);
            degrees(&mut g, c)
        }
        Facing::Back => g.cond("ifgreater", "float", c, f(0.), f(1.), f(0.)),
    };
    let out = g.grey(v);
    Form::Graph(g, out)
}

/// `ramp_at` as straight pieces: the first colour, plus each piece's
/// change times how far through it the input is. Four pieces are worked
/// out at once, so a grey ramp of n pieces reads its input n/4 times.
/// The error is the one value of a ramp that doesn't change.
fn ramp(
    g: &mut G,
    stops: &[[f64; 4]],
    [lo, hi]: [f64; 2],
    alpha: bool,
) -> std::result::Result<S, [f64; 3]> {
    let Some(first) = stops.first() else {
        return Err([0.; 3]);
    };
    let pick = |s: &[f64; 4]| if alpha { [s[3]; 3] } else { [s[0], s[1], s[2]] };
    let table: Vec<[f64; 3]> = stops.iter().map(pick).collect();
    let kept = pieces(&table);
    if hi <= lo || kept.len() < 2 {
        return Err(pick(first));
    }
    let last = (table.len() - 1) as f64;
    // Each piece: the input's scale and offset, and the change.
    let steps: Vec<(f64, f64, [f64; 3])> = kept
        .windows(2)
        .map(|w| {
            let at = |k: usize| lo + (hi - lo) * k as f64 / last;
            let (from, to) = (at(w[0]), at(w[1]));
            let scale = 1. / (to - from);
            let change = [0, 1, 2].map(|c| table[w[1]][c] - table[w[0]][c]);
            (scale, -from * scale, change)
        })
        .filter(|(_, _, change)| change.iter().any(|c| *c != 0.))
        .collect();
    if steps.is_empty() {
        return Err(table[0]);
    }
    let four = |v: Vec<f64>| {
        let mut v: Vec<String> = v.iter().map(f64::to_string).collect();
        v.resize(4, "0".into());
        S::V(v.join(", "))
    };
    let through: Vec<(S, &[_])> = steps
        .chunks(4)
        .map(|chunk| {
            let x = g.axis(0);
            let x = g.convert(x, "float", "vector4");
            let pair = |g: &mut G, category: &str, a: S, b: S| {
                g.node(
                    category,
                    "vector4",
                    &[("in1", "vector4", a), ("in2", "vector4", b)],
                )
            };
            let x = pair(g, "multiply", x, four(chunk.iter().map(|s| s.0).collect()));
            let x = pair(g, "add", x, four(chunk.iter().map(|s| s.1).collect()));
            let x = g.node(
                "clamp",
                "vector4",
                &[
                    ("in", "vector4", x),
                    ("low", "vector4", four(vec![0.; 4])),
                    ("high", "vector4", four(vec![1.; 4])),
                ],
            );
            (x, chunk)
        })
        .collect();
    let channel = |g: &mut G, c: usize| {
        let mut terms: Vec<S> = Vec::new();
        for (x, chunk) in &through {
            if chunk.iter().all(|s| s.2[c] == 0.) {
                continue;
            }
            terms.push(g.node(
                "dotproduct",
                "float",
                &[
                    ("in1", "vector4", x.clone()),
                    (
                        "in2",
                        "vector4",
                        four(chunk.iter().map(|s| s.2[c]).collect()),
                    ),
                ],
            ));
        }
        if terms.is_empty() {
            return f(table[0][c]);
        }
        let sum = g.sum(terms);
        g.line(sum, 1., table[0][c])
    };
    let grey = table.iter().all(|c| c[0] == c[1] && c[1] == c[2]);
    Ok(if grey {
        let v = channel(g, 0);
        g.grey(v)
    } else {
        let c = [0, 1, 2].map(|c| channel(g, c));
        g.combine3("color3", c)
    })
}

/// The entries of a ramp's table that straight lines between keep within
/// [`RAMP_TOLERANCE`] of it, or as near as [`RAMP_PIECES`] of them get.
fn pieces(table: &[[f64; 3]]) -> Vec<usize> {
    let all = || table.iter().flatten().copied();
    let range = all().fold(f64::MIN, f64::max) - all().fold(f64::MAX, f64::min);
    let mut tolerance = range * RAMP_TOLERANCE;
    loop {
        let kept = pieces_within(table, tolerance);
        if kept.len() <= RAMP_PIECES + 1 || tolerance <= 0. {
            return kept;
        }
        tolerance *= 1.5;
    }
}

/// The fewest entries a greedy walk needs, each piece as long as it can be.
fn pieces_within(table: &[[f64; 3]], tolerance: f64) -> Vec<usize> {
    let fits = |a: usize, b: usize| {
        (a + 1..b).all(|i| {
            let w = (i - a) as f64 / (b - a) as f64;
            (0..3).all(|c| {
                let line = table[a][c] + (table[b][c] - table[a][c]) * w;
                (line - table[i][c]).abs() <= tolerance
            })
        })
    };
    let mut kept = vec![0];
    let mut from = 0;
    while from + 1 < table.len() {
        let mut to = from + 1;
        while to + 1 < table.len() && fits(from, to + 1) {
            to += 1;
        }
        kept.push(to);
        from = to;
    }
    kept
}

#[cfg(test)]
#[path = "tree_patterns_tests.rs"]
mod tests;
