//! The light grid of a drawn volume (volume_gpu.rs): how much of the
//! light reaches each cell, worked out on the graphics card by marching
//! from the cell toward the light through the smoke (`light_grid` in the
//! volume shader). The ray marcher reads it with one lookup per sample,
//! so shadows reach far through the smoke at any budget, and a grid is
//! made again only when the volume or its light changes (#1896).
use egui_wgpu::wgpu;
use std::collections::HashMap;

/// Most cells along the grid's longest side.
pub(crate) const MOST_CELLS: f64 = 128.0;

/// The grid's cells per axis for a drawn box of `dims` texels.
pub(crate) fn grid_size(dims: glam::DVec3) -> [u32; 3] {
    let cell = (dims.max_element() / MOST_CELLS).ceil().max(1.0);
    (dims / cell)
        .ceil()
        .max(glam::DVec3::ONE)
        .as_uvec3()
        .to_array()
}

/// What a grid was made from: a grid is made again when it changes.
#[derive(Clone, PartialEq)]
pub(crate) struct Made {
    /// The bricks' and deformation field's addresses.
    pub(crate) sources: [usize; 2],
    /// The grid's cells per axis (`grid_size`).
    pub(crate) size: [u32; 3],
    /// The settings that shade it: box size, density, shadow strength and
    /// reach, light direction, rest box, field.
    pub(crate) settings: Vec<u32>,
}

struct Grid {
    made: Made,
    view: wgpu::TextureView,
    /// The frame it was last drawn in.
    used: u64,
}

/// The textures a grid is made from, bound as the ray marcher binds them.
pub(crate) struct Sources<'a> {
    pub(crate) settings: &'a wgpu::Buffer,
    pub(crate) atlas: &'a wgpu::TextureView,
    pub(crate) indirection: &'a wgpu::TextureView,
    pub(crate) sampler: &'a wgpu::Sampler,
    pub(crate) field: &'a wgpu::TextureView,
}

pub(crate) struct LightGrids {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    /// By item.
    grids: HashMap<u64, Grid>,
}

impl LightGrids {
    pub(crate) fn new(device: &wgpu::Device, shader: &wgpu::ShaderModule) -> Self {
        let compute = wgpu::ShaderStages::COMPUTE;
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        };
        let float = |filterable| wgpu::TextureSampleType::Float { filterable };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi VDB light grid"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture(2, float(true)),
                texture(3, wgpu::TextureSampleType::Uint),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: compute,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(7, float(false)),
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: compute,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D3,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi VDB light grid"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Operandi VDB light grid"),
            layout: Some(&pipeline_layout),
            module: shader,
            entry_point: Some("light_grid"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            pipeline,
            layout,
            grids: HashMap::new(),
        }
    }

    /// Item `item`'s grid, made again on `encoder` when `made` differs
    /// from what it was made from.
    pub(crate) fn grid(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        item: u64,
        made: Made,
        sources: Sources<'_>,
        frame: u64,
    ) -> &wgpu::TextureView {
        let current = self.grids.get(&item).is_some_and(|g| g.made == made);
        if !current {
            let view = self.make(device, encoder, made.size, sources);
            self.grids.insert(
                item,
                Grid {
                    made,
                    view,
                    used: frame,
                },
            );
        }
        let grid = self.grids.get_mut(&item).expect("made above");
        grid.used = frame;
        &grid.view
    }

    fn make(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 3],
        s: Sources<'_>,
    ) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Operandi VDB light grid"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: size[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi VDB light grid"),
            layout: &self.layout,
            entries: &[
                entry(1, s.settings.as_entire_binding()),
                entry(2, wgpu::BindingResource::TextureView(s.atlas)),
                entry(3, wgpu::BindingResource::TextureView(s.indirection)),
                entry(5, wgpu::BindingResource::Sampler(s.sampler)),
                entry(7, wgpu::BindingResource::TextureView(s.field)),
                entry(9, wgpu::BindingResource::TextureView(&view)),
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Operandi VDB light grid"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        let groups = size.map(|n| n.div_ceil(4));
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        view
    }

    /// Grids of items not drawn for a while leave the card.
    pub(crate) fn forget_unused(&mut self, now: u64) {
        self.grids.retain(|_, g| now.saturating_sub(g.used) < 120);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_keeps_the_boxs_proportions_within_its_cell_limit() {
        assert_eq!(grid_size(glam::DVec3::new(64.0, 32.0, 8.0)), [64, 32, 8]);
        let big = grid_size(glam::DVec3::new(400.0, 200.0, 100.0));
        assert_eq!(big, [100, 50, 25]);
        assert_eq!(grid_size(glam::DVec3::new(0.5, 0.5, 0.5)), [1, 1, 1]);
    }
}
