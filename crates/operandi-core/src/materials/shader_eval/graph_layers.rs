//! Which graphs show in a context and how much the layers above cover of
//! them, tracked while the tree is folded (docs/GRAPH_STACKING.md, GST-01
//! to GST-08). `graph_stack.rs` makes the renderer's form from it.
use super::*;
use std::collections::HashSet;

/// How to fold a tree.
pub(super) struct Fold<'a> {
    /// The layers left out.
    pub skip: &'a HashSet<NodeId>,
    /// Folds what one graph shows instead of the layers under it.
    pub look: Option<Look<'a>>,
}
impl<'a> Fold<'a> {
    /// The layers alone, noting the graphs on the way.
    pub fn plain(skip: &'a HashSet<NodeId>) -> Self {
        Fold { skip, look: None }
    }
}

/// The graph a fold starts from.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    /// Its Node Material layer.
    pub layer: NodeId,
    /// What it gives the channels, before any layer above it.
    pub start: &'a [(Ch, Expr)],
}

/// How much of a graph the layers above it cover, 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    /// Any surface layer.
    pub any: Expr,
    /// Materials alone: they replace every channel.
    pub materials: Expr,
}
impl Cover {
    fn none() -> Self {
        Cover {
            any: Expr::scalar(0.),
            materials: Expr::scalar(0.),
        }
    }
    fn blend(&self, inner: &Cover, c: &Expr) -> Cover {
        let mix = |a: &Expr, b: &Expr| Expr::mix(Mix::Blend, c.clone(), a.clone(), b.clone());
        Cover {
            any: mix(&self.any, &inner.any),
            materials: mix(&self.materials, &inner.materials),
        }
    }
}

/// `below` and a layer of coverage `c` over it, as one coverage.
pub(super) fn over(below: &Expr, c: &Expr) -> Expr {
    Expr::mix(Mix::Blend, c.clone(), below.clone(), Expr::scalar(1.))
}

impl Surface {
    /// Every graph showing here, bottom to top.
    pub fn graphs(&self) -> impl Iterator<Item = &NodeUse> {
        self.under.iter().chain(&self.node)
    }
    /// Whether something lies over a graph: a layer or another graph.
    pub fn graph_is_covered(&self) -> bool {
        let layers = |c: &Cover| c.any != Expr::scalar(0.);
        self.node.is_some() && (!self.under.is_empty() || self.cover.as_ref().is_some_and(layers))
    }
    /// Whether these channels are one graph's (`Fold::look`).
    pub(super) fn shows_alone(&self) -> bool {
        self.alone
    }
    /// Graph `used` over what is here.
    pub(super) fn show_graph(&mut self, used: NodeUse, how: &Fold) {
        if let Some(look) = how.look {
            if look.layer == used.layer {
                self.begin_graph(look.start);
            }
            return;
        }
        if used.coverage == Expr::scalar(1.) {
            // Nothing shows through it.
            self.under.clear();
        } else {
            self.under.extend(self.node.take());
        }
        self.node = Some(used);
        self.cover = Some(Cover::none());
    }
    /// Makes the channels a graph's own. The relief distances and the
    /// Drivers stay: a bump layer above reads the Material's under it.
    pub(super) fn begin_graph(&mut self, start: &[(Ch, Expr)]) {
        let fresh = Surface::start();
        for (i, (ch, value)) in Ch::ALL.into_iter().zip(fresh.channels).enumerate() {
            let kept = matches!(
                ch,
                Ch::BumpAmplitude | Ch::DisplacementDistance | Ch::ClearcoatBump
            );
            if ch.shows() && !kept {
                self.channels[i] = value;
            }
        }
        for (ch, value) in start {
            self.channels[*ch as usize] = value.clone();
        }
        self.shading_model = ShadingModel::Principled;
        self.match_specular = true;
        self.use_refractive_index = false;
        self.thin_walled = false;
        self.kit = None;
        self.subsurface_uses_diffuse = true;
        self.cover = Some(Cover::none());
        self.alone = true;
    }
    /// Notes a layer of coverage `c` over the graphs here.
    pub(super) fn cover_graph(&mut self, c: &Expr, material: bool) {
        if let Some(cover) = &mut self.cover {
            cover.any = over(&cover.any, c);
            if material {
                cover.materials = over(&cover.materials, c);
            }
        }
    }
    /// Keeps a graph's reflection as it is when a Material above brings a
    /// shading model that reads Specular Amount differently (SPA-01).
    pub(super) fn rescale_specular(&mut self, model: ShadingModel) {
        if !self.alone || model == self.shading_model {
            return;
        }
        let before = self.specular_scale();
        self.shading_model = model;
        let scale = before / self.specular_scale();
        let amount = &mut self.channels[Ch::SpecularAmount as usize];
        let own = std::mem::replace(amount, Expr::scalar(0.));
        *amount = Expr::times(own, Expr::scalar(scale));
    }
    /// A group's Scale `k` on distance `ch`: a graph's own distances aren't
    /// scaled, only what Materials above it brought.
    pub(super) fn material_scale(&self, ch: Ch, k: f64) -> Expr {
        let of_material = matches!(ch, Ch::AbsorptionDistance | Ch::SubsurfaceDistance);
        match &self.cover {
            Some(cover) if self.alone && of_material => Expr::mix(
                Mix::Blend,
                cover.materials.clone(),
                Expr::scalar(1.),
                Expr::scalar(k),
            ),
            _ => Expr::scalar(k),
        }
    }
    /// Takes over the graphs of `inner`, what a group of coverage `c`
    /// folded to. `alone`: the group holds the graph this fold looks at.
    pub(super) fn take_graphs(&mut self, inner: &mut Surface, c: &Expr, alone: bool) {
        if alone {
            self.alone = true;
            self.cover = inner.cover.take();
            return;
        }
        let was = self.node.as_ref().map(|n| n.layer);
        let top = inner.node.as_ref().map(|n| n.layer);
        let mut shown: Vec<NodeUse> = self.under.drain(..).chain(self.node.take()).collect();
        for mut n in inner.under.drain(..).chain(inner.node.take()) {
            // From below the group: the group's layers may drive its
            // inputs, and blend by the group too.
            if let Some(outer) = shown.iter_mut().find(|o| o.layer == n.layer) {
                outer.blend_drivers(n, c);
                continue;
            }
            // Inside the group: covered by it like any channel.
            n.coverage = Expr::times(n.coverage, c.clone());
            if n.coverage == Expr::scalar(1.) {
                shown.clear();
            }
            if n.coverage != Expr::scalar(0.) {
                shown.push(n);
            }
        }
        self.node = shown.pop();
        self.under = shown;
        let now = self.node.as_ref().map(|n| n.layer);
        if now == was {
            // In a fold of one graph both are none, and the group blends
            // over that graph.
            if top == was
                && let (Some(outer), Some(inner)) = (&self.cover, &inner.cover)
            {
                self.cover = Some(outer.blend(inner, c));
            }
        } else {
            self.cover = inner.cover.take();
        }
    }
}

impl NodeUse {
    /// Blends the drivers `inner` has for this graph's inputs over the ones
    /// here by a group's coverage `c`.
    fn blend_drivers(&mut self, inner: NodeUse, c: &Expr) {
        for (name, e) in inner.drivers {
            let under = self.driver(&name).cloned();
            let under = under.unwrap_or_else(|| {
                let v = self.values.get(&name).cloned().unwrap_or_default();
                if v.len() >= 3 {
                    Expr::Const([v[0], v[1], v[2]])
                } else {
                    Expr::scalar(v.first().copied().unwrap_or(0.))
                }
            });
            let value = blend(BlendMode::Normal, under, e, c.clone());
            self.drivers.retain(|(x, _)| *x != name);
            self.drivers.push((name, value));
        }
    }
}
