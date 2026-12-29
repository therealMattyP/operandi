//! The plain value of one texture effect, as a texture bake reads it
//! (render/bake_items/textures.rs; research TBE-01..04): what the material
//! and the layers under the baked texture give for it, before any light.
//!
//! The renderer hands it over in the place of a material value output, so
//! the bake asks for that output and gets this instead.
use super::{Ch, Context};
use crate::material_values::MaterialValue;
use crate::shader_tree::{Node, NodeId, NodeKind, ShaderTree, TextureEffect};

/// What a texture is baked for. Set on it (`LayerExtras::baked`), in the
/// bake's own copy of the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BakedLayer {
    /// The plain value of its effect.
    Value(BakedValue),
    /// The shape of the surface (TBE-10): its normals, or with a value its
    /// Displacement layers.
    Relief(Option<BakedValue>),
}

/// The channel a value bake takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakedValue(pub Ch);

impl BakedValue {
    /// `None` for effects that give the surface no plain value.
    pub fn new(effect: TextureEffect) -> Option<Self> {
        Ch::of_effect(effect).map(Self)
    }

    /// The material value whose place this takes: one with as many numbers.
    pub fn place(self) -> MaterialValue {
        match self.0.is_color() {
            true => MaterialValue::DiffuseCoefficient,
            false => MaterialValue::DriverA,
        }
    }
}

impl ShaderTree {
    /// The value this copy of the tree is baked for, if it is for one.
    pub fn baked_value(&self) -> Option<BakedValue> {
        self.nodes.iter().find_map(|n| match n.extras.baked? {
            BakedLayer::Value(value) => Some(value),
            BakedLayer::Relief(value) => value,
        })
    }

    /// The layers a bake leaves out in `ctx`: where the baked texture
    /// reaches the surface, it and what lies above it in the tree
    /// (TBE-04, TBE-07, TBE-10). The groups around it stay, and Shaders and
    /// Render Outputs, which have no value of their own.
    pub(super) fn over_baked(&self, ctx: &Context) -> Vec<NodeId> {
        // More than one when it sits in a Library group used twice.
        let reaches = |id: &NodeId| self.layer_applies(*id, ctx);
        let marked = self.nodes.iter().filter(|n| n.extras.baked.is_some());
        let baked: Vec<_> = marked.filter(|n| reaches(&n.id)).collect();
        let Some(first) = baked.first() else {
            return Vec::new();
        };
        let relief = matches!(first.extras.baked, Some(BakedLayer::Relief(_)));
        // A Material has no relief, but its smoothing counts anywhere.
        let has_value = |kind: &NodeKind| match kind {
            NodeKind::Shader(_) | NodeKind::RenderOutput(_) => false,
            NodeKind::Material(_) => !relief,
            _ => true,
        };
        let around = |id: NodeId| {
            let holds = |b: NodeId| b != id && self.is_within(b, id);
            baked.iter().any(|b| holds(b.id))
        };
        let rows = self.rows(&|_| false);
        let is_baked = |id: NodeId| baked.iter().any(|b| b.id == id);
        let lowest = rows.iter().rposition(|(n, _)| is_baked(n.id));
        let above = rows.iter().take(lowest.map_or(0, |at| at + 1));
        let mut left_out: Vec<NodeId> = above
            .filter(|(n, _)| has_value(&n.kind) && !around(n.id))
            .map(|(n, _)| n.id)
            .collect();
        if relief {
            left_out.extend(self.relief_under_material(ctx));
        }
        left_out
    }

    /// The bump, normal and displacement layers below the Material that
    /// shows in `ctx`: a bake doesn't see those (TBE-10).
    fn relief_under_material(&self, ctx: &Context) -> Vec<NodeId> {
        let hidden = self.above_winning_shader(ctx);
        let rows = self.rows(&|_| false);
        let shows = |n: &Node| {
            matches!(n.kind, NodeKind::Material(_))
                && !hidden.contains(&n.id)
                && self.layer_reaches(n.id, ctx)
        };
        let is_relief = |kind: &NodeKind| match kind {
            NodeKind::Texture(t) => matches!(
                t.effect,
                TextureEffect::Bump
                    | TextureEffect::Normal
                    | TextureEffect::ObjectNormal
                    | TextureEffect::Displacement
            ),
            _ => false,
        };
        let below = rows.iter().skip_while(|(n, _)| !shows(n));
        below
            .filter(|(n, _)| is_relief(&n.kind))
            .map(|(n, _)| n.id)
            .collect()
    }
}
