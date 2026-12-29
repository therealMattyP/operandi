//! Stitch Holes (Stitch Mesh spec STM-14): a small soft dot at both ends
//! of every stitch, pressed into (or darkening) the surfaces they lie on.
//!
//! They are a texture layer above the Base Material whose dots are the
//! stitches' ends, worked out live from the Stitch Generator: each dot is a
//! ball in space (`materials::dot_field`), so any surface with that
//! material passing through one gets a spot, and none needs UVs.
//! `stitchPtGen.addEyes` adds the layer and `remEyes` takes it off; its
//! Opacity, Effect and Hole Size are the layer's own.
use super::stitch::{EndsKey, ends, ends_key};
use super::stitch_item::stitch_of;
use crate::materials::dot_field::DotField;
use crate::shader_eval::Expr;
use crate::shader_tree::{
    BlendMode, Layer, Node, NodeId, NodeKind, Projection, ShaderTree, TextureEffect, TextureLayer,
    TextureSource,
};
use crate::texture_locator::{LocatorFrame, TextureLocator};
use crate::{Result, Scene};
use glam::DMat4;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// STM-14's defaults: metres across, and the layer's opacity.
pub const DEFAULT_SIZE: f64 = 0.001;
pub const DEFAULT_OPACITY: f64 = 0.02;
/// What the holes can change (STM-14), the first by default.
pub const EFFECTS: [TextureEffect; 3] = [
    TextureEffect::Bump,
    TextureEffect::DiffuseAmount,
    TextureEffect::Displacement,
];
/// Stitch Generators on one curve mesh whose dots are remembered.
const KEPT: usize = 8;

/// The Stitch Holes texture's own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StitchHoles {
    /// The Stitch Generator whose stitches make the holes.
    pub stitch: u64,
    /// Metres across.
    pub size: f64,
}

impl StitchHoles {
    pub fn defaults(&self) -> Self {
        Self {
            size: DEFAULT_SIZE,
            ..self.clone()
        }
    }
    /// How strong the holes are at the shading point; `None` while the
    /// stitches make none.
    pub(crate) fn strength(&self, frames: &[LocatorFrame]) -> Option<Expr> {
        let mine = |f: &&LocatorFrame| {
            f.id == self.stitch && f.dots.as_ref().is_some_and(|d| d.radius() == self.radius())
        };
        let frame = frames.iter().find(mine)?;
        let rows = frame.world_to_locator.transpose().to_cols_array();
        let mut world = [0.; 12];
        world.copy_from_slice(&rows[..12]);
        Some(Expr::Dots {
            of: Box::new(Expr::Locator(Box::new(world))),
            field: frame.dots.clone()?,
        })
    }
    fn radius(&self) -> f64 {
        self.size / 2.
    }
}

/// The tree's Stitch Holes layers.
pub fn layers(tree: &ShaderTree) -> Vec<(NodeId, &StitchHoles)> {
    (tree.nodes.iter())
        .filter_map(|n| match &n.kind {
            NodeKind::Texture(TextureLayer {
                source: TextureSource::StitchHoles(h),
                ..
            }) => Some((n.id, h)),
            _ => None,
        })
        .collect()
}

/// The layer of generator `id`'s holes, the first when there are several.
pub fn layer_of(scene: &Scene, id: u64) -> Option<&Node> {
    let (node, _) = layers(&scene.shader_tree)
        .into_iter()
        .find(|(_, h)| h.stitch == id)?;
    scene.shader_tree.get(node)
}

/// The dots of every Stitch Holes layer, as `Scene::locator_frames` hands
/// them to whatever shades a surface: they lie in the world, whichever
/// item the surface is of.
pub(crate) fn frames(scene: &Scene) -> Vec<LocatorFrame> {
    let mut out: Vec<LocatorFrame> = Vec::new();
    for (_, holes) in layers(&scene.shader_tree) {
        let Some(dots) = field(scene, holes) else {
            continue;
        };
        if out.iter().any(|f| f.dots.as_ref() == Some(&dots)) {
            continue;
        }
        let place = TextureLocator::new(Projection::Solid);
        out.push(LocatorFrame {
            dots: Some(dots),
            ..LocatorFrame::unplaced(holes.stitch, place)
        });
    }
    out
}

struct Known {
    key: EndsKey,
    /// Where the Instancer puts the stitches (its own move included).
    moved: DMat4,
    size: f64,
    field: Option<Arc<DotField>>,
}

/// The dots of `holes`, remembered with the curve mesh: every item's
/// shading asks for them, and they change only with the stitches.
fn field(scene: &Scene, holes: &StitchHoles) -> Option<Arc<DotField>> {
    #[derive(Default)]
    struct Fields(Mutex<Vec<Known>>);
    let g = scene.item(holes.stitch)?.generator.as_deref()?;
    let key = ends_key(scene, g)?;
    let instancer = super::stitch_item::instancers(scene, holes.stitch);
    let moved = instancer.first().map_or(DMat4::IDENTITY, |&rep| {
        super::replica_carry::points_world(scene, rep, DMat4::IDENTITY)
    });
    let memo = (scene.item(g.source)?.mesh.shared()).derived(|_| Fields::default());
    let mut kept = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    let same = |k: &Known| k.size == holes.size && k.moved == moved && k.key == key;
    if let Some(known) = kept.iter().find(|k| same(k)) {
        return known.field.clone();
    }
    let ends = ends(scene, g)
        .into_iter()
        .map(|p| moved.transform_point3(p));
    let field = DotField::new(ends, holes.radius()).map(Arc::new);
    if kept.len() == KEPT {
        kept.remove(0);
    }
    kept.push(Known {
        key,
        moved,
        size: holes.size,
        field: field.clone(),
    });
    field
}

/// Adds generator `id`'s holes: a layer just above the Base Material, or at
/// the bottom when there is none.
pub(super) fn add(scene: &mut Scene, id: u64) -> Result<()> {
    if stitch_of(scene, id).is_none() {
        return Err("Select a Stitch Generator or its Instancer".into());
    }
    if layer_of(scene, id).is_some() {
        return Err("These stitches already have holes".into());
    }
    let tree = &mut scene.shader_tree;
    let base = (tree.nodes.iter())
        .rposition(|n| n.parent.is_none() && matches!(n.kind, NodeKind::Material(_)));
    let node = Node {
        id: tree.next_id,
        parent: None,
        name: tree.unique_name("Stitch Holes"),
        layer: Layer {
            blend: BlendMode::Subtract,
            opacity: DEFAULT_OPACITY,
            ..Layer::default()
        },
        kind: NodeKind::Texture(TextureLayer {
            source: TextureSource::StitchHoles(StitchHoles {
                stitch: id,
                size: DEFAULT_SIZE,
            }),
            effect: EFFECTS[0],
            locator: None,
            legacy_projection: None,
            legacy_axis: None,
            ignore_scale_group: false,
            node_input: None,
        }),
        extras: Default::default(),
    };
    tree.next_id += 1;
    let at = base.unwrap_or(tree.nodes.len());
    tree.nodes.insert(at, node);
    tree.validate()
}

/// Takes generator `id`'s holes off again.
pub(super) fn remove(scene: &mut Scene, id: u64) -> Result<()> {
    let gone: Vec<NodeId> = layers(&scene.shader_tree)
        .into_iter()
        .filter(|(_, h)| h.stitch == id)
        .map(|(node, _)| node)
        .collect();
    if gone.is_empty() {
        return Err("These stitches have no holes".into());
    }
    scene.shader_tree.remove(&gone)
}
