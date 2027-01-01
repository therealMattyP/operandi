//! The selected polygons' outlines as the wire's own strokes, drawn again in
//! the selection colour (gpu_scene/picked_strokes.rs).
use super::*;
use crate::gpu_scene::PickedStrokes;
use std::ops::Range;

/// The vertex stages, spliced into the world shader (`world_shader`). A
/// record's first byte says which selected polygons its stroke outlines
/// (`EdgeVertex::picked`); the others draw nothing. The placement is a
/// whole selected item's outline's (`Shared::WholeOutline`), whose colour and
/// width these have, but an outline never fades.
const WGSL: &str = "
// Only the polygon across is selected: from its end to its start, as that
// polygon's own side runs, so the same pixels are covered.
fn picked_main(i: u32, a: vec3<f32>, b: vec3<f32>, q: vec4<u32>, share: f32) -> Out {
  if (q.x == 0u) { var out: Out; out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0); return out; }
  let k = highlight_k(stroke_k(stroke_q(q, i)));
  let across = q.x == {across};
  var out = edge_out(select(a, b, across), select(b, a, across), k, place.sel_wire);
  out.color.a = twice(out.color.a * share, select(f32(q.x), 1.0, across));
  return out;
}
@vertex fn vs_stroke_picked(@builtin(vertex_index) i: u32, @location(0) a: vec3<f32>, @location(1) b: vec3<f32>, @location(2) q: vec4<u32>) -> Out { return picked_main(i, a, b, q, 1.0); }
@vertex fn vs_stroke_picked_xray(@builtin(vertex_index) i: u32, @location(0) a: vec3<f32>, @location(1) b: vec3<f32>, @location(2) q: vec4<u32>) -> Out { return picked_main(i, a, b, q, cam.view.w); }
";

pub(super) fn wgsl() -> String {
    WGSL.replace("{across}", &format!("{}u", crate::gpu_scene::PICKED_ACROSS))
}

/// The pipelines: the outlines in sight, and the selection x-ray's.
pub(super) struct PickedPipelines {
    plain: wgpu::RenderPipeline,
    xray: wgpu::RenderPipeline,
}
impl PickedPipelines {
    pub fn new(parts: &PipelineParts, attributes: &[wgpu::VertexAttribute]) -> Self {
        let make = |entry, xray| {
            let buffer = (EDGE_STRIDE, attributes);
            resident_pipeline(parts, entry, buffer, false, false, xray, false)
        };
        Self {
            plain: make("vs_stroke_picked", false),
            xray: make("vs_stroke_picked_xray", true),
        }
    }
}

/// Which of an item's strokes are outlines.
#[derive(Clone, Debug, Default)]
pub(super) struct PickedWire {
    /// The stretches of the wire that hold them.
    runs: Vec<Range<u32>>,
    count: u32,
}
impl PickedWire {
    pub fn of(picked: Option<&PickedStrokes>) -> Self {
        picked.map_or_else(Self::default, |p| Self {
            runs: p.runs(),
            count: p.count(),
        })
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

impl ViewportGpu {
    /// Draws `b`'s selected polygons' outlines, if its wire has them, then
    /// sets `back`, with the item's own placement (group 3) left for the
    /// caller to set.
    pub(super) fn draw_picked_wire(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        b: &ResidentBuffers,
        xray: bool,
        back: &wgpu::RenderPipeline,
    ) {
        let Store::Own(chunks) = &*b.edges else {
            return;
        };
        let pipelines = &self.raster.world.picked;
        pass.set_bind_group(3, self.shared_placement(b, Shared::WholeOutline), &[]);
        pass.set_pipeline(if xray {
            &pipelines.xray
        } else {
            &pipelines.plain
        });
        let corners = crate::gpu_scene::STROKE_CORNERS as u32;
        for run in &b.picked.runs {
            chunks.draw_instances(pass, corners, run.clone());
        }
        pass.set_pipeline(back);
    }
    /// Whether `b`'s outlines show through surfaces (`XRAY_STROKES_MOST`).
    pub(super) fn picked_xray_shows(b: &ResidentBuffers) -> bool {
        !b.picked.is_empty() && xray_shows(b.picked.count)
    }
}
