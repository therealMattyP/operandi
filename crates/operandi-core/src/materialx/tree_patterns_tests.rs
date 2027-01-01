use super::super::graph_eval::{Eval, Point, perlin};
use super::super::{network, stdlib, tree_standard};
use super::*;
use crate::Scene;
use crate::procedural::{Procedural, ProceduralKind, Variation};
use crate::shader_eval::{
    AoToward, Expr, GeometryInput, Input, PatternLookup, Principled, ramp_at,
};

/// A surface with `e` as its base colour.
fn coloured(e: Expr) -> Principled {
    Principled {
        kit: None,
        inputs: vec![(Input::BaseColor, e)],
        shader: Default::default(),
        bump: None,
        normal_map: None,
        displacement: None,
        coat_bump: 0.,
        see_through: None,
        rounded_edge: None,
        absorption: None,
        scatter: None,
        thin_walled: false,
        glass_principled: false,
        node: None,
        stack: None,
        values: Vec::new(),
    }
}

/// The world position, as a pattern's coordinates.
fn here() -> Expr {
    Expr::Locator(Box::new([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.]))
}

fn pattern(pattern: &Pattern, axis: u8) -> Expr {
    Expr::Pattern(Box::new(PatternLookup {
        pattern: pattern.clone(),
        axis,
        vector: here(),
    }))
}

struct Written {
    doc: doc::Document,
    text: String,
    notes: Vec<String>,
}

fn write(e: Expr) -> Written {
    let (text, notes) =
        tree_standard::document(&coloured(e), &Scene::default(), "Case").expect("written");
    let doc = doc::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    Written { doc, text, notes }
}

impl Written {
    fn colour(&self, at: Point) -> Vec<f64> {
        Eval { doc: &self.doc, at }.surface("base_color")
    }
}

fn point(position: [f64; 3]) -> Point {
    Point {
        position,
        normal: [0., 0., 1.],
        view: [0., 0., -1.],
        uv: [0.; 2],
    }
}

/// Points all over, both sides of 0, off the patterns' own edges.
fn places() -> Vec<[f64; 3]> {
    (0..200)
        .map(|k| {
            let k = f64::from(k);
            [
                (k * 0.7548776662).fract() * 6. - 3.013,
                (k * 0.5698402910).fract() * 6. - 2.987,
                (k * 0.3819660113).fract() * 6. - 3.021,
            ]
        })
        .collect()
}

/// `patterns` against `want`, on every axis.
fn compare(patterns: &[Pattern], want: impl Fn(&Pattern, u8, [f64; 3]) -> f64) {
    for p in patterns {
        for axis in 0..3 {
            let w = write(pattern(p, axis));
            for at in places() {
                let got = w.colour(point(at));
                let want = want(p, axis, at);
                assert!(
                    got.iter().all(|g| (g - want).abs() < 1e-9),
                    "{p:?} axis {axis} at {at:?}: {got:?}, not {want}"
                );
            }
        }
    }
}

fn started(kind: ProceduralKind) -> Pattern {
    Procedural::new(kind).pattern
}

fn plain_patterns() -> Vec<Pattern> {
    let variation = Variation::default;
    let mut out = Vec::new();
    for transition in [0., 0.1, 0.7] {
        for kind in CheckerType::ALL {
            out.push(Pattern::Checker {
                kind: *kind,
                transition,
                variation: variation(),
            });
        }
        for kind in GridType::ALL {
            out.push(Pattern::Grid {
                kind: *kind,
                line_width: 0.15,
                transition,
                variation: variation(),
            });
        }
        for kind in DotsType::ALL {
            out.push(Pattern::Dots {
                kind: *kind,
                dot_width: 0.7,
                transition,
                variation: variation(),
            });
        }
    }
    for (yarn_width, roundness) in [(0.6, 0.6), (0.9, 0.), (0.3, 1.), (0., 0.5)] {
        for measured in [false, true] {
            out.push(Pattern::Weave {
                yarn_width,
                roundness,
                measured,
            });
        }
    }
    out.push(started(ProceduralKind::Ripples));
    out.push(Pattern::Ripples {
        sources: 1,
        wavelength: 0.7,
        phase: 0.3,
    });
    out
}

#[test]
fn plain_patterns_are_the_same_sums() {
    compare(&plain_patterns(), Pattern::value);
}

fn noises() -> Vec<NoiseSettings> {
    let mut out = Vec::new();
    for kind in NoiseType::ALL {
        for smooth_tops in [0., 0.8] {
            out.push(NoiseSettings {
                kind: *kind,
                frequencies: 3,
                frequency_ratio: 2.3,
                amplitude_ratio: 0.6,
                smooth_tops,
                ..NoiseSettings::default()
            });
        }
    }
    out
}

/// Noise as the render makes it (operandi_cycles.cpp, `pattern`).
fn rendered_noise(n: &NoiseSettings, p: [f64; 3]) -> f64 {
    let turbulent = n.kind == NoiseType::Turbulence;
    let count = if n.kind == NoiseType::Simple {
        1
    } else {
        n.frequencies
    };
    let (mut amplitude, mut frequency, mut total) = (1., 1., 0.);
    let (mut first, mut rest) = (0., 0.);
    for i in 0..count {
        let s = perlin(&p.map(|c| c * frequency));
        let s = if turbulent { s.abs() } else { s };
        if i == 0 {
            first = s;
        } else {
            rest += amplitude * s;
        }
        total += amplitude;
        amplitude *= n.amplitude_ratio;
        frequency *= n.frequency_ratio;
    }
    let t0: f64 = if turbulent {
        2. * first
    } else {
        0.5 + 0.5 * first
    };
    let sum = (first + rest * (1. - n.smooth_tops * t0.clamp(0., 1.))) / total;
    if turbulent {
        (2. * sum).clamp(0., 1.)
    } else {
        0.5 + 0.5 * sum
    }
}

#[test]
fn noise_and_wood_are_the_renders() {
    let patterns: Vec<Pattern> = noises().into_iter().map(Pattern::Noise).collect();
    compare(&patterns, |p, _, at| {
        let Pattern::Noise(n) = p else { unreachable!() };
        rendered_noise(n, at)
    });
    compare(&[started(ProceduralKind::Wood)], |p, axis, at| {
        let Pattern::Wood {
            ring_scale,
            waviness,
            wave_scale,
            graininess,
            grain_scale,
        } = p
        else {
            unreachable!()
        };
        let [u, v] = crate::procedural::in_plane(axis, at);
        let r = u.hypot(v) + waviness * ring_scale * perlin(&at.map(|c| c / wave_scale));
        let ring = 0.5 + 0.5 * (TAU * r / ring_scale).cos();
        let grain = 0.5 + 0.5 * perlin(&at.map(|c| c / grain_scale));
        ring * (1. - graininess * 0.5) + grain * graininess * 0.5
    });
}

#[test]
fn flow_noise_starts_as_noise_and_comes_back_round() {
    let at = |flow_phase: f64| {
        let n = NoiseSettings {
            flow: true,
            flow_phase,
            ..NoiseSettings::default()
        };
        write(pattern(&Pattern::Noise(n), 2))
    };
    let (start, half, end) = (at(0.), at(0.4), at(0.999999));
    assert_eq!(start.notes.len(), 1, "{:?}", start.notes);
    let plain = Pattern::Noise(NoiseSettings::default());
    let plain = write(pattern(&plain, 2));
    let mut moved = 0;
    for p in places() {
        let [a, b, c, d] = [&start, &half, &end, &plain].map(|w| w.colour(point(p))[0]);
        assert_eq!(a, d);
        assert!((a - c).abs() < 1e-4, "{a} {c}");
        moved += usize::from((a - b).abs() > 0.02);
    }
    assert!(moved > 100, "{moved}");
}

fn mean_and_spread(v: &[f64]) -> (f64, f64) {
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64;
    (mean, var.sqrt())
}

fn cell_patterns() -> Vec<Pattern> {
    let mut out = Vec::new();
    for shape in CellularType::ALL {
        let mut p = started(ProceduralKind::Cellular);
        if let Pattern::Cellular {
            kind,
            frequencies,
            smooth_tops,
            ..
        } = &mut p
        {
            (*kind, *frequencies, *smooth_tops) = (*shape, 2, 0.5);
        }
        out.push(p);
        for (deep, gradient) in [(false, false), (true, true)] {
            let mut p = started(ProceduralKind::PoissonCells);
            if let Pattern::Poisson {
                kind,
                solid,
                level,
                profile_gradient,
                ..
            } = &mut p
            {
                (*kind, *solid, *level, *profile_gradient) = (*shape, deep, 1, gradient);
            }
            out.push(p);
        }
    }
    out
}

/// The cells lie elsewhere, so what can be the same is how much of the
/// surface they take.
#[test]
fn cells_look_alike_and_say_they_lie_elsewhere() {
    // Points spread over many cells.
    let many: Vec<[f64; 3]> = (0..6)
        .flat_map(|k| {
            places()
                .into_iter()
                .map(move |p| p.map(|c| c * 5. + f64::from(k) * 31.7))
        })
        .collect();
    for p in cell_patterns() {
        let w = write(pattern(&p, 1));
        assert_eq!(w.notes.len(), 1, "{:?}", w.notes);
        let got: Vec<f64> = many.iter().map(|at| w.colour(point(*at))[0]).collect();
        let want: Vec<f64> = many.iter().map(|at| p.value(1, *at)).collect();
        let ((gm, gs), (wm, ws)) = (mean_and_spread(&got), mean_and_spread(&want));
        assert!(
            (gm - wm).abs() < 0.04 && (gs - ws).abs() < 0.04,
            "{p:?}: mean {gm} and spread {gs}, not {wm} and {ws}"
        );
    }
}

/// Points of one cell get one set of randoms, and other cells other ones:
/// the cells are the tree's.
#[test]
fn each_cell_has_its_own_randoms() {
    for p in plain_patterns() {
        if p.cell_random(2, [0.; 3]).is_none() {
            continue;
        }
        for axis in 0..3 {
            let w = write(Expr::CellRandom(Box::new(PatternLookup {
                pattern: p.clone(),
                axis,
                vector: here(),
            })));
            // Away from 0: the tree's own hash gives a cell and the one
            // opposite it, both coordinates turned negative, one number.
            let mut pairs: Vec<([u64; 3], [u64; 3])> = places()
                .into_iter()
                .map(|at| at.map(|c| c + 10.))
                .map(|at| {
                    let bits = |v: [f64; 3]| v.map(f64::to_bits);
                    let got = w.colour(point(at));
                    assert!(got.iter().all(|c| (0. ..=1.).contains(c)));
                    let want = p.cell_random(axis, at).unwrap();
                    (bits(want), bits([got[0], got[1], got[2]]))
                })
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            let count = |colours: Vec<[u64; 3]>| {
                let different: std::collections::BTreeSet<_> = colours.into_iter().collect();
                different.len()
            };
            let (tree, here) = pairs.iter().copied().unzip();
            let (tree, here) = (count(tree), count(here));
            assert_eq!((tree, here), (pairs.len(), pairs.len()), "{p:?} {axis}");
            assert!(tree > 3, "{p:?} {axis}: {tree} cells");
        }
    }
}

#[test]
fn ramps_follow_their_table() {
    let along = |f: &dyn Fn(f64) -> [f64; 4]| -> Vec<[f64; 4]> {
        (0..256).map(|k| f(f64::from(k) / 255.)).collect()
    };
    let tables = [
        vec![[0., 0.2, 0.4, 1.], [1., 0.7, 0.4, 0.]],
        along(&|t| [t * t, t.sqrt(), 1. - t, t]),
        along(&|t| [f64::from(t > 0.5), 0.3, 0.3, f64::from(t < 0.25)]),
        along(&|t| [40. * t, 0., 0., 1.]),
    ];
    for stops in tables {
        for alpha in [false, true] {
            let ramp = Expr::Ramp {
                input: Box::new(Expr::Channel(Box::new(here()), 0)),
                lo: -1.5,
                hi: 2.,
                stops: std::sync::Arc::new(stops.clone()),
                alpha,
            };
            let w = write(ramp);
            for p in places() {
                let got = w.colour(point(p));
                let v = ramp_at(&stops, -1.5, 2., p[0]);
                let want = if alpha { [v[3]; 3] } else { [v[0], v[1], v[2]] };
                let near = if stops[255.min(stops.len() - 1)][0] > 1. {
                    40.
                } else {
                    1.
                };
                for c in 0..3 {
                    let off = (got[c] - want[c]).abs();
                    assert!(off <= near / 500., "at {}: {got:?}, not {want:?}", p[0]);
                }
            }
        }
    }
}

#[test]
fn a_ramp_that_goes_nowhere_is_its_first_colour() {
    let ramp = |hi: f64, stops: Vec<[f64; 4]>| {
        write(Expr::Ramp {
            input: Box::new(here()),
            lo: 1.,
            hi,
            stops: std::sync::Arc::new(stops),
            alpha: false,
        })
    };
    let red = [0.9, 0.1, 0.2, 1.];
    for w in [ramp(1., vec![red, [0.; 4]]), ramp(2., vec![red, red])] {
        assert_eq!(w.colour(point([1.7, 0., 0.])), [0.9, 0.1, 0.2]);
        assert!(w.notes.is_empty(), "{:?}", w.notes);
    }
}

#[test]
fn a_wild_ramp_is_kept_short() {
    let table: Vec<[f64; 3]> = (0..512)
        .map(|k| [(f64::from(k) * 0.9).sin() * 0.5 + 0.5; 3])
        .collect();
    assert!(pieces(&table).len() <= RAMP_PIECES + 1);
}

#[test]
fn view_inputs_read_the_view_and_the_normal() {
    let at = |kind: GeometryInput, normal: [f64; 3], view: [f64; 3]| {
        let w = write(Expr::Geometry(kind));
        assert!(w.notes.is_empty(), "{:?}", w.notes);
        w.colour(Point {
            normal,
            view,
            ..point([0.; 3])
        })[0]
    };
    let (z, down) = ([0., 0., 1.], [0., 0., -1.]);
    let tilted = [0., 0.5f64.sqrt(), 0.5f64.sqrt()];
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a}, not {b}");
    near(at(GeometryInput::Incidence, z, down), 0.);
    near(at(GeometryInput::Incidence, tilted, down), 45.);
    // Seen from behind, a render's normal faces the viewer.
    near(at(GeometryInput::Incidence, tilted, z), 45.);
    near(at(GeometryInput::BackFacing, z, down), 0.);
    near(at(GeometryInput::BackFacing, z, z), 1.);
    near(at(GeometryInput::Slope, tilted, down), 45.);
    near(at(GeometryInput::Slope, [0., 1., 0.], down), 0.);
}

/// One layer without a standard form doesn't cost the material the rest.
#[test]
fn what_has_no_standard_form_is_flat_and_noted() {
    let occlusion = Expr::Occlusion {
        rays: 16,
        distance: 1.,
        same_surface: false,
        inside: false,
        toward: AoToward::Reflection,
    };
    let field = crate::materials::dot_field::DotField::new([glam::DVec3::ZERO], 0.1).unwrap();
    let cases = [
        (pattern(&started(ProceduralKind::GaborNoise), 2), "Gabor"),
        (occlusion, "Occlusion"),
        (
            Expr::Dots {
                of: Box::new(here()),
                field: field.into(),
            },
            "Stitch Holes",
        ),
        (
            Expr::Geometry(GeometryInput::CameraDistance),
            "Camera Distance",
        ),
        (Expr::Geometry(GeometryInput::ScreenX), "Screen X"),
        (Expr::Geometry(GeometryInput::ObjectRandom), "Particle"),
    ];
    for (e, name) in cases {
        let both = Expr::mix(
            crate::shader_eval::Mix::Multiply,
            Expr::scalar(1.),
            Expr::Channel(Box::new(here()), 0),
            e,
        );
        let w = write(both);
        assert_eq!(w.notes.len(), 1, "{:?}", w.notes);
        assert!(w.notes[0].contains(name), "{:?}", w.notes);
        assert_eq!(
            w.colour(point([0.; 3])),
            [0.; 3],
            "the other layer still shows"
        );
        network::flat_network(&w.doc, "Case", std::path::Path::new("")).unwrap();
    }
}

fn every_use() -> Vec<Expr> {
    let mut patterns = plain_patterns();
    patterns.extend(noises().into_iter().map(Pattern::Noise));
    patterns.push(Pattern::Noise(NoiseSettings {
        flow: true,
        flow_phase: 0.3,
        frequencies: MAX_OCTAVES,
        ..NoiseSettings::default()
    }));
    patterns.extend(cell_patterns());
    patterns.push(started(ProceduralKind::Wood));
    let mut out: Vec<Expr> = patterns.iter().map(|p| pattern(p, 1)).collect();
    for p in patterns {
        if p.cell_random(0, [0.; 3]).is_some() {
            out.push(Expr::CellRandom(Box::new(PatternLookup {
                pattern: p,
                axis: 0,
                vector: here(),
            })));
        }
    }
    for alpha in [false, true] {
        out.push(Expr::Ramp {
            input: Box::new(Expr::Geometry(GeometryInput::Incidence)),
            lo: 0.,
            hi: 90.,
            stops: std::sync::Arc::new(vec![[0., 0.1, 0.2, 0.], [1., 0.4, 0.6, 1.]]),
            alpha,
        });
    }
    out.push(Expr::Geometry(GeometryInput::Slope));
    out.push(Expr::Geometry(GeometryInput::BackFacing));
    out
}

/// Every node is a MaterialX one, used as its definition says; and a
/// renderer that walks each wire anew still gets through.
#[test]
fn uses_are_standard_nodes_and_few_wires() {
    for e in every_use() {
        let w = write(e.clone());
        for graph in w.doc.all("nodegraph") {
            for el in &graph.children {
                assert!(
                    stdlib::standard_nodedef(el).is_some(),
                    "{e:?}: {el:?} isn't standard"
                );
                for p in &el.inputs {
                    if let Some(n) = &p.nodename {
                        let from = graph.child(n).expect("its node");
                        assert_eq!(from.ty, p.ty, "{}.{}", el.name, p.name);
                    }
                }
            }
        }
        let net = network::flat_network(&w.doc, "Case", std::path::Path::new(""))
            .unwrap_or_else(|e| panic!("{e}\n{}", w.text));
        // How many nodes a walk down every wire meets.
        let mut walk: std::collections::HashMap<&str, usize> = Default::default();
        // Nodes come after what they read.
        for n in &net.nodes {
            let below: usize = n
                .inputs
                .iter()
                .filter_map(|i| match &i.value {
                    network::NetValue::Node(n) => Some(walk[n.as_str()]),
                    _ => None,
                })
                .sum();
            walk.insert(&n.name, below + 1);
        }
        let walked = walk[net.terminal.as_str()];
        assert!(walked < 2000, "{e:?} takes {walked} steps");
    }
}

#[test]
fn equal_settings_share_one_definition() {
    let noise = started(ProceduralKind::Noise);
    let elsewhere = Expr::Pattern(Box::new(PatternLookup {
        pattern: noise.clone(),
        axis: 2,
        vector: Expr::Const([1., 2., 3.]),
    }));
    let w = write(Expr::plus(
        Expr::plus(pattern(&noise, 2), elsewhere),
        pattern(&started(ProceduralKind::Wood), 2),
    ));
    let made: Vec<&str> = w
        .doc
        .all("nodedef")
        .map(|d| d.name.as_str())
        .filter(|n| n.contains("pattern"))
        .collect();
    assert_eq!(made, ["ND_operandi_pattern_1", "ND_operandi_pattern_2"]);
}
