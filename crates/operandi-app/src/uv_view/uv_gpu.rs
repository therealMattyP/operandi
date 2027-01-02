//! The UV view's polygons, edges and points drawn by the graphics card
//! (2026-12-02: on a ~486k-quad mesh, drawing them as egui shapes took
//! seconds a frame). The view's map is turned into vertex data once per
//! mesh version (and once per selection change for what the selection
//! colours), kept on the card, and drawn every frame with only the view's
//! pan and zoom as a uniform. It draws inside egui's own render pass
//! through a paint callback, in the same order and colours as the shapes
//! it replaces, so the UI drawn after it (handles, lasso, header) stays on
//! top.
//!
//! Two kinds of layer:
//! - fills: triangles, one colour per corner (premultiplied, like egui),
//!   or only the screen's dots inside them (the selected polygons);
//! - segments: a line from `a` to `b` with a width in points, drawn as a
//!   quad around it with round, anti-aliased ends. A point is a segment
//!   whose ends are the same (the Vertex mode dots).
use eframe::egui::{Color32, Rect};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

/// Bytes per fill corner: U, V (f32) and an RGBA8 colour.
const FILL_STRIDE: u64 = 12;
/// Bytes per segment: a, b (2 x f32 each), RGBA8 colour, half width (f32).
const SEGMENT_STRIDE: u64 = 24;
/// The anti-aliased edge around a segment, in pixels (as egui feathers
/// its lines by about one pixel).
const FEATHER_PX: f32 = 1.0;

#[cfg(test)]
thread_local! { pub(crate) static UPLOAD_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

static NEXT_LAYER: AtomicU64 = AtomicU64::new(1);

/// One layer of vertex data in UV space.
pub(crate) struct Layer {
    /// Unique per layer: the card keeps its buffer under this id.
    id: u64,
    kind: Kind,
    life: Arc<()>,
    revision: u64,
    dirty_bytes: Vec<Range<usize>>,
    bytes: Vec<u8>,
    count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Fill,
    /// A fill of which one pixel in four draws, the 3D view's dots
    /// (graphics/gpu/selection_dots.rs, SFT-06).
    Dots,
    Segments,
}

impl Layer {
    /// Called only with exclusive access; older queued draws keep their
    /// original layer. Width and colour stay in the unchanged record tail.
    pub(super) fn patch_segments(
        &mut self,
        segments: &[(glam::DVec2, glam::DVec2)],
        ranges: &[Range<usize>],
    ) {
        self.dirty_bytes.clear();
        self.revision += 1;
        for range in ranges {
            let stride = SEGMENT_STRIDE as usize;
            for i in range.clone() {
                let (a, b) = segments[i];
                let start = i * stride;
                let endpoints = [a.x, a.y, b.x, b.y].map(|v| (v as f32).to_ne_bytes());
                let bytes = endpoints.as_flattened();
                self.bytes[start..start + bytes.len()].copy_from_slice(bytes);
            }
            let bytes = range.start * stride..range.end * stride;
            if let Some(last) = self.dirty_bytes.last_mut()
                && last.end == bytes.start
            {
                last.end = bytes.end;
            } else {
                self.dirty_bytes.push(bytes);
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

fn colour_bytes(c: Color32) -> [u8; 4] {
    c.to_array()
}

/// Builds a fill layer: triangles in UV space.
#[derive(Default)]
pub(crate) struct Fills {
    bytes: Vec<u8>,
    count: u32,
}

impl Fills {
    /// A polygon, which may be concave.
    pub fn polygon(&mut self, uv: &[glam::DVec2], colour: Color32) {
        let c = colour_bytes(colour);
        for triangle in operandi_core::uv_triangles::uv_triangles(uv) {
            for p in triangle.map(|i| uv[i]) {
                self.bytes.extend_from_slice(&(p.x as f32).to_ne_bytes());
                self.bytes.extend_from_slice(&(p.y as f32).to_ne_bytes());
                self.bytes.extend_from_slice(&c);
                self.count += 1;
            }
        }
    }
    pub fn finish(self) -> Arc<Layer> {
        self.finish_as(Kind::Fill)
    }
    /// The polygons as dots, so what is under them stays visible.
    pub fn finish_dots(self) -> Arc<Layer> {
        self.finish_as(Kind::Dots)
    }
    fn finish_as(self, kind: Kind) -> Arc<Layer> {
        Arc::new(Layer {
            id: NEXT_LAYER.fetch_add(1, Ordering::Relaxed),
            life: Arc::default(),
            revision: 0,
            dirty_bytes: Vec::new(),
            kind,
            bytes: self.bytes,
            count: self.count,
        })
    }
}

/// Builds a segment layer.
#[derive(Default)]
pub(crate) struct Segments {
    bytes: Vec<u8>,
    count: u32,
}

impl Segments {
    /// A line `width` points wide from `a` to `b` (UV).
    pub fn line(&mut self, a: glam::DVec2, b: glam::DVec2, width: f32, colour: Color32) {
        for v in [a.x, a.y, b.x, b.y] {
            self.bytes.extend_from_slice(&(v as f32).to_ne_bytes());
        }
        self.bytes.extend_from_slice(&colour_bytes(colour));
        self.bytes.extend_from_slice(&(width * 0.5).to_ne_bytes());
        self.count += 1;
    }
    /// A round dot `radius` points across at `p` (UV).
    pub fn dot(&mut self, p: glam::DVec2, radius: f32, colour: Color32) {
        self.line(p, p, radius * 2., colour);
    }
    pub fn finish(self) -> Arc<Layer> {
        Arc::new(Layer {
            id: NEXT_LAYER.fetch_add(1, Ordering::Relaxed),
            life: Arc::default(),
            revision: 0,
            dirty_bytes: Vec::new(),
            kind: Kind::Segments,
            bytes: self.bytes,
            count: self.count,
        })
    }
}

/// One UV view's draw this frame: the layers in order, and where the view
/// looks.
pub(crate) struct UvPaint {
    /// The view, so each view keeps its own uniform.
    pub view: u32,
    /// The view's rect in points.
    pub rect: Rect,
    /// The UV point at the rect's centre and the zoom (points per UV unit),
    /// as `UvView`.
    pub center: glam::DVec2,
    pub zoom: f64,
    pub format: wgpu::TextureFormat,
    pub layers: Vec<Arc<Layer>>,
}

/// What lives on the card between frames (egui's callback resources).
struct LayerBuffer {
    life: Weak<()>,
    revision: u64,
    buffer: wgpu::Buffer,
}

struct Resources {
    fill: wgpu::RenderPipeline,
    dots: wgpu::RenderPipeline,
    segments: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// Per view: its uniform buffer and bind group.
    views: HashMap<u32, (wgpu::Buffer, wgpu::BindGroup)>,
    /// Per layer id: its buffer, while the layer is still alive on the CPU
    /// side (the memo dropping it frees the buffer at the next prepare).
    buffers: HashMap<u64, LayerBuffer>,
}

const SHADER: &str = r#"
struct View {
  // The UV point at the view's centre; the view's centre in pixels from
  // the viewport's top left; pixels per UV unit; pixels per point.
  center: vec2<f32>,
  origin: vec2<f32>,
  viewport: vec2<f32>,
  zoom: f32,
  ppp: f32,
  srgb: f32,
  _pad0: f32,
  _pad1: f32,
  _pad2: f32,
};
@group(0) @binding(0) var<uniform> view: View;

fn to_px(uv: vec2<f32>) -> vec2<f32> {
  let d = (uv - view.center) * view.zoom;
  return view.origin + vec2<f32>(d.x, -d.y);
}
fn to_clip(px: vec2<f32>) -> vec4<f32> {
  return vec4<f32>(px.x / view.viewport.x * 2.0 - 1.0, 1.0 - px.y / view.viewport.y * 2.0, 0.0, 1.0);
}
fn linear_from_gamma(c: vec3<f32>) -> vec3<f32> {
  let lower = c / vec3<f32>(12.92);
  let higher = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
  return select(higher, lower, c < vec3<f32>(0.04045));
}
fn out_colour(c: vec4<f32>) -> vec4<f32> {
  if (view.srgb > 0.5) { return vec4<f32>(linear_from_gamma(c.rgb), c.a); }
  return c;
}

struct FillOut { @builtin(position) position: vec4<f32>, @location(0) colour: vec4<f32> };
@vertex fn fill_vs(@location(0) uv: vec2<f32>, @location(1) colour: vec4<f32>) -> FillOut {
  var out: FillOut;
  out.position = to_clip(to_px(uv));
  out.colour = colour;
  return out;
}
@fragment fn fill_fs(in: FillOut) -> @location(0) vec4<f32> { return out_colour(in.colour); }
// The 3D view's dots (graphics/gpu/selection_dots.rs op_dot_cover).
@fragment fn dots_fs(in: FillOut) -> @location(0) vec4<f32> {
  let p = vec2<u32>(in.position.xy);
  if (((p.x + 2u * (p.y & 1u)) & 3u) != 0u) { discard; }
  return out_colour(in.colour);
}

struct SegOut {
  @builtin(position) position: vec4<f32>,
  @location(0) colour: vec4<f32>,
  // Along the segment and across it, in pixels from `a`.
  @location(1) local: vec2<f32>,
  // The segment's length and half width, in pixels.
  @location(2) size: vec2<f32>,
};
@vertex fn seg_vs(
  @builtin(vertex_index) corner: u32,
  @location(0) a: vec2<f32>,
  @location(1) b: vec2<f32>,
  @location(2) colour: vec4<f32>,
  @location(3) half_width: f32,
) -> SegOut {
  let pa = to_px(a);
  let pb = to_px(b);
  let d = pb - pa;
  let len = length(d);
  var dir = vec2<f32>(1.0, 0.0);
  if (len > 1e-4) { dir = d / len; }
  let n = vec2<f32>(-dir.y, dir.x);
  let hw = half_width * view.ppp;
  let reach = hw + FEATHER;
  // Two triangles: corners (s, t) with s 0 at `a`, 1 at `b`; t -1 or 1.
  var s = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
  var t = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
  let along = mix(-reach, len + reach, s[corner]);
  let across = t[corner] * reach;
  var out: SegOut;
  out.position = to_clip(pa + dir * along + n * across);
  out.colour = colour;
  out.local = vec2<f32>(along, across);
  out.size = vec2<f32>(len, hw);
  return out;
}
@fragment fn seg_fs(in: SegOut) -> @location(0) vec4<f32> {
  let along = in.local.x - clamp(in.local.x, 0.0, in.size.x);
  let dist = length(vec2<f32>(along, in.local.y));
  let cover = clamp(in.size.y + FEATHER * 0.5 - dist, 0.0, 1.0);
  return out_colour(in.colour * cover);
}
"#;

fn shader_source() -> String {
    SHADER.replace("FEATHER", &format!("{FEATHER_PX:.3}"))
}

impl Resources {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi UV view shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi UV view"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi UV view"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let fill_attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
        let segment_attributes =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32];
        let pipeline = |label: &str, vs: &str, fs: &str, buffer: wgpu::VertexBufferLayout<'_>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[buffer],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        // Premultiplied alpha, as egui blends.
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                // egui's own pass: eframe's default, no multisampling.
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let corners = wgpu::VertexBufferLayout {
            array_stride: FILL_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &fill_attributes,
        };
        let fill = pipeline("Operandi UV fills", "fill_vs", "fill_fs", corners.clone());
        let dots = pipeline("Operandi UV dots", "fill_vs", "dots_fs", corners);
        let segments = pipeline(
            "Operandi UV segments",
            "seg_vs",
            "seg_fs",
            wgpu::VertexBufferLayout {
                array_stride: SEGMENT_STRIDE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &segment_attributes,
            },
        );
        Self {
            fill,
            dots,
            segments,
            layout,
            views: HashMap::new(),
            buffers: HashMap::new(),
        }
    }
}

/// The view's uniform, laid out as the shader's `View` (12 floats).
fn uniform(paint: &UvPaint, screen: &egui_wgpu::ScreenDescriptor) -> [f32; 12] {
    let ppp = screen.pixels_per_point;
    let vp = eframe::egui::epaint::ViewportInPixels::from_points(
        &paint.rect,
        ppp,
        screen.size_in_pixels,
    );
    let centre = paint.rect.center();
    let srgb = if paint.format.is_srgb() { 1. } else { 0. };
    [
        paint.center.x as f32,
        paint.center.y as f32,
        centre.x * ppp - vp.left_px as f32,
        centre.y * ppp - vp.top_px as f32,
        vp.width_px.max(1) as f32,
        vp.height_px.max(1) as f32,
        (paint.zoom * ppp as f64) as f32,
        ppp,
        srgb,
        0.,
        0.,
        0.,
    ]
}

fn floats_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

impl egui_wgpu::CallbackTrait for UvPaint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if resources.get::<Resources>().is_none() {
            resources.insert(Resources::new(device, self.format));
        }
        let res = resources.get_mut::<Resources>().expect("inserted above");
        let bytes = floats_bytes(&uniform(self, screen));
        if let Some((buffer, _)) = res.views.get(&self.view) {
            queue.write_buffer(buffer, 0, &bytes);
        } else {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi UV view uniform"),
                contents: &bytes,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Operandi UV view"),
                layout: &res.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            res.views.insert(self.view, (buffer, group));
        }
        // Free layers nothing draws any more, then upload new ones.
        res.buffers
            .retain(|_, cached| cached.life.strong_count() > 0);
        for layer in &self.layers {
            if layer.is_empty() {
                continue;
            }
            let cached = res.buffers.entry(layer.id).or_insert_with(|| {
                #[cfg(test)]
                UPLOAD_BYTES.update(|n| n + layer.bytes.len() as u64);
                LayerBuffer {
                    life: Arc::downgrade(&layer.life),
                    revision: layer.revision,
                    buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Operandi UV view layer"),
                        contents: &layer.bytes,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    }),
                }
            });
            if cached.revision != layer.revision {
                if cached.revision + 1 == layer.revision {
                    for r in &layer.dirty_bytes {
                        #[cfg(test)]
                        UPLOAD_BYTES.update(|n| n + r.len() as u64);
                        queue.write_buffer(&cached.buffer, r.start as u64, &layer.bytes[r.clone()]);
                    }
                } else {
                    // This renderer skipped one or more versions of the map.
                    #[cfg(test)]
                    UPLOAD_BYTES.update(|n| n + layer.bytes.len() as u64);
                    queue.write_buffer(&cached.buffer, 0, &layer.bytes);
                }
                cached.revision = layer.revision;
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: eframe::egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(res) = resources.get::<Resources>() else {
            return;
        };
        let Some((_, group)) = res.views.get(&self.view) else {
            return;
        };
        pass.set_bind_group(0, group, &[]);
        for layer in &self.layers {
            let Some(cached) = res.buffers.get(&layer.id) else {
                continue;
            };
            pass.set_vertex_buffer(0, cached.buffer.slice(..));
            match layer.kind {
                Kind::Fill | Kind::Dots => {
                    let dots = layer.kind == Kind::Dots;
                    pass.set_pipeline(if dots { &res.dots } else { &res.fill });
                    pass.draw(0..layer.count, 0..1);
                }
                Kind::Segments => {
                    pass.set_pipeline(&res.segments);
                    pass.draw(0..6, 0..layer.count);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{UvView, speed_tests, uv_cache, uv_layers};
    use super::*;
    use crate::{Command, Mode, Operandi, Tool, theme};
    use eframe::egui::{self, Context, Pos2, Shape, vec2};
    use glam::DVec2;

    /// #3209: a letter's tint covered the gaps in its shape.
    #[test]
    fn a_concave_polygon_fills_only_its_own_shape() {
        let mut l = [(0., 0.), (2., 0.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)].map(DVec2::from);
        for _ in 0..l.len() {
            l.rotate_left(1);
            let mut fills = Fills::default();
            fills.polygon(&l, Color32::RED);
            let number = |b: &[u8]| f32::from_ne_bytes(b.try_into().unwrap());
            let corners: Vec<_> = fills.bytes.chunks(12).collect();
            let corners: Vec<Pos2> = corners
                .iter()
                .map(|c| Pos2::new(number(&c[..4]), number(&c[4..8])))
                .collect();
            let areas = corners
                .chunks(3)
                .map(|t| ((t[1] - t[0]).rot90().dot(t[2] - t[0]) / 2.).abs());
            assert_eq!(areas.sum::<f32>(), 3.);
        }
    }

    #[test]
    fn uv_selection_fill_keeps_box_pivot_visible() {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = speed_tests::big_uv_grid(1).into();
        app.run(Command::Mode(Mode::Polygon));
        app.editor.scene.selection.faces = vec![0].into();
        let ctx = Context::default();
        theme::install(&ctx);
        app.toggle_uv_view();
        crate::tests::draw(&mut app, &ctx, vec2(1440., 1000.), vec![]);
        app.run(Command::Activate(Tool::UvBoxTransform));
        crate::tests::draw(&mut app, &ctx, vec2(1440., 1000.), vec![]);
        let (corners, pivot, _) = app.uv_box_now().unwrap();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
        let uv = UvView {
            center: pivot,
            zoom: 10000.,
            box_now: Some((corners, pivot)),
            ..Default::default()
        };
        let item = app.editor.scene.active().unwrap();
        let data = uv_cache::uv_data(item, "Texture");
        let ctx = Context::default();
        for percent in [100, 50, 0] {
            theme::set_selection_fill(percent);
            let layers = uv_layers::layers(&data, &item.mesh, &uv, &app.editor.scene.selection);
            let fill = layers
                .iter()
                .find(|layer| layer.kind == Kind::Dots)
                .unwrap();
            // On the card: dots, so three pixels in four stay clear.
            assert_eq!(
                fill.bytes[11],
                (255. * f32::from(percent) / 100.).round() as u8
            );
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                app.paint_uv_polygons(
                    &painter,
                    rect,
                    &uv,
                    (&item.mesh, &app.editor.scene.selection),
                    &data,
                );
                app.paint_uv_box(&painter, rect, &uv);
            });
            let mesh = out
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .unwrap();
            // Without a graphics card: a tint thin enough to see through.
            let tint = (255. * 0.4 * f32::from(percent) / 100.).round() as u8;
            assert!(mesh.vertices.iter().all(|v| v.color.a() == tint));
            let center = uv.to_screen(rect, pivot);
            let cross: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::LineSegment { points, stroke }
                        if points[0] + (points[1] - points[0]) * 0.5 == center =>
                    {
                        Some(stroke.color)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(cross, vec![theme::viewport::handle(); 2]);
        }
        theme::set_selection_fill(100);
    }

    #[test]
    fn patching_segments_matches_a_fresh_buffer_and_uploads_only_changed_records() {
        let mut lines: Vec<_> = (0..8).map(|i| (DVec2::splat(i as f64), DVec2::X)).collect();
        let build = |lines: &[(DVec2, DVec2)]| {
            let mut segments = Segments::default();
            for &(a, b) in lines {
                segments.line(a, b, 1.5, Color32::LIGHT_BLUE);
            }
            segments.finish()
        };
        let mut layer = build(&lines);
        let id = layer.id;
        for i in [1, 2, 3, 7] {
            lines[i].0 += DVec2::Y;
            lines[i].1 -= DVec2::X;
        }
        Arc::get_mut(&mut layer)
            .unwrap()
            .patch_segments(&lines, &[1..3, 3..4, 7..8]);
        assert_eq!(layer.id, id);
        assert_eq!(layer.bytes, build(&lines).bytes);
        let stride = SEGMENT_STRIDE as usize;
        assert_eq!(
            layer.dirty_bytes,
            [stride..4 * stride, 7 * stride..8 * stride]
        );
    }
}
