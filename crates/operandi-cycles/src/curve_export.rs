//! Curves and lines in renders (Render Curves on a mesh item,
//! operandi-core render/curve_render.rs, CRV-01 to CRV-84): tubes, made as
//! ordinary surfaces on the way to the renderer, so materials, section cuts
//! and renderer kits need nothing new. An item without the switch costs one
//! look at it.
//!
//! Hair (a "widths" map, strand_export.rs) stays Cycles curves; an item with
//! the switch on shows its curves as tubes instead, with the switch's own
//! thickness.
//!
//! A radius in pixels needs the picture: [`Picture`] is what it is rendered
//! for, the render camera at its render size unless the caller has another.
use crate::View;
use crate::surface_export::{SurfaceExport, SurfaceGroup};
use glam::{DMat4, DVec3};
use operandi_core::curve_render::{CurveUnits, sized_in_pixels};
use operandi_core::curve_tubes::{CurveTubes, curve_tubes};
use operandi_core::{Item, ItemData, Scene};

/// Nearer the camera than this, in metres, a tube of so many pixels gets no
/// thinner: at the camera itself it would have no thickness.
const NEAREST: f64 = 1e-4;

/// The view and size of the picture that meshes are made for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub view: View,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// The render camera at its render size; `None` without a camera.
    pub fn of_render_camera(scene: &Scene) -> Option<Self> {
        let id = scene.render_camera()?;
        let [width, height] = crate::snapshot::render_size(scene, id);
        let view = crate::camera_view(scene, id, f64::from(width) / f64::from(height.max(1)))?;
        Some(Self {
            view,
            width,
            height,
        })
    }

    /// This picture when the meshes of `scene` depend on it, for a caller
    /// that keeps them while the camera moves.
    pub fn matters_to(self, scene: &Scene) -> Option<Self> {
        sized_in_pixels(scene).then_some(self)
    }

    /// The size of a pixel at `point`, in metres.
    fn pixel_at(&self, point: DVec3) -> f64 {
        let from = point - self.view.position;
        if let Some(panorama) = &self.view.panorama {
            // A pixel spans the same angle everywhere.
            let [lo, hi, ..] = panorama.range(self.width, self.height);
            let angle = (hi - lo).abs() / f64::from(self.width.max(1));
            return from.length().max(NEAREST) * angle;
        }
        let half_height = match self.view.orthographic {
            Some(half) => half,
            None => from.dot(self.view.forward).max(NEAREST) * self.view.half_height_tan,
        };
        2.0 * half_height / f64::from(self.height.max(1))
    }
}

/// The tubes of `item`'s curves, placed by `world`; `None` unless they
/// render. Thickness is in the item's own space, so its scale counts in
/// both units (CRV-04).
fn tubes_of(
    scene: &Scene,
    item: &Item,
    world: DMat4,
    picture: Option<&Picture>,
) -> Option<CurveTubes> {
    let look = scene.rendered_curves(item)?;
    let thickness: &dyn Fn(DVec3) -> f64 = match look.units {
        CurveUnits::Meters => &|_| look.radius,
        CurveUnits::Pixels => {
            // Without a camera there is no picture to measure in.
            let picture = picture?;
            &move |p| look.pixel_radius * picture.pixel_at(world.transform_point3(p))
        }
    };
    curve_tubes(&item.mesh, look, thickness)
}

impl SurfaceExport<'_> {
    /// `item`'s curves as tubes, one mesh per surface, shaded as `shade_id`
    /// and placed by `world`; empty unless they render.
    pub(crate) fn curve_surfaces(
        &self,
        item: &Item,
        world: DMat4,
        shade_id: u64,
    ) -> Vec<SurfaceGroup> {
        let Some(tubes) = tubes_of(self.scene, item, world, self.picture.as_ref()) else {
            return Vec::new();
        };
        let own = Item::from(ItemData {
            id: item.id,
            name: item.name.clone(),
            mesh: tubes.mesh.into(),
            ..Default::default()
        });
        self.tube_surfaces(&own, tubes.normals, world, shade_id)
    }
}

#[cfg(test)]
#[path = "curve_export_tests.rs"]
mod tests;
