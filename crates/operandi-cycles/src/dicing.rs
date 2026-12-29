//! Settings ▸ Geometry (Cycles placement spec CP-05..CP-08): how finely
//! Cycles dices displaced surfaces, and through which camera. Only
//! displaced surfaces are diced; everything else renders as Operandi
//! hands it over.
use crate::View;
use operandi_core::Scene;
use operandi_core::render_settings::CyclesExtras;

/// The Geometry rows as a render uses them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dicing {
    /// Pieces about this many pixels across (CP-05).
    pub rate: f32,
    /// Pieces out of view grow by up to this factor (CP-06; 1 = not).
    pub offscreen_scale: f32,
    /// Most times a piece is halved (CP-07).
    pub max_level: u32,
    /// The Dicing Camera row's camera (CP-08); `None` dices through the
    /// render camera.
    pub view: Option<View>,
}

impl Default for Dicing {
    /// What every render used before the rows (cycles_extras.rs).
    fn default() -> Self {
        Self::from_rows(&CyclesExtras::default(), None)
    }
}

impl Dicing {
    fn from_rows(c: &CyclesExtras, view: Option<View>) -> Self {
        Self {
            rate: c.dicing_rate as f32,
            offscreen_scale: c.offscreen_dicing_scale as f32,
            max_level: c.max_subdivisions,
            view,
        }
    }

    /// The scene's Geometry rows for a picture of `width` × `height`. A
    /// Dicing Camera that is gone, or not a camera, falls back to the
    /// render camera.
    pub fn for_scene(scene: &Scene, width: u32, height: u32) -> Self {
        let aspect = f64::from(width) / f64::from(height.max(1));
        let c = &scene.render.cycles;
        let view = c
            .dicing_camera
            .and_then(|id| crate::camera_view(scene, id, aspect));
        Self::from_rows(c, view)
    }
}

/// Cycles' field of view for `view` (radians across the picture's
/// shorter side).
pub(crate) fn cycles_fov(view: &View, width: u32, height: u32) -> f64 {
    let aspect = f64::from(width) / f64::from(height.max(1));
    let half = if aspect >= 1.0 {
        view.half_height_tan
    } else {
        view.half_height_tan * aspect
    };
    2.0 * half.atan()
}

/// Half the picture's shorter side in metres for an orthographic `view`
/// (Cycles sizes its orthographic view plane by the shorter side).
#[cfg(feature = "cycles")]
pub(crate) fn ortho_half_short(view: &View, width: u32, height: u32) -> f64 {
    let aspect = f64::from(width) / f64::from(height.max(1));
    view.orthographic.map_or(0.0, |half_h| {
        if aspect >= 1.0 {
            half_h
        } else {
            half_h * aspect
        }
    })
}

/// OcSettings.panorama: 0 none, 1 spherical, 2 cylindrical.
#[cfg(feature = "cycles")]
pub(crate) fn panorama_code(view: &View) -> u32 {
    match view.panorama {
        None => 0,
        Some(p) if p.cylindrical => 2,
        Some(_) => 1,
    }
}

#[cfg(feature = "cycles")]
pub(crate) mod ffi {
    use super::{Dicing, View, cycles_fov, ortho_half_short, panorama_code};

    fn vec3f(d: glam::DVec3) -> [f32; 3] {
        [d.x as f32, d.y as f32, d.z as f32]
    }

    /// `OcView` in operandi_cycles.h.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct OcView {
        right: [f32; 3],
        up: [f32; 3],
        forward: [f32; 3],
        position: [f32; 3],
        fov: f32,
        orthographic: u32,
        ortho_half_short: f32,
        shift: [f32; 2],
        clip_near: f32,
        clip_far: f32,
        panorama: u32,
        panorama_range: [f32; 4],
    }

    impl OcView {
        fn new(v: &View, width: u32, height: u32) -> Self {
            Self {
                right: vec3f(v.right),
                up: vec3f(v.up),
                forward: vec3f(v.forward),
                position: vec3f(v.position),
                fov: cycles_fov(v, width, height) as f32,
                orthographic: v.orthographic.is_some() as u32,
                ortho_half_short: ortho_half_short(v, width, height) as f32,
                shift: v.shift.map(|x| x as f32),
                clip_near: v.clip.0 as f32,
                clip_far: v.clip.1 as f32,
                panorama: panorama_code(v),
                panorama_range: v
                    .panorama
                    .map_or([0.0; 4], |p| p.range(width, height).map(|x| x as f32)),
            }
        }
    }

    /// `OcDicing` in operandi_cycles.h.
    #[repr(C)]
    pub(crate) struct OcDicing {
        offscreen_scale: f32,
        max_level: u32,
        use_view: u32,
        view: OcView,
    }

    impl OcDicing {
        pub(crate) fn new(d: &Dicing, width: u32, height: u32) -> Self {
            Self {
                offscreen_scale: d.offscreen_scale.max(1.0),
                max_level: d.max_level,
                use_view: d.view.is_some() as u32,
                view: d
                    .view
                    .as_ref()
                    .map_or_else(OcView::default, |v| OcView::new(v, width, height)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use operandi_core::camera_light::CameraSettings;
    use operandi_core::scene::Transform;

    fn at(z: f64) -> Transform {
        Transform {
            translation: DVec3::new(0., 0., z),
            ..Default::default()
        }
    }

    #[test]
    fn defaults_are_what_renders_used_before_the_rows() {
        let d = Dicing::for_scene(&Scene::default(), 64, 32);
        assert_eq!(d, Dicing::default());
        assert_eq!((d.rate, d.offscreen_scale, d.max_level), (1.0, 1.0, 12));
        assert!(d.view.is_none());
    }

    #[test]
    fn dicing_camera_dices_through_that_camera() {
        let mut scene = Scene::default();
        let render = scene.add_camera(CameraSettings::default(), at(5.)).unwrap();
        let other = scene.add_camera(CameraSettings::default(), at(9.)).unwrap();
        scene.render.cycles.dicing_rate = 2.0;
        scene.render.cycles.offscreen_dicing_scale = 4.0;
        scene.render.cycles.max_subdivisions = 6;
        scene.render.cycles.dicing_camera = Some(other);
        let d = Dicing::for_scene(&scene, 64, 32);
        assert_eq!((d.rate, d.offscreen_scale, d.max_level), (2.0, 4.0, 6));
        let view = d.view.unwrap();
        assert_eq!(view, crate::camera_view(&scene, other, 2.0).unwrap());
        assert_ne!(view, crate::camera_view(&scene, render, 2.0).unwrap());
        // A camera that is gone (or never was) dices through the render
        // camera.
        scene.render.cycles.dicing_camera = Some(u64::MAX);
        assert!(Dicing::for_scene(&scene, 64, 32).view.is_none());
    }
}
