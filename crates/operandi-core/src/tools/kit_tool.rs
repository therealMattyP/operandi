//! Host tool descriptions for dynamic API 4 tools (UIC-77).
pub use crate::geometry::kit_raycast::{
    FaceFilter, FaceHit, TRIANGLE_HIT_LEAST, WorldRay, triangle_distance,
};
use crate::{Item, Mode, Scene, Selection, geometry::kit_raycast::cast_mesh};
use operandi_kit_api::identity::{Element, ElementKind, HandleId, SurfaceId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Start {
    Live,
    OnClick,
}

#[derive(Clone, Debug)]
pub struct ToolDescription {
    pub start: Start,
    /// Empty means any selection mode.
    pub modes: Vec<Mode>,
    pub needs_selection: bool,
    pub handles: Vec<HandleId>,
}

impl ToolDescription {
    pub fn accepts(&self, selection: &Selection) -> bool {
        (self.modes.is_empty() || self.modes.contains(&selection.mode))
            && (!self.needs_selection || has_selection(selection))
    }
}

fn has_selection(selection: &Selection) -> bool {
    let primary_count = match selection.mode {
        Mode::Vertex => selection.vertices.len(),
        Mode::Edge => selection.edges.len(),
        Mode::Polygon => selection.faces.len(),
        Mode::Item | Mode::Pivot | Mode::Center => {
            return selection.item.is_some() || !selection.also.is_empty();
        }
    };
    primary_count > 0
        || selection
            .others
            .values()
            .any(|s| s.count(selection.mode) > 0)
}

/// Trace polygon cages in the supplied scene snapshot without a viewport.
/// Use the host's component visibility mask for items with hidden elements.
pub fn raycast(
    scene: &Scene,
    ray: WorldRay,
    filter: FaceFilter<'_>,
    hidden_faces: impl Fn(&Item) -> Vec<bool>,
) -> Option<FaceHit> {
    let shown = scene.shown_to_pick();
    let mut nearest = None;
    for item in scene
        .items
        .iter()
        .filter(|item| shown.has(item) && filter.allows(item.id, item.is_viewport_selectable()))
    {
        let Ok(matrix) = scene.world_matrix(item.id) else {
            continue;
        };
        let mask = if item.elements.hidden.is_empty() {
            Vec::new()
        } else {
            hidden_faces(item)
        };
        cast_mesh(&item.mesh, item.id, matrix, &mask, ray, &mut nearest);
    }
    nearest
}

/// Check a host-resolved source just before staging an edit. The caller
/// also checks the document and revision carried by the request.
pub fn source_is_current(scene: &Scene, surface: SurfaceId, element: Element) -> bool {
    element.basis.surface == surface
        && element.kind == ElementKind::Polygon
        && scene.item(element.basis.item.0).is_some_and(|item| {
            item.mesh.stamp() == element.basis.topology.0
                && (element.index as usize) < item.mesh.polygon_count()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn loom_headless_honors_distance_interval_and_stable_item_ties() {
        let mut scene = Scene::default();
        for y in [0., 0., -2.] {
            scene.new_mesh().unwrap();
            let item = scene.active_mut().unwrap();
            item.mesh = crate::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
                .unwrap()
                .into();
            item.transform.translation.y = y;
        }
        let first = scene.items[0].id;
        let far = scene.items[2].id;
        let ray = |near, far| WorldRay::new(DVec3::Y * 5., -DVec3::Y, near, far).unwrap();
        assert_eq!(
            raycast(&scene, ray(0., 10.), FaceFilter::default(), |_| Vec::new())
                .unwrap()
                .item,
            first
        );
        assert_eq!(
            raycast(&scene, ray(5., 10.), FaceFilter::default(), |_| Vec::new())
                .unwrap()
                .item,
            far
        );
        assert!(raycast(&scene, ray(0., 4.), FaceFilter::default(), |_| Vec::new()).is_none());
        assert!(WorldRay::new(DVec3::ZERO, DVec3::Y * 2., 0., 1.).is_none());
        assert!(WorldRay::new(DVec3::ZERO, DVec3::Y, 0., f64::INFINITY).is_none());
    }
}
