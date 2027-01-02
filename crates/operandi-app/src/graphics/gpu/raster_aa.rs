//! Multisampling is an attachment and pipeline property in wgpu. Keep a
//! pipeline set for each supported count, with geometry, materials and
//! picking shared between viewports.
use super::{Target, ViewportGpu, WorldPipelines, depth_peel, overlay_pipelines};
use super::{screen_reflections, ssao, wgpu, world_pipelines};

pub(super) struct Raster {
    pub(super) samples: u32,
    pub(super) world: WorldPipelines,
    pub(super) triangles: wgpu::RenderPipeline,
    pub(super) outlines: wgpu::RenderPipeline,
    pub(super) item_outline: crate::item_outline_gpu::OutlinePipeline,
    pub(super) grid: crate::grid::Renderer,
    pub(super) backdrops: crate::backdrop_gpu::Renderer,
    pub(super) sky: crate::environment_gpu::Renderer,
    pub(super) storm: crate::storm_gpu::Renderer,
    pub(super) kinds: KindRenderers,
    pub(super) ssao: Option<ssao::Pipelines>,
    pub(super) peel: Option<depth_peel::Pipelines>,
    pub(super) reflection_capture: Option<screen_reflections::Capture>,
}

impl Raster {
    pub(super) fn new(
        state: &egui_wgpu::RenderState,
        samples: u32,
        layouts: [&wgpu::BindGroupLayout; 4],
    ) -> Self {
        let device = &state.device;
        let (triangles, outlines) = overlay_pipelines(device, samples);
        Self {
            samples,
            world: world_pipelines(
                device,
                samples,
                layouts,
                crate::graphics::wire_pull::supported(&state.adapter, device),
            ),
            triangles,
            outlines,
            item_outline: crate::item_outline_gpu::OutlinePipeline::new(device, samples),
            grid: crate::grid::Renderer::new(device, samples),
            backdrops: crate::backdrop_gpu::Renderer::new(device, samples),
            sky: crate::environment_gpu::Renderer::new(device, samples),
            storm: crate::storm_gpu::Renderer::new(device, samples),
            kinds: KindRenderers::new(state, samples),
            ssao: None,
            peel: None,
            reflection_capture: None,
        }
    }
}

/// The kinds' pipelines have different depth bindings at each sample
/// count. The scene's volumes, splats and points are uploaded once, then travel
/// with the active raster when a different viewport is drawn.
pub(super) struct KindRenderers {
    pub(super) volume: crate::volume_gpu::Renderer,
    splat: crate::splat_gpu::Renderer,
    points: crate::particle_gpu::Renderer,
    onion: crate::onion_gpu::Renderer,
    kit: crate::graphics::kit_raymarch_gpu::Renderer,
    cage_fill: crate::onion_gpu::Renderer,
    cage_lines: crate::morph_cage_gpu::Renderer,
}

impl KindRenderers {
    fn new(state: &egui_wgpu::RenderState, samples: u32) -> Self {
        let targets = crate::item_kinds_gpu::Targets {
            color: wgpu::TextureFormat::Rgba8Unorm,
            depth: wgpu::TextureFormat::Depth32Float,
            samples,
        };
        Self {
            volume: crate::volume_gpu::Renderer::new(&state.device, &state.queue, targets),
            splat: crate::splat_gpu::Renderer::new(&state.device, targets),
            points: crate::particle_gpu::Renderer::new(&state.device, targets),
            onion: crate::onion_gpu::Renderer::new(targets),
            kit: crate::graphics::kit_raymarch_gpu::Renderer::new(&state.device, targets),
            cage_fill: crate::onion_gpu::Renderer::of_kind(
                crate::morph_cage_gpu::FILL,
                true,
                targets,
            ),
            cage_lines: crate::morph_cage_gpu::Renderer::new(targets),
        }
    }

    fn take_scene_assets(&mut self, previous: &mut Self) {
        self.volume.take_scene_assets(&mut previous.volume);
        self.splat.take_scene_assets(&mut previous.splat);
        self.points.take_scene_assets(&mut previous.points);
        self.onion.take_scene_assets(&mut previous.onion);
        self.cage_fill.take_scene_assets(&mut previous.cage_fill);
        self.cage_lines.take_scene_assets(&mut previous.cage_lines);
    }

    pub(super) fn iter(&self) -> std::array::IntoIter<&dyn crate::item_kinds_gpu::KindRenderer, 7> {
        let renderers: [&dyn crate::item_kinds_gpu::KindRenderer; 7] = [
            &self.volume,
            &self.splat,
            &self.points,
            &self.onion,
            &self.kit,
            &self.cage_fill,
            &self.cage_lines,
        ];
        renderers.into_iter()
    }

    pub(super) fn iter_mut(&mut self) -> [&mut dyn crate::item_kinds_gpu::KindRenderer; 7] {
        [
            &mut self.volume,
            &mut self.splat,
            &mut self.points,
            &mut self.onion,
            &mut self.kit,
            &mut self.cage_fill,
            &mut self.cage_lines,
        ]
    }

    pub(super) fn forget_view(&mut self, view: u32) {
        self.volume.forget_view(view);
        self.splat.forget_view(view);
        self.points.forget_view(view);
        self.onion.forget_view(view);
        self.kit.forget_view(view);
        self.cage_fill.forget_view(view);
        self.cage_lines.forget_view(view);
    }
}

impl ViewportGpu {
    /// The smoothing samples a view gets when it asks for none of its own,
    /// and the most any view gets; set to time a scene at others
    /// (tools/perf_big_scenes_tests.rs). Returns what it was.
    #[cfg(test)]
    pub(crate) fn set_system_samples(&mut self, samples: u32) -> u32 {
        std::mem::replace(&mut self.system_samples, samples)
    }

    pub(super) fn select_raster(&mut self, requested: Option<u32>) {
        let samples = requested
            .unwrap_or(self.system_samples)
            .min(self.system_samples);
        if self.raster.samples == samples {
            return;
        }
        let mut next = self.alternate_raster.take().unwrap_or_else(|| {
            Raster::new(
                &self.state,
                samples,
                [
                    &self.camera_layout,
                    &self.look_layout,
                    &self.shadow_sample_layout,
                    &self.placement_layout,
                ],
            )
        });
        next.kinds.take_scene_assets(&mut self.raster.kinds);
        next.backdrops.take_scene_assets(&mut self.raster.backdrops);
        next.sky.take_scene_assets(&mut self.raster.sky);
        self.alternate_raster = Some(std::mem::replace(&mut self.raster, next));
        if let Some(patches) = &mut self.patch_pipelines {
            patches.select_samples(&self.state.device, samples);
        }
    }

    #[cfg(test)]
    pub(crate) fn view_sample_count(&self, view: u32) -> u32 {
        self.targets[&view].depth.sample_count()
    }

    pub(super) fn target_samples_where(&self, uses: impl Fn(&Target) -> bool) -> [bool; 2] {
        let mut counts = [false; 2];
        for target in self.targets.values().filter(|target| uses(target)) {
            counts[usize::from(target.depth.sample_count() > 1)] = true;
        }
        counts
    }

    pub(super) fn rasters(&self) -> impl Iterator<Item = &Raster> {
        std::iter::once(&self.raster).chain(self.alternate_raster.iter())
    }

    pub(super) fn rasters_mut(&mut self) -> impl Iterator<Item = &mut Raster> {
        std::iter::once(&mut self.raster).chain(self.alternate_raster.iter_mut())
    }
}
