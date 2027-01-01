//! Front-to-back depth peeling for Advanced material glass. Each sample keeps
//! an accumulated light colour and a transmission tint for the opaque picture.
use super::*;
use crate::view::advanced_view::{PeelDepth, Transparency, TransparencyMode};
use wgpu::util::DeviceExt;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const LAYER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const VIEW: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
// Check occupancy once per batch. Full depth stops as soon as an entire
// layer is empty, which also proves that every deeper layer is empty.
const PEELS_PER_QUERY: usize = 4;
const QUERY_RESULT_BYTES: u64 = size_of::<u64>() as u64;
// One occupancy result each in the query set, resolve and readback, and
// the two uniforms used to identify the first peel.
const FIXED_BYTES: u64 = 3 * QUERY_RESULT_BYTES + 2 * size_of::<u32>() as u64;

struct Layer {
    light: wgpu::TextureView,
    transmission: wgpu::TextureView,
}

impl Layer {
    fn attachments(&self) -> [Option<wgpu::RenderPassColorAttachment<'_>>; 2] {
        [
            attachment(&self.light, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
            attachment(&self.transmission, wgpu::LoadOp::Clear(wgpu::Color::WHITE)),
        ]
    }
}

pub(super) struct Scratch {
    bytes: u64,
    depth: [wgpu::TextureView; 2],
    layer: Layer,
    accumulation: [Layer; 2],
}

impl Scratch {
    fn bytes(size: [u32; 2], samples: u32) -> u64 {
        let depth_bytes = u64::from(DEPTH.block_copy_size(None).unwrap());
        let color_bytes = u64::from(LAYER.block_copy_size(None).unwrap());
        u64::from(size[0])
            * u64::from(size[1])
            * u64::from(samples)
            * (2 * depth_bytes + 6 * color_bytes)
    }

    fn new(device: &wgpu::Device, size: [u32; 2], samples: u32) -> Option<Self> {
        // The driver can still reject an allocation after the budget check.
        // Defer creating views until every texture in the scope is valid.
        device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = |format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Operandi transparency scratch"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let depth = [(); 2].map(|()| texture(DEPTH));
        let colors = [(); 3].map(|()| [(); 2].map(|()| texture(LAYER)));
        // Native wgpu returns this scoped allocation result synchronously.
        let mut scope = std::pin::pin!(device.pop_error_scope());
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        if !matches!(
            scope.as_mut().poll(&mut context),
            std::task::Poll::Ready(None)
        ) {
            return None;
        }
        let view = |texture: wgpu::Texture| texture.create_view(&Default::default());
        let [layer, front, back] = colors.map(|[light, transmission]| Layer {
            light: view(light),
            transmission: view(transmission),
        });
        Some(Self {
            bytes: Self::bytes(size, samples),
            depth: depth.map(view),
            layer,
            accumulation: [front, back],
        })
    }
}

pub(super) struct Pipelines {
    camera: wgpu::BindGroupLayout,
    scene: wgpu::BindGroupLayout,
    geometry_layout: wgpu::PipelineLayout,
    geometry: Option<Geometry>,
    opaque_layout: wgpu::BindGroupLayout,
    seed: wgpu::RenderPipeline,
    composite_textures: wgpu::BindGroupLayout,
    accumulate: wgpu::RenderPipeline,
    tint: wgpu::RenderPipeline,
    light: wgpu::RenderPipeline,
    first: [wgpu::Buffer; 2],
    occupancy: Occupancy,
}

struct Geometry {
    material: Option<std::sync::Arc<str>>,
    faces: [wgpu::RenderPipeline; 2],
}

impl Pipelines {
    pub(super) fn new(gpu: &ViewportGpu) -> Self {
        let device = &gpu.state.device;
        let samples = gpu.raster.samples;
        let (uniform, mut scene_entries) = scene_layout_entries();
        // The scene group already uses every sampled texture asked for on
        // devices. Correct uses the previous peel depth in Fast refraction's slot.
        let behind = scene_entries
            .iter_mut()
            .find(|e| e.binding == BEHIND_BINDING)
            .unwrap();
        *behind = sampled(BEHIND_BINDING, samples, wgpu::TextureSampleType::Depth);
        let scene = bind_layout(device, "Peeling scene", &scene_entries);
        let camera = bind_layout(
            device,
            "Peeling camera",
            &[
                uniform,
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ..uniform
                },
            ],
        );
        let geometry_layout = layout(
            device,
            &[&camera, &gpu.look_layout, &scene, &gpu.placement_layout],
        );
        let entries = std::array::from_fn::<_, 4, _>(|i| {
            sampled(
                i as u32,
                samples,
                wgpu::TextureSampleType::Float { filterable: false },
            )
        });
        let composite_textures = bind_layout(device, "Peeling composite textures", &entries);
        let composite_layout = layout(device, &[&composite_textures]);
        let shader = shader(
            device,
            &specialize(include_str!("peel_composite.wgsl"), samples),
        );
        let parts = PipelineParts {
            device,
            layout: &composite_layout,
            shader: &shader,
            samples,
        };
        let blend = |src_factor, dst_factor| {
            let component = wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        };
        let make = |entry: &str, targets: &[Option<wgpu::ColorTargetState>]| {
            pipeline(&parts, ("fullscreen", entry), &[], targets, None, false)
        };
        let accumulate = make("accumulate", &[color(LAYER, None), color(LAYER, None)]);
        let tint = make(
            "tint",
            &[color(
                VIEW,
                blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::Src),
            )],
        );
        let light = make(
            "light",
            &[color(
                VIEW,
                blend(wgpu::BlendFactor::One, wgpu::BlendFactor::One),
            )],
        );
        let (opaque_layout, seed) = seed_pipeline(device, &shader, samples);
        Self {
            camera,
            scene,
            geometry_layout,
            geometry: None,
            opaque_layout,
            seed,
            composite_textures,
            accumulate,
            tint,
            light,
            first: [0u32, 1].map(|flag| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("First transparency layer"),
                    contents: &flag.to_le_bytes(),
                    usage: wgpu::BufferUsages::UNIFORM,
                })
            }),
            occupancy: Occupancy::new(device),
        }
    }

    fn sync_geometry(
        &mut self,
        device: &wgpu::Device,
        samples: u32,
        material: Option<&std::sync::Arc<str>>,
    ) {
        if self
            .geometry
            .as_ref()
            .is_some_and(|g| match (&g.material, material) {
                (None, None) => true,
                (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new),
                _ => false,
            })
        {
            return;
        }
        let source = material.map_or_else(plain_world_shader, |s| s.to_string())
            + &specialize(include_str!("peel_surface.wgsl"), samples)
                .replace("{behind}", &BEHIND_BINDING.to_string());
        let shader = shader(device, &source);
        let parts = PipelineParts {
            device,
            layout: &self.geometry_layout,
            shader: &shader,
            samples,
        };
        let faces = [false, true].map(|cull| {
            pipeline(
                &parts,
                ("vs_glass", "fs_peel"),
                &[FULL_FILL],
                &[color(LAYER, None), color(LAYER, None)],
                Some(wgpu::CompareFunction::Less),
                cull,
            )
        });
        self.geometry = Some(Geometry {
            material: material.cloned(),
            faces,
        });
    }

    fn camera_group(
        &self,
        device: &wgpu::Device,
        camera: &wgpu::Buffer,
        first: bool,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Peeling camera and previous depth"),
            layout: &self.camera,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.first[usize::from(first)].as_entire_binding(),
                },
            ],
        })
    }

    fn composite_group(
        &self,
        device: &wgpu::Device,
        front: &Layer,
        layer: &Layer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Peeling composite input"),
            layout: &self.composite_textures,
            entries: &[
                texture_entry(0, &front.light),
                texture_entry(1, &front.transmission),
                texture_entry(2, &layer.light),
                texture_entry(3, &layer.transmission),
            ],
        })
    }

    fn accumulate_layer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        dest: &Layer,
        source: &wgpu::BindGroup,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Accumulate transparency"),
            color_attachments: &dest.attachments(),
            ..Default::default()
        });
        pass.set_pipeline(&self.accumulate);
        pass.set_bind_group(0, source, &[]);
        pass.draw(0..3, 0..1);
    }

    fn composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        views: &TargetViews,
        source: &wgpu::BindGroup,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Composite peeled transparency"),
            color_attachments: &[attachment(
                views.mv.as_ref().unwrap_or(&views.cv),
                wgpu::LoadOp::Load,
            )],
            ..Default::default()
        });
        pass.set_pipeline(&self.tint);
        pass.set_bind_group(0, source, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.light);
        pass.draw(0..3, 0..1);
    }
}

struct Occupancy {
    query: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl Occupancy {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Transparency occupancy result"),
                size: QUERY_RESULT_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            query: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Transparency layer occupancy"),
                ty: wgpu::QueryType::Occlusion,
                count: 1,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
        }
    }

    fn more(&self, state: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder) -> bool {
        encoder.resolve_query_set(&self.query, 0..1, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, QUERY_RESULT_BYTES);
        let encoded = std::mem::replace(
            encoder,
            state.device.create_command_encoder(&Default::default()),
        );
        let submission = state.queue.submit([encoded.finish()]);
        let (send, recv) = std::sync::mpsc::channel();
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        let _ = state.device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: None,
        });
        let mapped = matches!(recv.try_recv(), Ok(Ok(())));
        if !mapped {
            self.readback.unmap();
            // The triangle count still bounds the remaining work.
            return true;
        }
        let occupied = slice.get_mapped_range().iter().any(|&byte| byte != 0);
        self.readback.unmap();
        occupied
    }
}

struct Frame<'a> {
    gpu: &'a ViewportGpu,
    pipes: &'a Pipelines,
    scratch: &'a Scratch,
    previous_depth: [wgpu::BindGroup; 2],
    opaque_depth: wgpu::BindGroup,
    cameras: [wgpu::BindGroup; 2],
    composite: [wgpu::BindGroup; 2],
    runs: [Runs<'a>; 2],
}

impl Frame<'_> {
    fn peel(&self, encoder: &mut wgpu::CommandEncoder, layer: usize, query: bool) {
        let current = layer % 2;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Peel nearest remaining transparent surfaces"),
            color_attachments: &self.scratch.layer.attachments(),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.scratch.depth[current],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: query.then_some(&self.pipes.occupancy.query),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipes.seed);
        pass.set_bind_group(0, &self.opaque_depth, &[]);
        pass.draw(0..3, 0..1);
        if query {
            pass.begin_occlusion_query(0);
        }
        pass.set_bind_group(0, &self.cameras[usize::from(layer == 0)], &[]);
        pass.set_bind_group(2, &self.previous_depth[1 - current], &[]);
        for (runs, pipeline) in self
            .runs
            .iter()
            .zip(&self.pipes.geometry.as_ref().unwrap().faces)
        {
            pass.set_pipeline(pipeline);
            runs.draw(&mut pass, 1, 3);
        }
        if query {
            pass.end_occlusion_query();
        }
        drop(pass);
        self.pipes.accumulate_layer(
            encoder,
            &self.scratch.accumulation[1 - current],
            &self.composite[current],
        );
    }

    fn draw(self, encoder: &mut wgpu::CommandEncoder, views: &TargetViews, layers: usize) {
        // An empty stack adds no light and transmits the whole scene.
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Clear transparency accumulation"),
            color_attachments: &self.scratch.accumulation[0].attachments(),
            ..Default::default()
        }));
        let mut accumulated = 0;
        for layer in 0..layers {
            let query = (layer + 1).is_multiple_of(PEELS_PER_QUERY) && layer + 1 < layers;
            self.peel(encoder, layer, query);
            accumulated = (layer + 1) % 2;
            if query && !self.pipes.occupancy.more(&self.gpu.state, encoder) {
                break;
            }
        }
        self.pipes
            .composite(encoder, views, &self.composite[accumulated]);
    }
}

impl ViewportGpu {
    pub(crate) fn peel_bytes(&self) -> u64 {
        self.targets
            .values()
            .filter_map(|t| t.peel.as_ref())
            .map(|p| p.bytes)
            .sum::<u64>()
            + self
                .rasters()
                .filter(|raster| raster.peel.is_some())
                .count() as u64
                * FIXED_BYTES
    }

    pub(crate) fn drop_peel(&mut self) -> bool {
        let dropped = self.rasters().any(|raster| raster.peel.is_some());
        for target in self.targets.values_mut() {
            if target.peel.take().is_some() {
                target.drawn = None;
            }
        }
        self.rasters_mut().for_each(|raster| raster.peel = None);
        dropped
    }

    pub(super) fn release_unused_peel(&mut self) {
        let used = self.target_samples_where(|target| target.peel.is_some());
        for raster in self.rasters_mut() {
            if !used[usize::from(raster.samples > 1)] {
                raster.peel = None;
            }
        }
    }

    pub(super) fn prepare_peel(&mut self, view: u32, size: [u32; 2], world: Option<&WorldDraw>) {
        let needed = world.is_some_and(|world| {
            world.looks.iter().any(correct_glass)
                && world.items.iter().any(|(id, _, geometry, _, group, _)| {
                    shown(*group).is_some_and(|k| correct_glass(&world.looks[k]))
                        && geometry.clear
                        && (!geometry.fill.is_empty()
                            || (geometry.released
                                && self.resident.get(id).is_some_and(|b| b.fill_count > 0)))
                })
        }) && (self.raster.samples == 1
            || self
                .state
                .adapter
                .get_texture_format_features(LAYER)
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4));
        if let Some(target) = self.targets.get_mut(&view) {
            if target.size == size && target.peel.is_some() && needed {
                return;
            }
            if target.peel.take().is_some() {
                target.drawn = None;
            }
        }
        self.release_unused_peel();
        let fixed = if self.raster.peel.is_none() {
            FIXED_BYTES
        } else {
            0
        };
        let bytes = Scratch::bytes(size, self.raster.samples) + fixed;
        if !needed || bytes > self.optional_surface_headroom {
            return;
        }
        self.ensure_target(view, size, false);
        let Some(scratch) = Scratch::new(&self.state.device, size, self.raster.samples) else {
            // Allow smaller requests until the next card-memory reading.
            self.optional_surface_headroom = bytes.saturating_sub(1);
            return;
        };
        let target = self.targets.get_mut(&view).unwrap();
        target.peel = Some(scratch);
        target.drawn = None;
        self.optional_surface_headroom -= bytes;
        if self.raster.peel.is_none() {
            self.raster.peel = Some(Pipelines::new(self));
        }
    }

    pub(super) fn sync_peel_shader(&mut self, view: u32) {
        if self
            .targets
            .get(&view)
            .is_some_and(|target| target.peel.is_some())
            && let Some(pipes) = &mut self.raster.peel
        {
            pipes.sync_geometry(
                &self.state.device,
                self.raster.samples,
                self.materials.pipeline().map(|p| &p.shader_source),
            );
        }
    }

    pub(super) fn draw_peeled(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        views: &TargetViews,
        scratch: &Scratch,
        world: &WorldDraw,
        view: u32,
    ) {
        let mut runs = [Runs::default(), Runs::default()];
        let mut triangles = 0usize;
        let options = world
            .looks
            .iter()
            .find(|look| correct_glass(look))
            .map_or_else(Transparency::default, |look| look.advanced.transparency);
        for (b, k) in self.glass_items(world) {
            runs[usize::from(world.looks[k].advanced.transparency.cull)].push(
                &self.fill_arena,
                &b.fill,
                0..b.fill_count,
                Some(&self.looks[&view][k].1),
                self.fill_placement(b),
            );
            triangles += (b.fill_count / 3) as usize;
        }
        let layers = match options.depth {
            PeelDepth::Full => triangles,
            PeelDepth::Shallow => triangles.min(usize::from(options.layers.max(1))),
        };
        let pipes = self.raster.peel.as_ref().unwrap();
        let device = &self.state.device;
        let previous_depth = scratch.depth.each_ref().map(|depth| {
            scene_group(
                device,
                &pipes.scene,
                &self.shadow,
                &self.shadow_sampler,
                &self.materials,
                &self.matcaps,
                (
                    &self.env_light,
                    depth,
                    &self.reflection_placeholder,
                    &self.colour_lut,
                    &self.checker_pictures,
                    &self.point_lists,
                ),
            )
        });
        let opaque_depth = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Opaque scene depth for peeling"),
            layout: &pipes.opaque_layout,
            entries: &[texture_entry(0, &views.dv)],
        });
        let camera = &self.cameras[&view].0;
        Frame {
            gpu: self,
            pipes,
            scratch,
            previous_depth,
            opaque_depth,
            runs,
            cameras: [false, true].map(|first| pipes.camera_group(device, camera, first)),
            composite: scratch
                .accumulation
                .each_ref()
                .map(|front| pipes.composite_group(device, front, &scratch.layer)),
        }
        .draw(encoder, views, layers);
    }
}

fn correct_glass(look: &Look) -> bool {
    look.glass_on() && look.advanced.transparency.mode == TransparencyMode::Correct
}

fn attachment(
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load,
            store: wgpu::StoreOp::Store,
        },
    })
}

fn texture_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn sampled(
    binding: u32,
    samples: u32,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: samples > 1,
        },
        count: None,
    }
}

fn bind_layout(
    device: &wgpu::Device,
    label: &str,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    })
}

fn layout(device: &wgpu::Device, groups: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Operandi transparency"),
        bind_group_layouts: groups,
        push_constant_ranges: &[],
    })
}

fn specialize(source: &str, samples: u32) -> String {
    let (depth, color, arg, index) = if samples > 1 {
        (
            "texture_depth_multisampled_2d",
            "texture_multisampled_2d<f32>",
            ", @builtin(sample_index) sample: u32",
            "i32(sample)",
        )
    } else {
        ("texture_depth_2d", "texture_2d<f32>", "", "0")
    };
    source
        .replace("{depth}", depth)
        .replace("{color}", color)
        .replace("{sample_arg}", arg)
        .replace("{sample}", index)
}

fn shader(device: &wgpu::Device, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Operandi depth peeling"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn color(
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    })
}

fn seed_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    samples: u32,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let opaque = bind_layout(
        device,
        "Opaque depth for peeling",
        &[sampled(0, samples, wgpu::TextureSampleType::Depth)],
    );
    let layout = layout(device, &[&opaque]);
    let parts = PipelineParts {
        device,
        layout: &layout,
        shader,
        samples,
    };
    let unwritten = Some(wgpu::ColorTargetState {
        format: LAYER,
        blend: None,
        write_mask: wgpu::ColorWrites::empty(),
    });
    let seed = pipeline(
        &parts,
        ("fullscreen", "seed_depth"),
        &[],
        &[unwritten.clone(), unwritten],
        Some(wgpu::CompareFunction::Always),
        false,
    );
    (opaque, seed)
}

fn pipeline(
    parts: &PipelineParts<'_>,
    (vertex, fragment): (&str, &str),
    buffers: &[wgpu::VertexBufferLayout<'_>],
    targets: &[Option<wgpu::ColorTargetState>],
    depth: Option<wgpu::CompareFunction>,
    cull: bool,
) -> wgpu::RenderPipeline {
    parts
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: Some(parts.layout),
            vertex: wgpu::VertexState {
                module: parts.shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: parts.shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets,
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: cull.then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: depth.map(|compare| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: true,
                depth_compare: compare,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: parts.samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        })
}
