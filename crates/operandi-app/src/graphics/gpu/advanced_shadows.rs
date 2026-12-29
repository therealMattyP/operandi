//! Draw the Advanced viewport depth maps from resident mesh geometry.
use super::*;
use crate::graphics::viewport_shadows as shadows;

struct Caster<'a> {
    buffers: &'a ResidentBuffers,
    lighter: bool,
    bounds: Option<shadows::Bounds>,
}

/// The shared Advanced depth array, one layer per shadow projection.
pub(super) struct ShadowMap {
    size: u32,
    pub(super) texture: wgpu::Texture,
    layers: u32,
    // Independently sized scene-light and shadow-projection table.
    pub(super) lights: wgpu::Buffer,
    passes: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
}
/// One matrix per depth pass, separate from the lighting shader's table.
const SHADOW_UNIFORM_SIZE: u64 = 64;
impl ShadowMap {
    pub(super) fn new(
        device: &wgpu::Device,
        size: u32,
        layers: u32,
        lights: Option<wgpu::Buffer>,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Operandi shadow map"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: layers.max(1),
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            size,
            layers,
            texture,
            lights: lights.unwrap_or_else(|| Self::light_buffer(device, 16)),
            passes: Vec::new(),
        }
    }

    fn light_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi viewport lights"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn add_pass(&mut self, device: &wgpu::Device, layout: &wgpu::BindGroupLayout) {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi shadow projection"),
            size: SHADOW_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi shadow pass"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        self.passes.push((uniform, group));
    }
}

impl ViewportGpu {
    pub(crate) fn shadow_bytes(&self) -> u64 {
        shadows::cost(self.shadow.size, self.shadow.layers)
    }

    pub(crate) fn budget_shadows(&mut self, available: u64) -> bool {
        self.shadow_budget = available;
        if self.shadow_bytes() <= available {
            return false;
        }
        self.resize_shadow_map(1, 0);
        true
    }

    pub(super) fn shadow_allocation(&self, world: &WorldDraw) -> (u32, u32) {
        if !world.shadows {
            return (1, 0);
        }
        let options = world.looks[0].advanced;
        let limits = self.state.device.limits();
        let counts = world
            .lights
            .iter()
            .map(|light| shadows::layer_count(light, options.shadow_cascades.count()));
        let layers = counts.clone().sum();
        let (size, capacity) = shadows::allocation(
            options
                .shadow_resolution
                .pixels()
                .min(limits.max_texture_dimension_2d),
            layers,
            limits.max_texture_array_layers,
            self.shadow_budget,
        );
        (size, shadows::admitted_layers(counts, capacity))
    }

    fn resize_shadow_map(&mut self, size: u32, layers: u32) {
        self.shadow = ShadowMap::new(
            &self.state.device,
            size,
            layers,
            Some(self.shadow.lights.clone()),
        );
        self.rebuild_scene_group();
    }

    fn draw_instanced_shadows(&self, pass: &mut wgpu::RenderPass<'_>, world: &WorldDraw) {
        for (b, copies) in self.instanced_batches(world) {
            if b.fill_count == 0 {
                continue;
            }
            let mut runs = Runs::default();
            runs.push(
                self.fill_arena_of(b),
                &b.fill,
                0..b.fill_count,
                None,
                self.wire_placement(b),
            );
            pass.set_pipeline(&self.shadow_pass[2 + usize::from(b.slim)]);
            pass.set_vertex_buffer(1, copies.buffer.slice(..));
            runs.draw_instances(pass, 2, 1, 0..copies.count);
        }
    }

    fn shadow_bounds(&self, world: &WorldDraw, casters: &[Caster<'_>]) -> Option<shadows::Bounds> {
        let bounds = casters
            .iter()
            .fold(None, |acc, caster| union(acc, caster.bounds));
        // Instancer copies drawn by instancing cast from where they are.
        let instanced_cast = world.looks[1].fills();
        if instanced_cast {
            world
                .instances
                .iter()
                .filter_map(|list| {
                    let copies = self.instance_lists.get(&list.id)?;
                    (copies.key == list.key && self.resident.contains_key(&list.id))
                        .then_some(copies.bounds)
                })
                .fold(bounds, union)
        } else {
            bounds
        }
    }

    pub(super) fn shadow_pass(&mut self, world: &WorldDraw, encoder: &mut wgpu::CommandEncoder) {
        let (size, layers) = self.shadow_allocation(world);
        if layers > 0 && (self.shadow.size != size || self.shadow.layers < layers) {
            self.resize_shadow_map(size, layers);
        }
        let max_bytes = self.state.device.limits().max_storage_buffer_binding_size as usize;
        // IES tables (viewport_ies.rs) follow the shadow projections.
        let tables = crate::graphics::viewport_ies::rows_needed(&world.lights);
        let light_limit = (max_bytes / 16).saturating_sub(1 + layers as usize * 5 + tables) / 6;
        let lights = &world.lights[..world.lights.len().min(light_limit)];
        let rows = 1 + lights.len() * 6 + layers as usize * 5 + tables;
        if self.shadow.lights.size() < (rows * 16) as u64 {
            self.shadow.lights = ShadowMap::light_buffer(&self.state.device, (rows * 16) as u64);
            self.rebuild_scene_group();
        }
        let mut packet = vec![[lights.len() as f32, 1. / size as f32, 0., 0.]];
        if layers == 0 {
            packet.extend(lights.iter().flat_map(|light| light.rows));
            crate::graphics::viewport_ies::append_tables(&mut packet, lights);
            self.write_lights(&packet);
            return;
        }
        while self.shadow.passes.len() < layers as usize {
            self.shadow
                .add_pass(&self.state.device, &self.shadow_pass_layout);
        }
        // Each caster, and whether its see-through polygons cast lighter
        // shadows (viewport transparency on in its look: Advanced, Show
        // Material Transparency on; Jason, 2026-11-14, VT-Q07).
        let casters: Vec<_> = world
            .items
            .iter()
            .filter_map(|(id, _, _, _, group, _)| {
                let look = &world.looks[shown(*group)?];
                let b = self.resident.get(id)?;
                // VM-Q10: cut-outs (drawn in Advanced only) cast a shadow
                // lighter by the share they cut away.
                let lighter = look.shows_textures()
                    && ((b.clear && look.glass_on())
                        || (b.cut && look.style.shadows() && look.advanced.detail == Detail::Full));
                (look.fills() && (b.fill_count > 0 || b.patches.is_some())).then(|| {
                    let patches = b
                        .patches
                        .as_ref()
                        .and_then(|p| moved_bounds(p.bounds(), b.built.as_mat4()));
                    let bounds = moved_bounds(union(b.bounds, patches), b.matrix);
                    Caster {
                        buffers: b,
                        lighter,
                        bounds,
                    }
                })
            })
            .collect();
        let bounds = self.shadow_bounds(world, &casters);
        let cascades = world.looks[0].advanced.shadow_cascades.count();
        let mut projections = Vec::new();
        for light in lights {
            let mut rows = light.rows;
            let count = shadows::layer_count(light, cascades);
            let first = projections.len() as u32;
            if let Some(bounds) = bounds
                && count > 0
                && first + count <= layers
            {
                rows[5][2] = first as f32;
                rows[5][3] = count as f32;
                projections.extend(shadows::project(light, bounds, &world.camera, count, size));
            }
            packet.extend(rows);
        }
        packet.extend(projections.iter().flat_map(shadows::Projection::rows));
        crate::graphics::viewport_ies::append_tables(&mut packet, lights);
        self.write_lights(&packet);
        for (layer, projection) in projections.iter().enumerate() {
            let (uniform, group) = &self.shadow.passes[layer];
            let matrix = projection.matrix.to_cols_array().map(f32::to_le_bytes);
            self.state
                .queue
                .write_buffer(uniform, 0, matrix.as_flattened());
            let view = self
                .shadow
                .texture
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
            let mut pass = begin_shadow_pass(encoder, &view);
            pass.set_bind_group(0, group, &[]);
            let visible = casters
                .iter()
                .filter(|caster| {
                    caster
                        .bounds
                        .is_none_or(|bounds| projection.intersects(bounds))
                })
                .map(|caster| (caster.buffers, caster.lighter))
                .collect::<Vec<_>>();
            self.draw_shadow_casters(world, &visible, group, &mut pass);
        }
    }

    fn write_lights(&self, packet: &[[f32; 4]]) {
        let bytes: Vec<_> = packet
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        self.state
            .queue
            .write_buffer(&self.shadow.lights, 0, &bytes);
    }

    fn draw_shadow_casters(
        &self,
        world: &WorldDraw,
        casters: &[(&ResidentBuffers, bool)],
        group: &wgpu::BindGroup,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let mut runs = [Runs::default(), Runs::default()];
        for (b, _) in casters
            .iter()
            .filter(|(b, clear)| !clear && b.fill_count > 0)
        {
            runs[usize::from(b.slim)].push(
                self.fill_arena_of(b),
                &b.fill,
                0..b.fill_count,
                None,
                self.wire_placement(b),
            );
        }
        for (runs, pipeline) in runs.into_iter().zip(&self.shadow_pass) {
            pass.set_pipeline(pipeline);
            runs.draw(pass, 2, 1);
        }
        if world.looks[1].fills() {
            self.draw_instanced_shadows(pass, world);
        }
        // Subdivision polygons drawn as patches cast from their patches
        // (subd_gpu.rs `PATCH_SHADOW_SHADER`).
        let patched = |clear: bool| {
            casters
                .iter()
                .filter(move |(_, c)| *c == clear)
                .filter_map(|(b, _)| b.patches.as_ref())
        };
        if let Some(pipelines) = &self.patch_pipelines
            && patched(false).next().is_some()
        {
            pass.set_pipeline(&pipelines.shadow);
            pass.set_bind_group(0, group, &[]);
            for p in patched(false) {
                p.draw_shadow(pass);
            }
        }
        // Items with see-through polygons: a dithered depth pass that
        // leaves out a share of texels equal to how much shows through, so
        // the lookup's 3×3 filter sees a lighter shadow. Scenes without
        // them never get here.
        if casters.iter().any(|(_, clear)| *clear) {
            let table = self
                .state
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Operandi see-through shadows"),
                    layout: &self.shadow_clear_layout,
                    entries: &[self.materials.shadow_entry(0)],
                });
            pass.set_pipeline(&self.shadow_clear_pass);
            pass.set_bind_group(0, group, &[]);
            pass.set_bind_group(2, &table, &[]);
            let mut runs = Runs::default();
            for (b, _) in casters
                .iter()
                .filter(|(b, clear)| *clear && b.fill_count > 0)
            {
                runs.push(
                    &self.fill_arena,
                    &b.fill,
                    0..b.fill_count,
                    None,
                    self.wire_placement(b),
                );
            }
            runs.draw(pass, 3, 1);
            if let Some(pipelines) = &self.patch_pipelines
                && patched(true).next().is_some()
            {
                pass.set_pipeline(&pipelines.shadow_clear);
                pass.set_bind_group(0, group, &[]);
                pass.set_bind_group(2, &table, &[]);
                for p in patched(true) {
                    p.draw_shadow(pass);
                }
            }
        }
    }
}

fn begin_shadow_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Operandi shadow map"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}
