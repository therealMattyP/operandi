//! Rebuilding shader expressions with some of their parts replaced.
use super::*;

impl Expr {
    /// This value with every part `change` gives a replacement for replaced,
    /// from the outside in. A replacement goes in as it is; a part it gives
    /// `None` for is kept and its own inputs are walked the same way.
    ///
    /// Nothing is folded or tidied, so a value nothing changes in comes back
    /// equal, and tables behind an `Arc` stay shared. Graph layers' sums
    /// ([`Expr::Func`]) and nodes ([`Expr::Nodes`]) are offered whole and
    /// not walked into: their nodes are what they render through. Only the
    /// tree's own values that feed a graph's nodes are walked.
    pub fn map(&self, change: &mut dyn FnMut(&Expr) -> Option<Expr>) -> Expr {
        if let Some(new) = change(self) {
            return new;
        }
        let mut walk = |e: &Expr| Box::new(e.map(change));
        match self {
            Expr::Const(_)
            | Expr::Locator(_)
            | Expr::Normal(_)
            | Expr::MeshUv { .. }
            | Expr::Geometry(_)
            | Expr::DistanceTo(_)
            | Expr::LocatorIncidence(_)
            | Expr::Occlusion { .. }
            | Expr::Attribute { .. }
            | Expr::Func(_) => self.clone(),
            Expr::Nodes(n) => {
                let drivers: Vec<Expr> = n.drivers.iter().map(|e| *walk(e)).collect();
                if drivers == n.drivers {
                    self.clone()
                } else {
                    Expr::Nodes(std::sync::Arc::new(n.with_drivers(drivers)))
                }
            }
            Expr::ImageColor(l) => Expr::ImageColor(Box::new(l.with_vector(*walk(&l.vector)))),
            Expr::ImageAlpha(l) => Expr::ImageAlpha(Box::new(l.with_vector(*walk(&l.vector)))),
            Expr::Pattern(l) => Expr::Pattern(Box::new(l.with_vector(*walk(&l.vector)))),
            Expr::CellRandom(l) => Expr::CellRandom(Box::new(l.with_vector(*walk(&l.vector)))),
            Expr::Planar { .. }
            | Expr::Wrap { .. }
            | Expr::Probe { .. }
            | Expr::FaceWeight { .. }
            | Expr::Facing(..)
            | Expr::Falloff { .. }
            | Expr::Tile(..)
            | Expr::Inside(..) => self.map_placement(&mut walk),
            Expr::BiasGain(a, bias, gain) => Expr::BiasGain(walk(a), *bias, *gain),
            Expr::HsvVary {
                color,
                random,
                amounts,
            } => Expr::HsvVary {
                color: walk(color),
                random: walk(random),
                amounts: *amounts,
            },
            Expr::Luma(a) => Expr::Luma(walk(a)),
            Expr::Channel(a, k) => Expr::Channel(walk(a), *k),
            Expr::Gamma(a, power) => Expr::Gamma(walk(a), *power),
            Expr::Mix { mode, fac, a, b } => Expr::Mix {
                mode: *mode,
                fac: walk(fac),
                a: walk(a),
                b: walk(b),
            },
            Expr::Hsv {
                of,
                hue_scale,
                hue_shift,
                saturation_scale,
            } => Expr::Hsv {
                of: walk(of),
                hue_scale: *hue_scale,
                hue_shift: *hue_shift,
                saturation_scale: *saturation_scale,
            },
            Expr::Ramp {
                input,
                lo,
                hi,
                stops,
                alpha,
            } => Expr::Ramp {
                input: walk(input),
                lo: *lo,
                hi: *hi,
                stops: stops.clone(),
                alpha: *alpha,
            },
            Expr::Dots { of, field } => Expr::Dots {
                of: walk(of),
                field: field.clone(),
            },
        }
    }

    /// [`Self::map`] for where a texture is looked up.
    fn map_placement(&self, walk: &mut dyn FnMut(&Expr) -> Box<Expr>) -> Expr {
        match self {
            Expr::Planar {
                of,
                axis,
                centre,
                repeat,
                mirror,
            } => Expr::Planar {
                of: walk(of),
                axis: *axis,
                centre: *centre,
                repeat: *repeat,
                mirror: *mirror,
            },
            Expr::Wrap {
                of,
                axis,
                spherical,
                centre,
                repeat,
            } => Expr::Wrap {
                of: walk(of),
                axis: *axis,
                spherical: *spherical,
                centre: *centre,
                repeat: *repeat,
            },
            Expr::Probe { of, axis, repeat } => Expr::Probe {
                of: walk(of),
                axis: *axis,
                repeat: *repeat,
            },
            Expr::FaceWeight { normal, face, kind } => Expr::FaceWeight {
                normal: walk(normal),
                face: *face,
                kind: *kind,
            },
            Expr::Facing(normal, axis) => Expr::Facing(walk(normal), *axis),
            Expr::Falloff { of, kind, amount } => Expr::Falloff {
                of: walk(of),
                kind: *kind,
                amount: *amount,
            },
            Expr::Tile(of, tiling) => Expr::Tile(walk(of), *tiling),
            Expr::Inside(of, clip) => Expr::Inside(walk(of), *clip),
            _ => unreachable!("map sends placements only"),
        }
    }
}

impl ImageLookup {
    /// The same picture read at `vector`.
    fn with_vector(&self, vector: Expr) -> Self {
        Self {
            vector,
            ..self.clone()
        }
    }
}

impl PatternLookup {
    /// The same pattern read at `vector`.
    fn with_vector(&self, vector: Expr) -> Self {
        Self {
            vector,
            ..self.clone()
        }
    }
}

impl Principled {
    /// This surface with every value it holds put through `change`: the
    /// inputs, the relief, the see-through part, a Node Material layer's
    /// coverage and drivers, what feeds the graphs layers cover, and the
    /// material values, in the order the renderer reads them.
    pub fn map_values(&self, change: &mut dyn FnMut(&Expr) -> Expr) -> Principled {
        let inputs = self.inputs.iter().map(|(i, e)| (*i, change(e))).collect();
        let bump = self.bump.as_ref().map(&mut *change);
        let normal_map = self.normal_map.as_ref().map(&mut *change);
        let displacement = self.displacement.as_ref().map(&mut *change);
        let see_through = self.see_through.as_ref().map(|s| SeeThrough {
            kind: s.kind,
            amount: change(&s.amount),
            color: change(&s.color),
            ior: change(&s.ior),
            roughness: change(&s.roughness),
        });
        let node = self.node.as_ref().map(|n| {
            let drivers = (n.drivers.iter()).map(|(name, e)| (name.clone(), change(e)));
            NodeUse {
                drivers: drivers.collect(),
                coverage: change(&n.coverage),
                layer: n.layer,
                graph: n.graph,
                values: n.values.clone(),
            }
        });
        let stack = self.stack.as_ref().map(|s| {
            let drivers = s.drivers.iter().map(|(e, colour)| (change(e), *colour));
            std::sync::Arc::new(GraphStack {
                drivers: drivers.collect(),
                coverage: change(&s.coverage),
                flat: s.flat.clone(),
            })
        });
        let kit = self.kit.as_ref().map(|k| {
            std::sync::Arc::new(KitShader {
                inputs: k.inputs.iter().map(|(p, e)| (*p, change(e))).collect(),
                ..(**k).clone()
            })
        });
        let values = self.values.iter().map(|(v, e)| (*v, change(e))).collect();
        Principled {
            inputs,
            bump,
            normal_map,
            displacement,
            see_through,
            node,
            stack,
            kit,
            values,
            shader: self.shader.clone(),
            ..*self
        }
    }
}

impl Surface {
    /// This surface with every picture it reads named by `id_of`, given the
    /// picture's id and whether the read is a number (a number effect, a
    /// mask, a normal map: data) rather than a colour. Renders tell the
    /// two apart the same way (`operandi-cycles` `emit`); the viewport
    /// takes the pixels as numbers or colours by it.
    ///
    /// Graph layers' own pictures ([`Expr::Func`]) are left alone, and so
    /// is what only renders read (`stack`, `baked`).
    pub fn with_image_ids(mut self, id_of: &dyn Fn(u64, bool) -> u64) -> Surface {
        let named = |e: &mut Expr, number: bool| {
            let mut images = Vec::new();
            e.images(&mut images);
            if !images.is_empty() {
                *e = with_ids(e, number, id_of);
            }
        };
        for (ch, e) in Ch::ALL.iter().zip(&mut self.channels) {
            named(e, !ch.is_color() || *ch == Ch::NormalMap);
        }
        if let Some(mask) = &mut self.shader_mask {
            named(mask, true);
        }
        if let Some(cover) = &mut self.cover {
            named(&mut cover.any, true);
            named(&mut cover.materials, true);
        }
        for n in self.under.iter_mut().chain(&mut self.node) {
            named(&mut n.coverage, true);
            // A number a layer drives comes through Luma.
            for (_, e) in &mut n.drivers {
                named(e, false);
            }
        }
        self
    }
}

/// `e` with its pictures' ids from `id_of`. What comes through a Luma is a
/// number whatever `e` drives: a mask or an amount folded into a colour.
fn with_ids(e: &Expr, number: bool, id_of: &dyn Fn(u64, bool) -> u64) -> Expr {
    let renamed = |l: &ImageLookup| {
        Box::new(ImageLookup {
            image: id_of(l.image, number),
            vector: with_ids(&l.vector, number, id_of),
            ..l.clone()
        })
    };
    e.map(&mut |part| match part {
        Expr::Luma(a) if !number => Some(Expr::Luma(Box::new(with_ids(a, true, id_of)))),
        Expr::ImageColor(l) => Some(Expr::ImageColor(renamed(l))),
        Expr::ImageAlpha(l) => Some(Expr::ImageAlpha(renamed(l))),
        _ => None,
    })
}
