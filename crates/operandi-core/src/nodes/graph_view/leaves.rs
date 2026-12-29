//! A graph's surfaces one by one, as channel values that read the graph's
//! own nodes, so the renderer can mix the layers above a graph into it
//! (`shader_eval::GraphStack`).
use super::*;
use crate::node_view::NodeOut;

/// More surfaces than this in one graph are covered as a whole.
const MAX_LEAVES: usize = 8;

/// One surface of a graph: a closure that isn't a mix of two others.
#[derive(Clone, Debug)]
pub(crate) struct Leaf {
    pub node: usize,
    pub socket: String,
    /// What it gives the channels; `None` when it isn't one of the four
    /// this knows.
    pub channels: Option<Vec<(Ch, Expr)>>,
}

/// The surfaces feeding the Material Output, each once. `drivers` are the
/// exposed inputs texture layers drive.
pub(crate) fn leaves(flat: &FlatGraph, drivers: &[Expr]) -> Vec<Leaf> {
    let Some((node, socket)) = flat.feeding("Surface") else {
        return Vec::new();
    };
    let top = (node, socket.to_string());
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![top.clone()];
    while let Some((node, socket)) = todo.pop() {
        if !seen.insert((node, socket.clone())) {
            continue;
        }
        if flat.nodes[node].cycles != "mix_closure" {
            found.push((node, socket));
            continue;
        }
        let sides = flat.links.iter().filter(|l| l.to == node);
        let sides = sides.filter(|l| l.to_socket.starts_with("Closure"));
        todo.extend(sides.map(|l| (l.from, l.from_socket.clone())));
    }
    if found.len() > MAX_LEAVES {
        let (node, socket) = top;
        return vec![Leaf {
            node,
            socket,
            channels: None,
        }];
    }
    found
        .into_iter()
        .map(|(node, socket)| Leaf {
            channels: channels(flat, drivers, node, &socket),
            node,
            socket,
        })
        .collect()
}

/// Closure `node`'s channel values, reading the graph's nodes. Its bump
/// and displacement stay the graph's: they aren't among them.
fn channels(
    flat: &FlatGraph,
    drivers: &[Expr],
    node: usize,
    socket: &str,
) -> Option<Vec<(Ch, Expr)>> {
    let mut tx = Tx {
        g: flat,
        drivers,
        space: &GraphSpace::default(),
        image: &mut |_| None,
        wires: true,
        memo: HashMap::new(),
        sizes: vec![0],
        missing: Vec::new(),
        depth: 0,
    };
    let closure = tx.closure(node, socket, 0)?;
    let mut out: Vec<(Ch, Expr)> = CHANNELS
        .iter()
        .map(|(ch, _)| *ch)
        .chain([Ch::NormalMap])
        .zip(closure)
        .filter(|(ch, _)| !matches!(ch, Ch::Bump | Ch::BumpAmplitude))
        .collect();
    out.extend(tx.extras(node));
    Some(out)
}

impl Tx<'_> {
    /// The Principled inputs the viewport doesn't draw. The names no other
    /// closure has give their defaults there.
    fn extras(&mut self, node: usize) -> Vec<(Ch, Expr)> {
        const NANOMETRES: f64 = 1000.;
        let film = self.float(node, "Thin Film Thickness", 0.);
        let film_weight = if film == s(0.) { 0. } else { 1. };
        let phase = self.float(node, "Subsurface Anisotropy", 0.);
        vec![
            (Ch::FuzzColor, self.color(node, "Sheen Tint", [1.; 3])),
            (Ch::FuzzRoughness, self.float(node, "Sheen Roughness", 0.5)),
            (Ch::ThinFilmWeight, s(film_weight)),
            (Ch::ThinFilmThickness, Expr::times(film, s(1. / NANOMETRES))),
            (Ch::ThinFilmIor, self.float(node, "Thin Film IOR", 1.33)),
            (
                Ch::Dispersion,
                self.float(node, "Transmission Dispersion Scale", 0.),
            ),
            (
                Ch::DispersionAbbe,
                self.float(node, "Transmission Dispersion Abbe Number", 20.),
            ),
            (
                Ch::SubsurfacePhase,
                Expr::plus(Expr::times(phase, s(0.5)), s(0.5)),
            ),
        ]
    }
}

/// Output `from` of the graph as a tree value the renderer reads from the
/// graph's own nodes.
pub(super) fn wire(g: &FlatGraph, drivers: &[Expr], from: (usize, &str), want: Kind) -> Expr {
    let kind = output_kind(g.nodes[from.0].cycles, from.1);
    let (flat, at, own) = upstream(g, drivers, from.0);
    let out = NodeOut::of_graph(flat, (at, from.1.to_string()), own);
    let e = Expr::Nodes(std::sync::Arc::new(out));
    match (kind, want) {
        // As Cycles does; the renderer has no node for `Func::Average`.
        (Kind::Vector, Kind::Float) => {
            let part = |k| Expr::channel(e.clone(), k);
            let sum = Expr::plus(Expr::plus(part(0), part(1)), part(2));
            Expr::times(sum, s(1. / 3.))
        }
        _ => convert(Val { e, kind }, want),
    }
}

/// Node `end` and what it reads, as a graph of its own, with the drivers
/// that feed it. Returns where `end` is in it.
fn upstream(g: &FlatGraph, drivers: &[Expr], end: usize) -> (FlatGraph, usize, Vec<Expr>) {
    let mut kept = std::collections::BTreeSet::new();
    let mut todo = vec![end];
    while let Some(n) = todo.pop() {
        if kept.insert(n) {
            todo.extend(g.links.iter().filter(|l| l.to == n).map(|l| l.from));
        }
    }
    let kept: Vec<usize> = kept.into_iter().collect();
    let place = |n: usize| kept.binary_search(&n).ok();
    let mut used: Vec<usize> = Vec::new();
    let mut nodes: Vec<_> = kept.iter().map(|&n| g.nodes[n].clone()).collect();
    for (_, value) in nodes.iter_mut().flat_map(|n| &mut n.values) {
        if let FlatValue::Driven(k) = value {
            let at = used.iter().position(|u| u == k).unwrap_or_else(|| {
                used.push(*k);
                used.len() - 1
            });
            *k = at;
        }
    }
    let links = g
        .links
        .iter()
        .filter_map(|l| {
            Some(crate::node_graph::FlatLink {
                from: place(l.from)?,
                to: place(l.to)?,
                ..l.clone()
            })
        })
        .collect();
    let own = used
        .iter()
        .map(|&k| drivers.get(k).cloned().unwrap_or(s(0.)))
        .collect();
    (FlatGraph { nodes, links }, place(end).unwrap_or(0), own)
}

/// The kind of value a Cycles output socket gives.
fn output_kind(cycles: &str, socket: &str) -> Kind {
    match socket {
        "Color" => Kind::Color,
        "Result" if cycles == "mix_color" => Kind::Color,
        "Result" if cycles.starts_with("mix_vector") => Kind::Vector,
        "Vector" | "Normal" | "True Normal" | "Position" | "Tangent" | "Incoming"
        | "Parametric" | "Generated" | "UV" | "Object" | "Camera" | "Window" | "Reflection"
        | "Location" | "Velocity" | "Angular Velocity" | "Displacement" => Kind::Vector,
        _ => Kind::Float,
    }
}
