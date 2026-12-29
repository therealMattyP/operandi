//! glTF morph target weights as Morph Influences (GLM-02): a mesh's
//! default weights (the node's `weights`, else the mesh's) become one
//! Morph Influence per target at that Strength, and an animation channel
//! with path `weights` becomes keys on those Strengths.
use super::Reader;
use crate::Result;
use crate::anim_curve::Key;
use crate::interchange::morph_io::{self, KeyShape, RawInfluence};
use crate::scene_items::vertex_map_order;
use crate::statistics::MapKind;
use gltf::animation::util::ReadOutputs;
use gltf::animation::{Interpolation, Property};
use std::collections::{BTreeSet, HashMap};

/// Per node: Strength keys per morph target.
type NodeKeys = HashMap<usize, Vec<Vec<Key>>>;

impl Reader<'_> {
    /// Adds the Morph Influences for every mesh item built from the file.
    /// `seen` are the nodes placed in the scene: the first one showing a
    /// mesh decides its weights (copies share the mesh and its Stack).
    pub(super) fn morph_weights(&mut self, seen: &BTreeSet<usize>) -> Result<()> {
        let mut keys = self.weight_keys();
        let mut done: HashMap<usize, usize> = HashMap::new();
        let document = self.document;
        for node in document.nodes().filter(|n| seen.contains(&n.index())) {
            let Some(mesh) = node.mesh() else {
                continue;
            };
            let Some(&item) = self.built.get(&mesh.index()) else {
                continue;
            };
            if let Some(&first) = done.get(&mesh.index()) {
                let first_weights = document.nodes().nth(first).and_then(|n| n.weights());
                if node.weights() != first_weights || keys.contains_key(&node.index()) {
                    self.notes.insert(format!(
                        "{}: copies with their own morph weights use the first copy's Morph Influences",
                        mesh.name().unwrap_or("glTF mesh")
                    ));
                }
                continue;
            }
            done.insert(mesh.index(), node.index());
            let defaults = node.weights().or(mesh.weights());
            self.add_weights(item, defaults, keys.remove(&node.index()))?;
        }
        for mesh in document.meshes().filter(|m| !done.contains_key(&m.index())) {
            if let Some(&item) = self.built.get(&mesh.index()) {
                self.add_weights(item, mesh.weights(), None)?;
            }
        }
        Ok(())
    }

    /// One Morph Influence per target of `item`'s mesh, when the file gives
    /// default weights or keys (glTF's own default is 0).
    fn add_weights(
        &mut self,
        item: u64,
        defaults: Option<&[f32]>,
        keys: Option<Vec<Vec<Key>>>,
    ) -> Result<()> {
        if defaults.is_none() && keys.is_none() {
            return Ok(());
        }
        let count = (self.scene.item(item)).map_or(0, |i| {
            vertex_map_order::ordered(&i.mesh, MapKind::Morph).len()
        });
        let mut keys = keys.unwrap_or_default();
        let influences: Vec<RawInfluence> = (0..count)
            .map(|t| RawInfluence {
                morph: t,
                label: None,
                strength: defaults
                    .and_then(|w| w.get(t))
                    .map_or(0.0, |&w| f64::from(w)),
                keys: keys.get_mut(t).map(std::mem::take).unwrap_or_default(),
            })
            .collect();
        morph_io::add_influences(&mut self.scene, item, &influences)
    }

    /// The `weights` animation channels' keys by node. glTF clips are
    /// separate animations; the timeline takes the first one that moves a
    /// node's weights and the notes name the rest.
    fn weight_keys(&mut self) -> NodeKeys {
        let mut out = NodeKeys::new();
        for animation in self.document.animations() {
            for channel in animation.channels() {
                if channel.target().property() != Property::MorphTargetWeights {
                    continue;
                }
                let node = channel.target().node().index();
                if out.contains_key(&node) {
                    self.notes.insert(
                        "glTF morph weights from a second animation not imported; the first one's keys came in".into(),
                    );
                    continue;
                }
                let buffers = self.buffers;
                let reader = channel.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
                let inputs: Vec<f32> = reader
                    .read_inputs()
                    .map(Iterator::collect)
                    .unwrap_or_default();
                let Some(ReadOutputs::MorphTargetWeights(w)) = reader.read_outputs() else {
                    continue;
                };
                let outputs: Vec<f32> = w.into_f32().collect();
                let interpolation = channel.sampler().interpolation();
                if interpolation == Interpolation::CubicSpline {
                    self.notes.insert(
                        "glTF morph weight key handles not read; curved keys came in as Smooth Flat".into(),
                    );
                }
                out.insert(node, target_keys(&inputs, &outputs, interpolation));
            }
        }
        out
    }
}

/// Keys per target from a sampler's times and weights. A cubic spline
/// key holds (in-tangents, values, out-tangents), each one per target.
fn target_keys(inputs: &[f32], outputs: &[f32], interpolation: Interpolation) -> Vec<Vec<Key>> {
    let (per, value_at, shape) = match interpolation {
        Interpolation::Linear => (1, 0, KeyShape::Linear),
        Interpolation::Step => (1, 0, KeyShape::Stepped),
        Interpolation::CubicSpline => (3, 1, KeyShape::Smooth),
    };
    let n = inputs.len();
    if n == 0 || !outputs.len().is_multiple_of(n * per) {
        return Vec::new();
    }
    let targets = outputs.len() / (n * per);
    (0..targets)
        .map(|t| {
            let points: Vec<(f64, f64, KeyShape)> = (0..n)
                .map(|k| {
                    let v = outputs[(k * per + value_at) * targets + t];
                    (f64::from(inputs[k]), f64::from(v), shape)
                })
                .collect();
            morph_io::keys_from(&points)
        })
        .collect()
}
