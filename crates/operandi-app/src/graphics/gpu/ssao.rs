//! Shared screen-space passes and scratch storage after opaque meshes.
use super::*;
use crate::view::advanced_view::{CurvatureMode, Occlusion, Options};

#[derive(Clone, Copy)]
pub(super) struct Effects {
    pub occlusion: Option<Occlusion>,
    pub curvature: Option<Options>,
}

impl Effects {
    fn from_world(world: &WorldDraw) -> Option<Self> {
        if !world
            .looks
            .iter()
            .any(|look| look.advanced.occlusion.enabled() || look.advanced.screen_curvature())
        {
            return None;
        }
        let mut present = [false; 2];
        for (_, _, _, _, group, _) in &world.items {
            if let Some(k) = shown(*group) {
                present[k] = true;
            }
        }
        present[1] |= !world.instances.is_empty();
        let mut looks = world
            .looks
            .into_iter()
            .zip(present)
            .filter_map(|(look, present)| {
                (present
                    && look.style == crate::view_display::Style::Advanced
                    && !look.see_through())
                .then_some(look)
            });
        let occlusion = looks.clone().find_map(|look| {
            look.advanced
                .occlusion
                .enabled()
                .then_some(look.advanced.occlusion)
        });
        let curvature =
            looks.find_map(|look| look.advanced.screen_curvature().then_some(look.advanced));
        (occlusion.is_some() || curvature.is_some()).then_some(Self {
            occlusion,
            curvature,
        })
    }
}

pub(super) struct Pipelines {
    gather: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}

pub(super) struct Scratch {
    pub color: wgpu::TextureView,
    raw: wgpu::TextureView,
    uniform: wgpu::Buffer,
    pub bytes: u64,
}

const PARAMS_BYTES: u64 = 48;

impl Scratch {
    pub fn bytes(size: [u32; 2], samples: u32) -> u64 {
        // One MSAA RGBA8 opaque picture and one single-sample RG8 field (AO and curvature).
        u64::from(size[0]) * u64::from(size[1]) * (4 * u64::from(samples) + 2) + PARAMS_BYTES
    }

    pub fn new(device: &wgpu::Device, size: [u32; 2], samples: u32) -> Self {
        let texture = |format, sample_count| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Operandi SSAO scratch"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi SSAO parameters"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            color: texture(wgpu::TextureFormat::Rgba8Unorm, samples),
            raw: texture(wgpu::TextureFormat::Rg8Unorm, 1),
            uniform,
            bytes: Self::bytes(size, samples),
        }
    }
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let (depth_type, color_type, arg, index) = if samples > 1 {
            (
                "texture_depth_multisampled_2d",
                "texture_multisampled_2d<f32>",
                ", @builtin(sample_index) sample: u32",
                "i32(sample)",
            )
        } else {
            ("texture_depth_2d", "texture_2d<f32>", "", "0")
        };
        let wgsl = include_str!("ssao.wgsl")
            .replace("{depth_type}", depth_type)
            .replace("{color_type}", color_type)
            .replace("{sample_arg}", arg)
            .replace("{sample_index}", index)
            .replace("{samples}", &samples.to_string())
            .replace("//{curvature}", include_str!("curvature.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi SSAO"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let make = |entry, format, count| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi SSAO"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(format)],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        };
        Self {
            gather: make("gather", wgpu::TextureFormat::Rg8Unorm.into(), 1),
            composite: make("composite", wgpu::TextureFormat::Rgba8Unorm.into(), samples),
        }
    }

    pub fn apply(
        &self,
        state: &egui_wgpu::RenderState,
        encoder: &mut wgpu::CommandEncoder,
        scratch: &Scratch,
        views: &TargetViews,
        camera: &[f32; 24],
        effects: Effects,
    ) {
        let [_, _, _, offset] = camera[..4].try_into().unwrap();
        let [sx, sy, perspective, depth_scale] = camera[16..20].try_into().unwrap();
        let settings = effects.occlusion.unwrap_or_default();
        let uniform = [
            sx,
            sy,
            perspective,
            depth_scale,
            offset,
            settings.radius() as f32,
            if effects.occlusion.is_some() {
                f32::from(settings.intensity_percent) / Occlusion::MAX_INTENSITY as f32
            } else {
                0.
            },
            f32::from(settings.blur_px).min(Occlusion::MAX_BLUR_PX as f32),
            effects.curvature.map_or(0., Options::curvature_strength),
            if effects
                .curvature
                .is_some_and(|c| c.curvature_mode == CurvatureMode::Normals)
            {
                1.
            } else {
                0.
            },
            camera[7],
            camera[11],
        ];
        state.queue.write_buffer(
            &scratch.uniform,
            0,
            uniform.map(f32::to_le_bytes).as_flattened(),
        );
        let uniform = wgpu::BindGroupEntry {
            binding: 0,
            resource: scratch.uniform.as_entire_binding(),
        };
        let texture = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let depth = texture(1, &views.dv);
        self.draw(
            &state.device,
            encoder,
            &self.gather,
            &scratch.raw,
            &[uniform.clone(), depth.clone()],
        );
        self.draw(
            &state.device,
            encoder,
            &self.composite,
            views.mv.as_ref().unwrap_or(&views.cv),
            &[
                uniform,
                depth,
                texture(2, &scratch.color),
                texture(3, &scratch.raw),
            ],
        );
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        output: &wgpu::TextureView,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi SSAO inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries,
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Operandi SSAO"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl ViewportGpu {
    pub(crate) fn screen_effect_bytes(&self) -> u64 {
        self.targets
            .values()
            .filter_map(|target| target.ssao.as_ref())
            .map(|scratch| scratch.bytes)
            .sum()
    }

    /// Reserve headroom for existing geometry and pending mesh uploads
    /// first. Return whether scratch was dropped, so the watch can read
    /// the card again before it boxes any mesh.
    pub(crate) fn budget_optional_surfaces(&mut self, headroom: u64, pressure: bool) -> bool {
        self.optional_surface_headroom = headroom;
        if !pressure {
            return false;
        }
        let reflections = self.drop_screen_reflections();
        let colour = self.drop_colour_lut();
        let pictures = self.drop_checker_pictures();
        let dropped = self.screen_effect_bytes() != 0 || reflections || colour || pictures;
        for target in self.targets.values_mut() {
            if target.ssao.take().is_some() {
                target.drawn = None;
            }
        }
        self.rasters_mut().for_each(|raster| raster.ssao = None);
        dropped
    }

    pub(super) fn release_unused_screen_effects(&mut self) {
        let used = self.target_samples_where(|target| target.ssao.is_some());
        for raster in self.rasters_mut() {
            if !used[usize::from(raster.samples > 1)] {
                raster.ssao = None;
            }
        }
    }

    pub(super) fn prepare_screen_effects(
        &mut self,
        view: u32,
        size: [u32; 2],
        world: Option<&WorldDraw>,
    ) -> Option<Effects> {
        let settings = world.and_then(Effects::from_world);
        if let Some(target) = self.targets.get_mut(&view) {
            if target.size == size && target.ssao.is_some() && settings.is_some() {
                return settings;
            }
            if target.ssao.take().is_some() {
                target.drawn = None;
            }
        }
        let Some(settings) = settings else {
            self.release_unused_screen_effects();
            return None;
        };
        let bytes = Scratch::bytes(size, self.raster.samples);
        if bytes > self.optional_surface_headroom {
            self.release_unused_screen_effects();
            return None;
        }
        self.ensure_target(view, size, false);
        let target = self.targets.get_mut(&view).unwrap();
        target.drawn = None;
        target.ssao = Some(Scratch::new(&self.state.device, size, self.raster.samples));
        self.optional_surface_headroom = self.optional_surface_headroom.saturating_sub(bytes);
        self.raster
            .ssao
            .get_or_insert_with(|| Pipelines::new(&self.state.device, self.raster.samples));
        Some(settings)
    }
}
