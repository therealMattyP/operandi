//! The selected polygons of a Wireframe view (#2096).
//!
//! A Wireframe view draws no fill, so selected polygons showed only by
//! their outline. In Polygons mode the active meshes' selected polygons
//! fill with dots locked to the screen: one pixel in four in the full
//! Selection Fill colour, the other three untouched. Both sides of a
//! polygon fill, and polygons over each other light the same pixels, so
//! they never add up. Behind a solid inactive mesh the dots show fainter
//! (VIEW-AND-HIGHLIGHT E1).
use super::storm_marks::may_be_marked;
use super::{LookGroup, PipelineParts, Runs, ViewportGpu, WorldDraw, wgpu};

/// How much of the dots shows through a solid mesh in front of them.
const BEHIND_OPACITY: f32 = 0.3;

/// The vertex-map alpha of a locked polygon that isn't selected: a
/// highlight to every other shader (under half), but not a selection.
pub(crate) const LOCKED_MARK: u8 = 64;

/// Alpha under which a corner is a selection's (`LOCKED_MARK` is above).
const SELECTED_BELOW: f32 = 0.125;

/// The pull toward the eye, as the wire's (`storm_marks`).
const PULL: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: -2,
    slope_scale: -1.,
    clamp: 0.,
};

/// The fragment stages, spliced into the world shader (gpu.rs
/// `world_shader`). Every fourth pixel of a row is lit, and the next row
/// is the same moved two pixels sideways.
const WGSL: &str = concat!(
    "\n// Wireframe views (#2096, gpu/wire_marks.rs): selected polygons as dots.\n",
    "fn op_wire_dot(in: FillOut) -> bool {\n",
    "  let p = vec2<u32>(in.position.xy);\n",
    "  return in.map.a < OP_SELECTED_BELOW && ((p.x + 2u * (p.y & 1u)) & 3u) == 0u;\n",
    "}\n",
    "@fragment fn fs_wire_marks(in: FillOut) -> @location(0) vec4<f32> {\n",
    "  if (!op_wire_dot(in)) { discard; }\n",
    "  return vec4<f32>(in.color.rgb, 1.0);\n",
    "}\n",
    "@fragment fn fs_wire_marks_behind(in: FillOut) -> @location(0) vec4<f32> {\n",
    "  if (!op_wire_dot(in)) { discard; }\n",
    "  let a = OP_BEHIND_OPACITY;\n",
    "  return vec4<f32>(in.color.rgb * a, a);\n",
    "}\n",
);

/// `WGSL` with its numbers filled in.
pub(super) fn wgsl() -> String {
    WGSL.replace("OP_SELECTED_BELOW", &format!("{SELECTED_BELOW:?}"))
        .replace("OP_BEHIND_OPACITY", &format!("{BEHIND_OPACITY:?}"))
}

/// The dots in the open and those behind a solid mesh, for one vertex
/// stage (`vs_fill`, `vs_fill_slim`, or the patches' `vs_patch_fill`,
/// which has no corner buffer).
pub(crate) fn pipelines(
    parts: &PipelineParts,
    entry: &str,
    buffers: &[wgpu::VertexBufferLayout<'_>],
) -> [wgpu::RenderPipeline; 2] {
    [
        ("fs_wire_marks", wgpu::CompareFunction::LessEqual),
        ("fs_wire_marks_behind", wgpu::CompareFunction::Greater),
    ]
    .map(|(fragment, depth_compare)| {
        parts
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi selected polygons in Wireframe"),
                layout: Some(parts.layout),
                vertex: wgpu::VertexState {
                    module: parts.shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: parts.shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                // Both sides fill.
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: false,
                    depth_compare,
                    stencil: Default::default(),
                    bias: PULL,
                }),
                multisample: wgpu::MultisampleState {
                    count: parts.samples,
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
    })
}

impl ViewportGpu {
    /// The active meshes' selected polygons in a Wireframe view
    /// (`Look::dots_selected`). `behind` also draws those a solid mesh
    /// hides, fainter; without it they stay hidden.
    pub(super) fn draw_wire_marks(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        world: &WorldDraw,
        view: u32,
        behind: bool,
    ) {
        let look = &world.looks[LookGroup::Active as usize];
        if !look.dots_selected() {
            return;
        }
        let bound = &self.looks[&view][LookGroup::Active as usize].1;
        pass.set_bind_group(0, &self.cameras[&view].1, &[]);
        let passes = if behind { 2 } else { 1 };
        let marked = || {
            world.items.iter().filter(|(id, _, geometry, _, group, _)| {
                *group == LookGroup::Active && may_be_marked(world, *id, geometry)
            })
        };
        pass.set_bind_group(2, &self.scene_group, &[]);
        for depth in 0..passes {
            let mut runs = [Runs::default(), Runs::default()];
            for (id, _, geometry, ..) in marked() {
                let b = &self.resident[id];
                if b.fill_count == 0 {
                    continue;
                }
                let slot = world.diffuse_slot(geometry);
                for range in self.fill_seen(b, &world.camera, look) {
                    runs[usize::from(b.slim)].push_material(
                        self.fill_arena_of(b),
                        &b.fill,
                        range,
                        Some(bound),
                        self.fill_placement(b),
                        slot,
                    );
                }
            }
            for (runs, pipelines) in runs.into_iter().zip(&self.raster.world.wire_marks) {
                pass.set_pipeline(&pipelines[depth]);
                runs.draw(pass, 1, 3);
            }
        }
        // Subdivision patches (subd_gpu.rs).
        let patched: Vec<_> = marked()
            .filter_map(|(id, ..)| self.resident.get(id))
            .filter_map(|b| b.patches.as_ref().map(|p| (b, p)))
            .collect();
        if patched.is_empty() {
            return;
        }
        pass.set_bind_group(1, bound, &[]);
        pass.set_bind_group(2, &self.patch_scene_group, &[]);
        for pipeline in &self.patch_pipelines().raster.wire_marks[..passes] {
            pass.set_pipeline(pipeline);
            for (b, p) in &patched {
                p.draw_fill(pass, usize::from(b.whole));
            }
        }
    }
}
