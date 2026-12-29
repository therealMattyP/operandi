//! What a Replicator's copy reads from its own point: each copy of a point
//! cloud's points takes the values the point carries in its vertex maps
//! (a simulated point's values, `physics_point_values::value_maps`, or a
//! weight map painted on a mesh's points). A render shades a copy whose
//! material reads weight map `heat` by its point's `heat` (PHYS-Q74,
//! provisional): the prototype has no such map of its own.
use crate::Scene;
use crate::replicator::{copy_replicator, point_ids};
use std::collections::HashMap;

/// For each Replicator of a scene, which point each instance id is
/// (`replicator::point_ids`), built once for many copies.
#[derive(Default)]
pub struct CopyPoints {
    by_replicator: HashMap<u64, Points>,
}

struct Points {
    source: u64,
    vertex: HashMap<u64, u32>,
}

impl CopyPoints {
    /// Every Replicator's points in `scene` (evaluated, as rendered).
    pub fn of(scene: &Scene) -> Self {
        let by_replicator = (scene.items.iter())
            .filter_map(|i| {
                let source = i.replicator.as_deref()?.point_source;
                let mesh = &scene.item(source)?.mesh;
                let a = &mesh.attributes;
                if a.typed_maps.is_empty() && a.point_weights.is_empty() {
                    return None;
                }
                let vertex = (point_ids(mesh).into_iter().enumerate())
                    .map(|(v, id)| (id, v as u32))
                    .collect();
                Some((i.id, Points { source, vertex }))
            })
            .collect();
        Self { by_replicator }
    }

    /// Whether copy `shown` stands on a point cloud with vertex maps.
    pub fn reads(&self, shown: u64) -> bool {
        copy_replicator(shown).is_some_and(|rep| self.by_replicator.contains_key(&rep))
    }

    /// The first number of vertex map `map` at the point that copy `shown`
    /// stands on; `None` for an item that isn't a copy of a point, or a
    /// point without the map.
    pub fn value(&self, scene: &Scene, shown: u64, map: &str) -> Option<f64> {
        let points = self.by_replicator.get(&copy_replicator(shown)?)?;
        let (instance, _) = scene.items.replica_identity(shown)?;
        let vertex = points.vertex.get(&instance?)?;
        let a = &scene.item(points.source)?.mesh.attributes;
        match a.typed_maps.get(map) {
            Some(typed) => typed.points.get(vertex)?.first().copied(),
            None => a.point_weights.get(map)?.get(vertex).copied(),
        }
    }
}
