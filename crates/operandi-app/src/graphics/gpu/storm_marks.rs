//! Highlighted polygons over rendered pictures (Storm #1229, Cycles #2105).
//!
//! Storm draws a Storm view's surfaces, so the view draws no fill of its
//! own (cycles_view.rs `storm_raster_look`), only the wire. Selected
//! polygons then showed only as their wire. Here the fill of the items
//! that have highlighted polygons (selected, symmetry selected or locked:
//! map alpha under half, gpu_scene.rs `marked`; or a whole selected item) is drawn
//! again with every other polygon dropped, see-through over the picture,
//! depth-tested against the viewport depth and pulled a little toward the
//! eye, as the wire is. Cycles supplies the colour over raster depth.
use super::{PipelineParts, Runs, ViewportGpu, WorldDraw, shown, wgpu};

/// How much of the highlight colour covers Storm's picture: enough to read
/// as selected with the surface's own shading still showing (provisional,
/// #1229; Operandi's own fill shades the highlight instead).
const OPACITY: f32 = 0.5;

/// The pull toward the eye, in the depth buffer's steps and per unit of
/// slope: the overlay fill's and the wire's (`resident_pipeline`).
const PULL_STEPS: i32 = -2;
const PULL_SLOPE: f32 = -1.;

/// The fragment stage, spliced into the world shader (gpu.rs
/// `world_shader`).
const WGSL: &str = concat!(
    "\n// Storm views (#1229, gpu/storm_marks.rs): only highlighted polygons,\n",
    "// see-through over the picture, premultiplied.\n",
    "@fragment fn fs_fill_marks(in: FillOut) -> @location(0) vec4<f32> {\n",
    "  if (in.map.a >= 0.5) { discard; }\n",
    "  let dot = op_dot_colour(in.map.a);\n",
    "  let selected = op_dotted(in.map.a);\n",
    "  let a = OP_STORM_MARK_OPACITY * select(1.0, dot.w, selected);\n",
    "  return vec4<f32>(select(in.color.rgb, dot.rgb, selected) * a, a);\n",
    "}\n",
);

/// `WGSL` with its opacity filled in.
pub(super) fn wgsl() -> String {
    WGSL.replace("OP_STORM_MARK_OPACITY", &format!("{OPACITY:?}"))
}

/// The pipeline for a stored or patch fill.
pub(in crate::graphics) fn pipeline(
    parts: &PipelineParts,
    entry: &str,
    buffers: &[wgpu::VertexBufferLayout<'_>],
) -> wgpu::RenderPipeline {
    parts
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi highlighted polygons over rendered picture"),
            layout: Some(parts.layout),
            vertex: wgpu::VertexState {
                module: parts.shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: parts.shader,
                entry_point: Some("fs_fill_marks"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: PULL_STEPS,
                    slope_scale: PULL_SLOPE,
                    clamp: 0.,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: parts.samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        })
}

/// Whether item `id`'s geometry may hold highlighted polygons: a whole
/// selected item, a mesh with selected polygons' sides, or lists already
/// given back to the card (which can't say, so they draw).
pub(super) fn may_be_marked(
    world: &WorldDraw,
    id: u64,
    geometry: &crate::gpu_scene::ItemGeometry,
) -> bool {
    world.whole_selected.contains(&id)
        || geometry.released
        || !geometry.highlight.is_empty()
        || !geometry.highlight_strokes.is_empty()
        || geometry.picked.as_ref().is_some_and(|p| p.count() > 0)
}

impl ViewportGpu {
    /// The highlighted polygons of the groups drawn under a rendered picture
    /// (`Look::marks_only`). Draws nothing in any other view.
    pub(super) fn draw_storm_marks(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        world: &WorldDraw,
        view: u32,
    ) {
        if !world.looks.iter().any(|look| look.marks_only) {
            return;
        }
        let looks = &self.looks[&view];
        pass.set_bind_group(0, &self.cameras[&view].1, &[]);
        pass.set_bind_group(2, &self.scene_group, &[]);
        let mut runs = [Runs::default(), Runs::default()];
        for (id, _, geometry, _, group, _) in &world.items {
            let Some(k) = shown(*group) else { continue };
            let b = &self.resident[id];
            let look = &world.looks[k];
            if b.fill_count == 0 || !look.marks_only || !may_be_marked(world, *id, geometry) {
                continue;
            }
            let slot = world.diffuse_slot(geometry);
            for range in self.fill_seen(b, &world.camera, look) {
                runs[usize::from(b.slim)].push_material(
                    self.fill_arena_of(b),
                    &b.fill,
                    range,
                    Some(&looks[k].1),
                    self.fill_placement(b),
                    slot,
                );
            }
        }
        for (runs, pipeline) in runs.into_iter().zip(&self.raster.world.storm_marks) {
            pass.set_pipeline(pipeline);
            runs.draw(pass, 1, 3);
        }
        if let Some(pipelines) = &self.patch_pipelines {
            pass.set_pipeline(&pipelines.raster.marks);
            pass.set_bind_group(2, &self.patch_scene_group, &[]);
            for (id, _, geometry, _, group, _) in &world.items {
                let Some(k) = shown(*group) else { continue };
                let b = &self.resident[id];
                if let Some(patches) = &b.patches
                    && world.looks[k].marks_only
                    && may_be_marked(world, *id, geometry)
                {
                    pass.set_bind_group(1, &looks[k].1, &[]);
                    patches.draw_fill(pass, usize::from(b.whole));
                }
            }
        }
    }
}
