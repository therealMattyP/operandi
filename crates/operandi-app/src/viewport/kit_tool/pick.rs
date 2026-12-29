//! View-local API 4 face picks from the camera captured with the event.
use crate::{Camera, Operandi, Pos2, Rect, Scene, camera, picking::Surface};
use operandi_core::Item;
use operandi_core::kit_tool::{FaceFilter, WorldRay};
use operandi_kit_api::{
    identity::{SnapshotBasis, SurfaceId, ViewInstance},
    interaction::Pick,
};
use std::sync::Arc;

/// f32 projection can put a handle microscopically behind its own face.
const DEPTH_SLOP_METRES: f64 = 1e-5;

impl Operandi {
    pub(crate) fn kit_pick_surface(&self) -> Option<Arc<Surface>> {
        (!self.surface_cache.hover_waits(&self.editor.scene)).then(|| self.pick_surface())
    }
}

/// The item whose polygon numbers a surface with `stamp` has: none for a
/// surface that isn't an item's mesh as it is.
pub(crate) fn source_of(document: &Scene, hit: u64, stamp: u64) -> Option<&Item> {
    document
        .item(document.instance_source(hit).unwrap_or(hit))
        .filter(|item| {
            item.mesh.stamp() == stamp
                && !item.is_static_mesh()
                && !operandi_core::subdivision::slot_has_smooth(&item.mesh)
        })
}

pub(crate) struct ViewSample<'a> {
    pub basis: SnapshotBasis,
    pub view: ViewInstance,
    pub camera: &'a Camera,
    pub rect: Rect,
    pub document: &'a Scene,
    /// The host assigns a fresh ID for a new pick snapshot.
    pub surface_id: SurfaceId,
    /// Absent while the viewport surface is warming.
    pub surface: Option<&'a Surface>,
}

impl ViewSample<'_> {
    pub(crate) fn local(&self, point: Pos2) -> [f64; 2] {
        let offset = point - self.rect.min;
        [f64::from(offset.x), f64::from(offset.y)]
    }

    pub(crate) fn pick(&self, point: Pos2, filter: FaceFilter<'_>) -> Pick {
        let Some(ray) = self.ray(point) else {
            return Pick::Miss;
        };
        let Some(surface) = self.surface else {
            return Pick::Pending;
        };
        let Some((hit, stamp)) = surface.kit_face(self.document, ray, filter) else {
            return Pick::Miss;
        };
        let source = source_of(self.document, hit.item, stamp);
        hit.to_pick(
            ray,
            self.surface_id,
            stamp,
            source.map(|item| (item.id, item.mesh.stamp())),
        )
    }

    pub(crate) fn visible(&self, point: Pos2, depth: f64) -> bool {
        match self.pick(point, FaceFilter::default()) {
            Pick::Miss => true,
            Pick::Pending => false,
            Pick::Hit { position, .. } => {
                let (eye, _, _, forward) = self.camera.basis();
                (glam::DVec3::from(position) - eye).dot(forward) + DEPTH_SLOP_METRES >= depth
            }
        }
    }

    pub(crate) fn ray(&self, point: Pos2) -> Option<WorldRay> {
        if !self.rect.contains(point) || !self.rect.is_positive() {
            return None;
        }
        let (origin, direction) = self.camera.ray(point, self.rect);
        let (near, far) = if self.camera.view == camera::View::Perspective {
            let forward = self.camera.basis().3;
            // Perspective clipping is a plane at a camera-space depth.
            (self.camera.near() / forward.dot(direction), f64::MAX)
        } else {
            (0., self.camera.ortho_depth().1)
        };
        WorldRay::new(origin, direction, near, far)
    }
}
