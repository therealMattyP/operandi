//! Drawing item kinds that aren't meshes: VDB Volumes (volume_gpu.rs),
//! Gaussian splats (splat_gpu.rs) and simulated points (particle_gpu.rs). Each kind has one active
//! [`KindRenderer`] in the viewport, and
//! each frame the view hands it the items of its kind as [`KindDraw`]s.
//!
//! A frame runs every renderer through up to three steps, all optional:
//!
//! 1. [`KindRenderer::prepare`], before the view's passes: uploads, and
//!    compute work on the frame's encoder (a splat depth sort);
//! 2. [`KindRenderer::draw_opaque`], inside the main pass after the solid
//!    meshes, with the depth buffer bound for test and write (pipelines:
//!    [`Targets::color`], [`Targets::depth`], [`Targets::samples`]). Under
//!    a Cycles picture it runs after that picture's colour;
//! 3. [`KindRenderer::draw_blended`], in a pass of its own after every
//!    surface and before the wireframes and handles. There is no depth
//!    attachment: the scene's depth is in [`Frame::depth`] for the shader
//!    to read (`texture_depth_multisampled_2d` when [`Targets::samples`]
//!    is above 1, else `texture_depth_2d`), so a ray marcher can stop at
//!    the surface in front of it. Blend premultiplied alpha.
//!
//! The camera is the view's camera uniform (`gpu_scene::camera_uniform`),
//! the same 24 floats every viewport shader reads.
use egui_wgpu::wgpu;
use std::any::Any;
use std::sync::Arc;

/// One item for a kind renderer to draw this frame.
// `item`, `selected` and the frame's `depth` and `targets` are for kinds
// that use them (a splat renderer's per-item sort, its selection look).
#[allow(dead_code)]
#[derive(Clone)]
pub struct KindDraw {
    /// The renderer that draws it ([`KindRenderer::kind`]).
    pub kind: &'static str,
    pub item: u64,
    /// The item's world matrix.
    pub world: glam::DMat4,
    /// Selected (draws its selection look, if the kind has one).
    pub selected: bool,
    /// The kind's own data (settings, the loaded data), which its renderer
    /// downcasts.
    pub payload: Arc<dyn Any + Send + Sync>,
}

/// The view's render targets, for pipelines.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct Targets {
    pub color: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub samples: u32,
}

/// What a renderer gets each frame.
#[allow(dead_code)]
pub struct Frame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// The view (renderers keep per-view state by it).
    pub view: u32,
    /// The view's camera uniform (`gpu_scene::camera_uniform`).
    pub camera: &'a [f32; 24],
    /// The render target's size in pixels.
    pub size: [u32; 2],
    /// The scene's depth after every surface (read it in `draw_blended`
    /// only; it is the attachment in `draw_opaque`).
    pub depth: &'a wgpu::TextureView,
    pub targets: Targets,
    /// This view's items of this renderer's kind.
    pub items: &'a [&'a KindDraw],
    /// The view's scene lights and shadow maps, in a view that has them.
    pub(crate) lights: Option<SceneLights<'a>>,
}

/// The Advanced view's light table and shadow maps (viewport_lighting.rs,
/// advanced_shadows.rs), written before the kinds prepare, so a kind can
/// light itself as the surfaces are lit.
pub(crate) struct SceneLights<'a> {
    /// The lights in the table's order (the table may hold fewer, its
    /// header says how many).
    pub(crate) lights: &'a [crate::graphics::viewport_lighting::Light],
    /// `viewport_lighting.wgsl`'s `viewport_lights`.
    pub(crate) table: &'a wgpu::Buffer,
    /// Every shadow projection's depth, one layer each.
    pub(crate) shadow_map: &'a wgpu::TextureView,
    pub(crate) compare: &'a wgpu::Sampler,
}

pub trait KindRenderer {
    /// The kind it draws (`KindDraw::kind`).
    fn kind(&self) -> &'static str;
    /// Before the view's passes: make this frame's bindings, upload, and
    /// record compute work on `encoder`.
    fn prepare(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder);
    /// In the main pass, depth tested and written. Most kinds draw nothing
    /// here.
    fn draw_opaque(&self, _pass: &mut wgpu::RenderPass<'_>, _view: u32) {}
    /// In the blended pass after every surface (see the module notes).
    fn draw_blended(&self, _pass: &mut wgpu::RenderPass<'_>, _view: u32) {}
    /// Whether anything was prepared for `view`'s blended pass this frame
    /// (the pass is skipped when no renderer has anything).
    fn blends(&self, _view: u32) -> bool {
        false
    }
}
