//! Motion blur for final renders (Cycles options placement spec
//! CP-21..CP-28; operandi-core motion_blur.rs): with the render camera's
//! Motion Blur on, the scene is evaluated at each sample across the open
//! shutter (keys, rigs and Mesh Stacks posed there), and Cycles gets the
//! camera's and every mesh's places, and changing shapes, at those times.
//! The Preview and kit renderers render one instant.
use crate::{Operandi, render_selected};
use operandi_core::evaluate::Purpose;
use operandi_cycles::motion_samples;
use operandi_cycles::{RenderMesh, Settings};
use std::collections::BTreeSet;

impl Operandi {
    /// Adds motion blur to a final render through `camera` (the render
    /// camera when `None`): each of `meshes` gets its samples, `settings`
    /// the shutter. `only`: the items a Render Selected shows. Nothing changes when the camera's Motion Blur is off or
    /// the render looks through the viewport.
    pub(crate) fn add_motion_blur(
        &self,
        meshes: &mut [RenderMesh],
        settings: &mut Settings,
        camera: Option<u64>,
        only: Option<&BTreeSet<u64>>,
    ) -> Result<(), String> {
        let scene = &self.editor.scene;
        let Some(id) = camera.or(scene.render_camera()) else {
            return Ok(());
        };
        let Some(blur) = scene
            .item(id)
            .and_then(|i| i.camera.as_ref())
            .map(|c| c.motion_blur.clone())
            .filter(|b| b.blurs())
        else {
            return Ok(());
        };
        let count = motion_samples::sample_count(scene);
        let (now, rate) = (scene.time.current, scene.time.rate);
        let aspect = f64::from(settings.width) / f64::from(settings.height.max(1));
        let mut views = Vec::with_capacity(count as usize);
        let mut samples = Vec::with_capacity(count as usize);
        for k in 0..count {
            let time = blur.sample_time(now, rate, k, count);
            let at = match only {
                Some(ids) => self.editor.evaluated_only(ids, Some(time)),
                None => self.editor.evaluated_at(time, Purpose::Final),
            };
            let view = operandi_cycles::camera_view(&at, id, aspect)
                .ok_or("The camera can't render (check its settings)")?;
            views.push(view);
            let picture = operandi_cycles::Picture {
                view,
                width: settings.width,
                height: settings.height,
            };
            samples.push(render_selected::meshes_of(&at, only, picture)?);
        }
        motion_samples::attach(meshes, &samples, |item| {
            scene
                .item(item)
                .and_then(|i| i.common.motion.as_deref().cloned())
                .unwrap_or_default()
        });
        settings.motion = Some(motion_samples::camera_motion(&blur, &views));
        Ok(())
    }
}
