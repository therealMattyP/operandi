//! A final render gives the viewport a chance to release geometry before
//! Cycles allocates on its chosen device. A CPU retry announces itself too.
use super::{Image, RenderControl, RenderMesh, Session, Settings};
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};

pub struct DeviceRequest {
    pub gpu: Option<String>,
    pub device_id: String,
    pub metal_registry_id: u64,
    pub estimated_peak: u64,
    // Dropping the request lets the worker enter Cycles, even on UI shutdown.
    _release: Sender<()>,
}

impl RenderControl {
    pub fn set_card_watch(&self, sender: Option<Sender<DeviceRequest>>) {
        let _ = self.card_watch.set(sender);
    }

    pub fn report_render_device(
        &self,
        gpu: Option<&str>,
        device_id: &str,
        metal_registry_id: u64,
        estimated_peak: u64,
    ) {
        if let Some(ui) = self.card_watch.wait() {
            let (release, wait) = mpsc::channel();
            if ui
                .send(DeviceRequest {
                    gpu: gpu.map(str::to_owned),
                    device_id: device_id.into(),
                    metal_registry_id,
                    estimated_peak,
                    _release: release,
                })
                .is_ok()
            {
                let _ = wait.recv();
            }
        }
    }
}

/// Like render_live, with device announcements for the final-render window.
/// Its UI installs the receiver as soon as the job has been published.
pub fn render_final(
    meshes: &[RenderMesh],
    settings: &Settings,
    base: Option<Vec<f32>>,
    control: &RenderControl,
) -> operandi_core::Result<Image> {
    control.card_watch.wait();
    let mut kept = FINAL_KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if !settings.persistent_data {
        // Persistent Data off: free a renderer an earlier render kept.
        *kept = None;
        drop(kept);
        return super::render_live(meshes, settings, base, control);
    }
    kept.get_or_insert_with(Session::new)
        .render(meshes, settings, base, control)
}

/// Bakes with device announcements, as `render_final`, and a renderer of
/// its own.
pub fn bake_final(
    meshes: &super::bake::BakeMeshes,
    setup: &super::bake::BakeSetup,
    settings: &Settings,
    control: &RenderControl,
) -> operandi_core::Result<super::bake::Baked> {
    control.card_watch.wait();
    super::bake::bake(&mut Session::new(), meshes, setup, settings, control)
}

/// The renderer final renders keep while the scene's Persistent Data row
/// (CP-18) is on: the next F9 or Render Range frame only rebuilds what
/// changed, at the cost of holding its memory between renders.
static FINAL_KEPT: Mutex<Option<Session>> = Mutex::new(None);

/// Frees the renderer final renders kept (Persistent Data). Waits for a
/// render using it to finish; cancel that first.
pub fn release_final_kept() {
    *FINAL_KEPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
