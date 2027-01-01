//! Opaque scene snapshots for screen-space reflections (Advanced viewport §5).
use super::*;
use crate::view::advanced_view::ScreenReflections;

const BINDING: u32 = BEHIND_BINDING + 1;
const TILE: u32 = 8;

pub(super) struct Snapshot(wgpu::Buffer);

impl Snapshot {
    fn bytes(size: [u32; 2]) -> u64 {
        // One pair of u32s for the extent and one for each color/depth pixel.
        (1 + u64::from(size[0]) * u64::from(size[1])) * 8
    }

    pub fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        Self(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Viewport reflection snapshot"),
            size: Self::bytes(size),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        }))
    }

    pub fn binding(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.0.as_entire_binding(),
        }
    }
}

fn texture_binding(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

pub(super) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(super) fn world_shader() -> String {
    include_str!("screen_reflections.wgsl").replace("{binding}", &BINDING.to_string())
}

fn capture_shader(samples: u32) -> String {
    let (color, depth) = if samples > 1 {
        (
            "texture_multisampled_2d<f32>",
            "texture_depth_multisampled_2d",
        )
    } else {
        ("texture_2d<f32>", "texture_depth_2d")
    };
    include_str!("screen_reflection_capture.wgsl")
        .replace("{color}", color)
        .replace("{depth}", depth)
        .replace("{samples}", &samples.to_string())
        .replace("{tile}", &TILE.to_string())
}

pub(super) struct Capture(wgpu::ComputePipeline);

impl Capture {
    fn new(device: &wgpu::Device, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Viewport reflection capture"),
            source: wgpu::ShaderSource::Wgsl(capture_shader(samples).into()),
        });
        Self(
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Viewport reflection capture"),
                layout: None,
                module: &shader,
                entry_point: Some("capture"),
                compilation_options: Default::default(),
                cache: None,
            }),
        )
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &TargetViews,
        output: &Snapshot,
        size: [u32; 2],
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Viewport reflection capture inputs"),
            layout: &self.0.get_bind_group_layout(0),
            entries: &[
                texture_binding(0, source.mv.as_ref().unwrap_or(&source.cv)),
                texture_binding(1, &source.dv),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: output.0.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Viewport reflection capture"),
            ..Default::default()
        });
        pass.set_pipeline(&self.0);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size[0].div_ceil(TILE), size[1].div_ceil(TILE), 1);
    }
}

fn receives(look: Look) -> bool {
    look.style.shadows()
        && look.advanced.detail.shadows()
        && !look.see_through()
        && look.advanced.screen_reflections != ScreenReflections::Off
}

impl ViewportGpu {
    pub(crate) fn screen_reflection_bytes(&self) -> u64 {
        self.targets
            .values()
            .filter_map(|target| target.screen_reflections.as_ref())
            .map(|snapshot| snapshot.0.size())
            .sum()
    }

    pub(super) fn drop_screen_reflections(&mut self) -> bool {
        let mut dropped = false;
        for target in self.targets.values_mut() {
            if target.screen_reflections.take().is_some() {
                target.drawn = None;
                dropped = true;
            }
        }
        self.rasters_mut()
            .for_each(|raster| raster.reflection_capture = None);
        dropped
    }

    pub(super) fn release_unused_reflection_capture(&mut self) {
        let used = self.target_samples_where(|target| target.screen_reflections.is_some());
        for raster in self.rasters_mut() {
            if !used[usize::from(raster.samples > 1)] {
                raster.reflection_capture = None;
            }
        }
    }

    pub(super) fn prepare_screen_reflections(
        &mut self,
        view: u32,
        size: [u32; 2],
        world: Option<&WorldDraw>,
    ) {
        let enabled =
            world.is_some_and(|world| {
                let eligible = world.looks.map(receives);
                world.items.iter().any(|(_, _, _, _, group, _)| {
                    shown(*group).is_some_and(|index| eligible[index])
                }) || (eligible[1] && !world.instances.is_empty())
            });
        if let Some(target) = self.targets.get_mut(&view) {
            if target.size == size && target.screen_reflections.is_some() && enabled {
                return;
            }
            if target.screen_reflections.take().is_some() {
                target.drawn = None;
            }
        }
        let bytes = Snapshot::bytes(size);
        let limits = self.state.device.limits();
        if !enabled
            || bytes > self.optional_surface_headroom
            || bytes > u64::from(limits.max_storage_buffer_binding_size)
            || bytes > limits.max_buffer_size
        {
            self.release_unused_reflection_capture();
            return;
        }
        self.ensure_target(view, size, false);
        let target = self.targets.get_mut(&view).unwrap();
        target.drawn = None;
        target.screen_reflections = Some(Snapshot::new(&self.state.device, size));
        self.optional_surface_headroom -= bytes;
        self.raster
            .reflection_capture
            .get_or_insert_with(|| Capture::new(&self.state.device, self.raster.samples));
    }

    pub(super) fn reflect_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        snapshot: &Snapshot,
        source: &TargetViews,
        world: &WorldDraw,
        view: u32,
    ) {
        self.raster.reflection_capture.as_ref().unwrap().draw(
            &self.state.device,
            encoder,
            source,
            snapshot,
            self.targets[&view].size,
        );
        let groups = [&self.shadow_sample_layout, &self.patch_scene_layout].map(|layout| {
            scene_group(
                &self.state.device,
                layout,
                &self.shadow,
                &self.shadow_sampler,
                &self.materials,
                &self.matcaps,
                (
                    &self.env_light,
                    &self.behind.view,
                    snapshot,
                    &self.colour_lut,
                    &self.checker_pictures,
                    &self.point_lists,
                ),
            )
        });
        // Reuse the opaque fill shaders and their exact material normals,
        // roughness and Fresnel. The existing depth rejects hidden surfaces.
        let mut pass = Self::surface_pass(encoder, source, false, false);
        self.draw_solids(&mut pass, world, view, [&groups[0], &groups[1]]);
    }
}

#[cfg(test)]
#[test]
fn screen_reflection_capture_validates_with_and_without_msaa() {
    use wgpu::naga;
    for samples in [1, 4] {
        let source = capture_shader(samples);
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{error:?}"));
    }
}
