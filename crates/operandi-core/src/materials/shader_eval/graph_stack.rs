//! Layers above a graph, mixed into the graph itself (GST-01 to GST-08,
//! docs/GRAPH_STACKING.md). The layers are folded once more over each
//! graph's own values (`Fold::look`), and what they change goes into the
//! inputs of the graph's surfaces. The rest of the graph stays as it is, so
//! where a mask above is black the picture is the graph's own. A graph with
//! nothing above it never comes here.
use super::*;
use crate::graph_view::{self, ViewGraph};
use crate::node_graph::{FlatGraph, FlatLink, FlatNode, FlatValue};
use std::collections::HashSet;

/// Every graph showing in a context as one Cycles graph, with the layers
/// above them mixed in.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphStack {
    pub flat: FlatGraph,
    /// What `FlatValue::Driven` reads, and whether as a colour (else plain
    /// numbers, which decides how its pictures are read).
    pub drivers: Vec<(Expr, bool)>,
    /// How much of the layers under the graphs they cover.
    pub coverage: Expr,
}

impl GraphStack {
    /// The drivers the graph's surface reads. The others feed its
    /// displacement only, which exports leave out.
    pub fn surface_drivers(&self) -> std::collections::BTreeSet<usize> {
        let mut todo: Vec<usize> = self
            .flat
            .feeding("Surface")
            .map(|(n, _)| n)
            .into_iter()
            .collect();
        let mut seen = HashSet::new();
        let mut drivers = std::collections::BTreeSet::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                continue;
            }
            drivers.extend(
                self.flat.nodes[n]
                    .values
                    .iter()
                    .filter_map(|(_, v)| match v {
                        FlatValue::Driven(k) => Some(*k),
                        _ => None,
                    }),
            );
            todo.extend(self.flat.links.iter().filter(|l| l.to == n).map(|l| l.from));
        }
        drivers
    }
}

/// One graph on its way into a [`GraphStack`].
struct Part {
    flat: FlatGraph,
    drivers: Vec<(Expr, bool)>,
    coverage: Expr,
    /// The layers above it changed something.
    changed: bool,
    /// Displacement layers above it, in scene units.
    raised: Option<Expr>,
}

/// An output socket of a node.
type Out = (usize, String);

impl GraphStack {
    /// One graph with nothing above it, as `exposed` reads it.
    pub fn alone(flat: FlatGraph, drivers: Vec<Expr>, coverage: Expr) -> Self {
        let part = Part {
            flat,
            drivers: drivers.into_iter().map(|e| (e, true)).collect(),
            coverage,
            changed: false,
            raised: None,
        };
        part.moved_by_coverage()
    }

    /// The surface with the layers' own displacement, `height` in scene
    /// units, under the graphs': it counts where they don't cover (GST-05).
    /// Graphs that move nothing leave it to the layers.
    pub fn over_displacement(self, height: Option<&Expr>) -> Self {
        let Some(own) = self.flat.feeding("Displacement") else {
            return self;
        };
        let rest = Expr::times(
            height.cloned().unwrap_or(Expr::scalar(0.)),
            Expr::one_minus(self.coverage.clone()),
        );
        if rest == Expr::scalar(0.) {
            return self;
        }
        let own = (own.0, own.1.to_string());
        let mut all = Part {
            flat: self.flat,
            drivers: self.drivers,
            coverage: self.coverage,
            changed: true,
            raised: None,
        };
        let moved = all.raise(Some(own), rest);
        all.move_by(moved);
        all.done()
    }
}

impl ShaderTree {
    /// Gives `surface` its [`GraphStack`] when something covers a graph,
    /// and drops the graphs Materials above hide.
    pub(super) fn stack_graphs(
        &self,
        ctx: &Context,
        skip: &HashSet<NodeId>,
        surface: &mut Surface,
    ) {
        if !surface.graph_is_covered() {
            return;
        }
        let mut shown = Vec::new();
        let mut parts = Vec::new();
        for n in surface.under.drain(..).chain(surface.node.take()) {
            // A graph that can't be translated renders nothing (NM-03).
            let Some(graph) = self.node_graphs.get(n.graph) else {
                continue;
            };
            let (values, drivers) = graph_view::exposed(&n);
            let Ok(flat) = graph.flatten(&values) else {
                continue;
            };
            if let Some(part) = self.covered_part(ctx, skip, &n, flat, drivers) {
                parts.push(part);
                shown.push(n);
            }
        }
        surface.node = shown.pop();
        surface.under = shown;
        if parts.len() > 1 || parts.iter().any(|p| p.changed) {
            surface.stack = Some(std::sync::Arc::new(joined(parts)));
        }
    }

    /// The layers above graph `layer` folded over what it shows by itself.
    fn over_graph(
        &self,
        ctx: &Context,
        skip: &HashSet<NodeId>,
        layer: NodeId,
        start: &[(Ch, Expr)],
    ) -> Surface {
        let look = Some(Look { layer, start });
        self.fold(None, Surface::start(), ctx, &Fold { skip, look })
    }

    /// Graph `n` with the layers above it mixed in; `None` when they hide
    /// it.
    fn covered_part(
        &self,
        ctx: &Context,
        skip: &HashSet<NodeId>,
        n: &NodeUse,
        flat: FlatGraph,
        drivers: Vec<Expr>,
    ) -> Option<Part> {
        let leaves = graph_view::leaves(&flat, &drivers);
        let relief = flat.feeding("Displacement").is_some()
            || leaves.iter().any(|l| {
                ["Normal", "Coat Normal"]
                    .iter()
                    .any(|s| flat.is_linked(l.node, s))
            });
        let mut part = Part {
            flat,
            drivers: drivers.into_iter().map(|e| (e, true)).collect(),
            coverage: n.coverage.clone(),
            changed: false,
            raised: None,
        };
        for leaf in leaves {
            let start = leaf.channels.clone().unwrap_or_default();
            let over = self.over_graph(ctx, skip, n.layer, &start);
            let cover = over.cover.clone()?;
            if cover.materials == Expr::scalar(1.) && !relief {
                return None;
            }
            part.raised = over.displacement();
            let own_principled = part.flat.nodes[leaf.node].cycles == "principled_bsdf";
            if leaf.channels.is_some() && own_principled {
                let mut before = Surface::start();
                before.shader = over.shader.clone();
                before.shader_mask = over.shader_mask.clone();
                before.begin_graph(&start);
                part.cover_inputs(leaf.node, &before, &over);
            } else {
                // Layers that change one input can't reach into a surface
                // of another kind: a Material covers it, and the rest
                // changes what is known of it.
                let by = match leaf.channels {
                    Some(_) => cover.any,
                    None => cover.materials,
                };
                part.cover_surface((leaf.node, leaf.socket), by, &over);
            }
        }
        Some(part)
    }

    /// `surface` with every graph drawn over it, the layers above each
    /// mixed in. `draw` gives what a graph shows by itself.
    pub fn graphs_in_view(
        &self,
        ctx: &Context,
        mut surface: Surface,
        draw: &mut dyn FnMut(&NodeUse) -> ViewGraph,
    ) -> Surface {
        let skip = self.above_winning_shader(ctx);
        let mut shown = Vec::new();
        for n in surface.under.drain(..).chain(surface.node.take()) {
            shown.push((draw(&n), n));
        }
        let mut kept = Vec::new();
        for (view, n) in shown {
            let relief = |ch: &Ch| matches!(ch, Ch::Bump | Ch::BumpAmplitude);
            let start: Vec<(Ch, Expr)> = (graph_view::CHANNELS.iter())
                .map(|(ch, default)| (*ch, Expr::Const(*default)))
                .chain(view.channels.iter().cloned())
                .filter(|(ch, _)| !relief(ch))
                .collect();
            let over = self.over_graph(ctx, &skip, n.layer, &start);
            let own = |ch: Ch| view.channels.iter().find(|(c, _)| *c == ch);
            let height = own(Ch::Bump).filter(|(_, e)| e.constant().is_none());
            let hidden = (over.cover.as_ref()).is_some_and(|c| c.materials == Expr::scalar(1.));
            if hidden && height.is_none() && own(Ch::NormalMap).is_none() {
                continue;
            }
            let bump = height.map(|(_, e)| {
                let amplitude = own(Ch::BumpAmplitude).map_or(Expr::scalar(1.), |(_, a)| a.clone());
                Expr::times(e.clone(), amplitude)
            });
            surface = graph_view::apply(surface, &n.coverage, &over.as_view(bump));
            kept.push(n);
        }
        surface.node = kept.pop();
        surface.under = kept;
        surface
    }
}

impl Surface {
    /// One graph's channels for the viewport, with the graph's own `bump`.
    fn as_view(&self, bump: Option<Expr>) -> ViewGraph {
        let layered = self.bump();
        let height = match (bump, layered) {
            (Some(own), Some(above)) => Some(Expr::plus(own, above)),
            (own, above) => own.or(above),
        };
        let channels = graph_view::CHANNELS
            .iter()
            .map(|(ch, _)| match ch {
                Ch::Bump => (*ch, height.clone().unwrap_or(Expr::scalar(0.))),
                Ch::BumpAmplitude => (*ch, Expr::scalar(1.)),
                Ch::SpecularAmount => {
                    let scale = self.specular_scale() / PRINCIPLED_F0;
                    let amount = self.get(*ch).clone();
                    (*ch, Expr::times(amount, Expr::scalar(scale)))
                }
                _ => (*ch, self.get(*ch).clone()),
            })
            .chain(self.normal_map().map(|e| (Ch::NormalMap, e)))
            .collect();
        ViewGraph {
            channels,
            missing: Vec::new(),
        }
    }

    /// The inputs of one Principled surface that shows this look of a
    /// graph and the layers above it (`Fold::look`), and whether each is a
    /// colour.
    fn graph_inputs(&self) -> Vec<(&'static str, Expr, bool)> {
        let mix = |fac: &Expr, a: Expr, b: Expr| Expr::mix(Mix::Blend, fac.clone(), a, b);
        let ch = |c: Ch| self.get(c).clone();
        let see_through = ch(Ch::TransparentAmount);
        let materials = match &self.cover {
            Some(cover) => cover.materials.clone(),
            None => Expr::scalar(0.),
        };
        // A graph has both an index and a level; the layers' models set
        // one of the two (`specular_index`). Theirs count where a Material
        // covers the graph.
        let index = ch(Ch::RefractiveIndex);
        let level = Expr::times(
            ch(Ch::SpecularAmount),
            Expr::scalar(self.specular_scale() / PRINCIPLED_F0),
        );
        let mut out: Vec<_> = self
            .principled()
            .inputs
            .into_iter()
            .map(|(input, e)| {
                // One surface holds both the opaque and the see-through
                // part: their colour and roughness go by its amount.
                let e = match input {
                    Input::BaseColor => mix(&see_through, e, ch(Ch::TransparentColor)),
                    Input::Roughness => mix(&see_through, e, ch(Ch::RefractionRoughness)),
                    Input::Ior => {
                        let layered = mix(&see_through, e, index.clone());
                        mix(&materials, index.clone(), layered)
                    }
                    Input::SpecularIorLevel => mix(&materials, level.clone(), e),
                    _ => e,
                };
                (input.socket(), e, input.is_colour())
            })
            .collect();
        out.push((Input::TransmissionWeight.socket(), see_through, false));
        out
    }
}

/// What Cycles' Principled BSDF has for the inputs
/// [`Surface::principled`] leaves out at their defaults.
fn left_out_value(socket: &str) -> Option<f64> {
    Some(match socket {
        "Coat Tint" | "Sheen Tint" => 1.,
        "Coat IOR" => 1.5,
        "Sheen Roughness" => 0.5,
        "Thin Film IOR" => 1.33,
        "Transmission Dispersion Abbe Number" => 20.,
        "Thin Film Thickness" | "Transmission Dispersion Scale" | "Subsurface Anisotropy" => 0.,
        _ => return None,
    })
}

impl Part {
    /// Sets an input to a tree value, over whatever fed it.
    fn set(&mut self, node: usize, socket: &str, e: Expr, colour: bool) {
        self.flat
            .links
            .retain(|l| !(l.to == node && l.to_socket == socket));
        let value = match e.constant() {
            Some(c) if colour => FlatValue::Vec3(c),
            Some(c) => FlatValue::Float(c[0]),
            None => {
                self.drivers.push((e, colour));
                FlatValue::Driven(self.drivers.len() - 1)
            }
        };
        let values = &mut self.flat.nodes[node].values;
        values.retain(|(s, _)| s != socket);
        values.push((socket.to_string(), value));
    }

    fn feeding(&self, node: usize, socket: &str) -> Option<Out> {
        let mut links = self.flat.links.iter();
        links
            .find(|l| l.to == node && l.to_socket == socket)
            .map(|l| (l.from, l.from_socket.clone()))
    }

    /// Principled `node`'s inputs, where the layers above change them.
    fn cover_inputs(&mut self, node: usize, before: &Surface, after: &Surface) {
        let old = before.graph_inputs();
        let new = after.graph_inputs();
        for (socket, e, colour) in &new {
            if !old.iter().any(|(s, was, _)| s == socket && was == e) {
                self.set(node, socket, e.clone(), *colour);
                self.changed = true;
            }
        }
        for (socket, _, colour) in &old {
            if !new.iter().any(|(s, ..)| s == socket)
                && let Some(v) = left_out_value(socket)
            {
                self.set(node, socket, Expr::scalar(v), *colour);
                self.changed = true;
            }
        }
        let map = after
            .normal_map()
            .filter(|n| before.normal_map().as_ref() != Some(n));
        self.add_relief(node, map, after.bump());
    }

    /// Lays a surface of the layers' own over `closure` by coverage `by`.
    fn cover_surface(&mut self, closure: Out, by: Expr, over: &Surface) {
        if by == Expr::scalar(0.) {
            return;
        }
        let normal = self.feeding(closure.0, "Normal");
        let node = add(&mut self.flat, "principled_bsdf");
        for (socket, e, colour) in over.graph_inputs() {
            self.set(node, socket, e, colour);
        }
        if let Some(from) = normal {
            connect(&mut self.flat, from, node, "Normal");
        }
        self.add_relief(node, over.normal_map(), over.bump());
        let top = (node, "BSDF".to_string());
        let mixed = if by == Expr::scalar(1.) {
            top
        } else {
            let mix = add(&mut self.flat, "mix_closure");
            self.set(mix, "Fac", by, false);
            connect(&mut self.flat, top, mix, "Closure2");
            (mix, "Closure".to_string())
        };
        for l in &mut self.flat.links {
            if (l.from, &l.from_socket) == (closure.0, &closure.1) {
                (l.from, l.from_socket) = mixed.clone();
            }
        }
        if mixed.1 == "Closure" {
            connect(&mut self.flat, closure, mixed.0, "Closure1");
        }
        self.changed = true;
    }

    /// Normal `map` in the place of the graph's own, and `bump` on top.
    fn add_relief(&mut self, node: usize, map: Option<Expr>, bump: Option<Expr>) {
        if map.is_none() && bump.is_none() {
            return;
        }
        self.changed = true;
        if let Some(colour) = map {
            let m = add(&mut self.flat, "normal_map");
            let values = &mut self.flat.nodes[m].values;
            values.push(("Space".into(), FlatValue::Text("tangent".into())));
            values.push(("Strength".into(), FlatValue::Float(1.)));
            self.set(m, "Color", colour, true);
            // A picture of directions is read as plain numbers.
            if let Some(driver) = self.drivers.last_mut() {
                driver.1 = false;
            }
            let mut to = node;
            // The graph's own bump stays, over the new map.
            if let Some((own, _)) = self.feeding(node, "Normal")
                && self.flat.nodes[own].cycles == "bump"
            {
                to = own;
            }
            self.flat
                .links
                .retain(|l| !(l.to == to && l.to_socket == "Normal"));
            connect(&mut self.flat, (m, "Normal".into()), to, "Normal");
        }
        let Some(height) = bump else {
            return;
        };
        for socket in ["Normal", "Coat Normal"] {
            let b = add(&mut self.flat, "bump");
            let values = &mut self.flat.nodes[b].values;
            values.push(("Strength".into(), FlatValue::Float(1.)));
            values.push(("Distance".into(), FlatValue::Float(1.)));
            self.set(b, "Height", height.clone(), false);
            if let Some(under) = self.feeding(node, socket) {
                connect(&mut self.flat, under, b, "Normal");
                self.flat
                    .links
                    .retain(|l| !(l.to == node && l.to_socket == socket));
            }
            connect(&mut self.flat, (b, "Normal".into()), node, socket);
        }
    }
}

/// A new node, named after what it is for the render notes.
fn add(flat: &mut FlatGraph, cycles: &'static str) -> usize {
    flat.nodes.push(FlatNode {
        cycles,
        name: "Layers above".into(),
        values: Vec::new(),
    });
    flat.nodes.len() - 1
}

fn connect(flat: &mut FlatGraph, from: Out, to: usize, socket: &str) {
    flat.links.push(FlatLink {
        from: from.0,
        from_socket: from.1,
        to,
        to_socket: socket.to_string(),
    });
}

/// The graphs, bottom to top, as one: each over the ones below by its
/// coverage. Their displacements blend the same way, over none.
fn joined(parts: Vec<Part>) -> GraphStack {
    let displaces = (parts.iter()).any(|p| p.flat.feeding("Displacement").is_some());
    let mut all = Part {
        flat: FlatGraph::default(),
        drivers: Vec::new(),
        coverage: Expr::scalar(0.),
        changed: true,
        raised: None,
    };
    let mut surface: Option<Out> = None;
    let mut moved: Option<Out> = None;
    for part in parts {
        let own = part.coverage.clone();
        let raised = part.raised.clone();
        let (closure, mut height) = all.append(part);
        if displaces && let Some(e) = raised {
            height = Some(all.raise(height, e));
        }
        let total = over(&all.coverage, &own);
        surface = match (surface, closure) {
            (Some(below), Some(above)) if own != Expr::scalar(1.) => {
                let mix = add(&mut all.flat, "mix_closure");
                let share = Expr::mix(Mix::Divide, Expr::scalar(1.), own.clone(), total.clone());
                all.set(mix, "Fac", share, false);
                connect(&mut all.flat, below, mix, "Closure1");
                connect(&mut all.flat, above, mix, "Closure2");
                Some((mix, "Closure".to_string()))
            }
            (below, above) => above.or(below),
        };
        let below = moved.map(|m| all.scaled(m, Expr::one_minus(own.clone())));
        let above = height.map(|m| all.scaled(m, own));
        moved = match (below, above) {
            (Some(a), Some(b)) => Some(all.sum(a, b)),
            (a, b) => a.or(b),
        };
        all.coverage = total;
    }
    let out = add(&mut all.flat, "output");
    for (from, socket) in [(surface, "Surface"), (moved, "Displacement")] {
        if let Some(from) = from {
            connect(&mut all.flat, from, out, socket);
        }
    }
    all.done()
}

impl Part {
    /// Adds the nodes of `part` but its output, and gives what fed that:
    /// the surface and the displacement.
    fn append(&mut self, part: Part) -> (Option<Out>, Option<Out>) {
        let (nodes, drivers) = (self.flat.nodes.len(), self.drivers.len());
        let end = part.flat.output();
        // The output leaves a gap, so the ones after it move down by one.
        let place = |n: usize| nodes + n - usize::from(end.is_some_and(|o| n > o));
        let out = |socket: &str| {
            let (n, from) = part.flat.feeding(socket)?;
            Some((place(n), from.to_string()))
        };
        let fed = (out("Surface"), out("Displacement"));
        for l in &part.flat.links {
            if Some(l.to) != end {
                connect(
                    &mut self.flat,
                    (place(l.from), l.from_socket.clone()),
                    place(l.to),
                    &l.to_socket,
                );
            }
        }
        let mut flat = part.flat;
        flat.offset_drivers(drivers);
        let nodes = flat.nodes.into_iter().enumerate();
        self.flat
            .nodes
            .extend(nodes.filter(|(i, _)| Some(*i) != end).map(|(_, n)| n));
        self.drivers.extend(part.drivers);
        fed
    }
    fn done(self) -> GraphStack {
        GraphStack {
            flat: self.flat,
            drivers: self.drivers,
            coverage: self.coverage,
        }
    }
    /// A whole graph whose displacement counts by its coverage.
    fn moved_by_coverage(mut self) -> GraphStack {
        let own = (self.flat.feeding("Displacement")).map(|(n, from)| (n, from.to_string()));
        if let Some(own) = own {
            let moved = self.scaled(own, self.coverage.clone());
            self.move_by(moved);
        }
        self.done()
    }
    /// Makes `from` the displacement of the graph's output.
    fn move_by(&mut self, from: Out) {
        let Some(output) = self.flat.output() else {
            return;
        };
        self.flat
            .links
            .retain(|l| !(l.to == output && l.to_socket == "Displacement"));
        connect(&mut self.flat, from, output, "Displacement");
    }
    /// Displacement layers of `height` on top of the graph's own.
    fn raise(&mut self, own: Option<Out>, height: Expr) -> Out {
        let d = add(&mut self.flat, "displacement");
        let values = &mut self.flat.nodes[d].values;
        values.push(("Space".into(), FlatValue::Text("object".into())));
        values.push(("Midlevel".into(), FlatValue::Float(0.)));
        values.push(("Scale".into(), FlatValue::Float(1.)));
        self.set(d, "Height", height, false);
        let raised = (d, "Displacement".to_string());
        match own {
            Some(own) => self.sum(own, raised),
            None => raised,
        }
    }
    fn vector(&mut self, kind: &str, a: Out) -> usize {
        let v = add(&mut self.flat, "vector_math");
        let values = &mut self.flat.nodes[v].values;
        values.push(("Type".into(), FlatValue::Text(kind.into())));
        connect(&mut self.flat, a, v, "Vector1");
        v
    }
    fn sum(&mut self, a: Out, b: Out) -> Out {
        let v = self.vector("add", a);
        connect(&mut self.flat, b, v, "Vector2");
        (v, "Vector".to_string())
    }
    fn scaled(&mut self, a: Out, by: Expr) -> Out {
        if by == Expr::scalar(1.) {
            return a;
        }
        let v = self.vector("scale", a);
        self.set(v, "Scale", by, false);
        (v, "Vector".to_string())
    }
}

#[cfg(test)]
#[path = "graph_stack_tests.rs"]
mod tests;
