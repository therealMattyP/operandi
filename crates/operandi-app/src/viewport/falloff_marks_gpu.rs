//! The falloff's dots and Show Edge lines (FS-02) drawn by the graphics
//! card. As egui shapes they were painted one by one every frame, so past
//! 20,000 points a mesh had none.
//!
//! The card keeps the mesh's points, their weights and the list of points or
//! edges to draw, and works out each mark's place, size and colour itself.
//! Turning the view sends nothing, and a changed falloff only the weights. It
//! draws inside egui's own pass through a paint callback (as the UV view
//! does, uv_view/uv_gpu.rs), so what is drawn after it stays on top, and it
//! follows the shapes' sizes and colours (`falloff_drag.rs`).
//!
//! Points and weights are pictures the vertex stage reads, as the shading's
//! weights are (graphics/gpu/point_values.rs): every card has those.
//!
//! Symmetry's unpaired points are drawn here too, as squares of one colour
//! (`unpaired_points.rs`), and so is the Mesh Stack's Shade ghost, as polygons
//! of one colour (`stack_ghost.rs`), and Show Selection Normals' dashed lines
//! (`selection_normals.rs`).
use crate::theme::viewport as palette;
use crate::view::camera::{PlacedProjector, Projector};
use eframe::egui::Rect;
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use operandi_core::{Face, Mesh, Shared};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// Values in one row of a list's picture: the size every card has.
const SIDE: usize = 8192;
/// Rows sent in one go, so one send stays well under a buffer's limit.
const ROWS_SENT: usize = 1024;
/// Bytes of marks in one buffer, or as many whole marks as fit in them.
const PIECE_BYTES: usize = 1 << 26;
/// Bytes a point takes (x, y, z and a spare number, as f32), a weight, and
/// the two points of a mark.
const POINT_BYTES: usize = 16;
const WEIGHT_BYTES: usize = 4;
const PAIR_BYTES: usize = 8;
/// Bytes a triangle takes: its three points (u32) and the way its polygon
/// faces (x, y, z and a spare number, as 16 bit fractions).
const TRIANGLE_BYTES: usize = 20;
/// Polygons cut into triangles in one go.
const FACES_CUT: usize = 4096;

/// A list for the card, sent once. The card keeps it while this lives.
#[derive(Debug)]
pub(crate) struct List {
    bytes: Vec<u8>,
    count: usize,
}

/// `count` values of `stride` bytes, filled in by `write`, in whole rows.
fn rows(count: usize, stride: usize, write: impl Fn(usize, &mut [u8]) + Sync) -> Arc<List> {
    let width = count.clamp(1, SIDE);
    let mut bytes = vec![0; count.div_ceil(width).max(1) * width * stride];
    (bytes.par_chunks_mut(stride).take(count))
        .enumerate()
        .for_each(|(i, out)| write(i, out));
    Arc::new(List { bytes, count })
}

/// Which marks a view draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Marks<'a> {
    /// A dot on every point.
    EveryPoint,
    /// A dot on each of these points.
    Points(&'a Arc<[u32]>),
    /// A line along every edge.
    Edges,
    /// Every polygon.
    Polygons,
}

/// The lists as last made, with what they were made from. Views share them.
#[derive(Default)]
pub(crate) struct FalloffMarksMemo(std::cell::RefCell<Made>);
#[derive(Default)]
struct Made {
    points: Option<(Shared<Mesh>, Arc<List>)>,
    weights: Option<(Arc<[f32]>, Arc<List>)>,
    dots: Option<(Arc<[u32]>, Arc<List>)>,
    edges: Option<(Shared<Vec<Face>>, Arc<List>)>,
    triangles: Option<(Shared<Mesh>, Arc<List>)>,
    /// What marks without weights send. Kept, as a new one would be sent
    /// again.
    no_weights: Arc<[f32]>,
}

/// What is kept for `key`, or `make`'s when it was made from something else.
fn kept<K>(
    memo: &mut Option<(K, Arc<List>)>,
    key: K,
    same: impl Fn(&K, &K) -> bool,
    make: impl FnOnce(&K) -> Arc<List>,
) -> Arc<List> {
    if let Some((from, list)) = memo
        && same(from, &key)
    {
        return list.clone();
    }
    // The old list goes first, so a big mesh never holds two.
    *memo = None;
    let list = make(&key);
    *memo = Some((key, list.clone()));
    list
}

impl FalloffMarksMemo {
    #[cfg(test)]
    pub fn holds_a_mesh(&self) -> bool {
        self.0.borrow().points.is_some()
    }
    /// Lets go of the mesh and the lists, also on the card.
    pub fn release(&self, card: Option<&crate::gpu::ViewportGpu>) {
        if self.0.take().points.is_none() {
            return;
        }
        forget_dropped(card);
    }
    /// The lists that draw `marks` on `mesh`: its points, `weights` (none for
    /// marks of one colour) and the marks' own points (none for
    /// `EveryPoint`).
    pub fn lists(&self, mesh: &Shared<Mesh>, weights: Option<&Arc<[f32]>>, marks: Marks) -> Lists {
        let made = &mut *self.0.borrow_mut();
        let weights = weights.unwrap_or(&made.no_weights);
        Lists {
            points: kept(&mut made.points, mesh.clone(), Shared::same, |mesh| {
                rows(mesh.vertices.len(), POINT_BYTES, |i, out| {
                    let p = mesh.vertices[i].as_vec3().extend(0.).to_array();
                    out.copy_from_slice(p.map(f32::to_le_bytes).as_flattened());
                })
            }),
            weights: kept(&mut made.weights, weights.clone(), Arc::ptr_eq, |weights| {
                rows(weights.len(), WEIGHT_BYTES, |i, out| {
                    out.copy_from_slice(&weights[i].to_le_bytes());
                })
            }),
            marks: match marks {
                Marks::EveryPoint => None,
                Marks::Points(dots) => {
                    Some(kept(&mut made.dots, dots.clone(), Arc::ptr_eq, |dots| {
                        pairs(dots.len(), |i| [dots[i]; 2])
                    }))
                }
                Marks::Edges => Some(kept(
                    &mut made.edges,
                    mesh.faces.clone(),
                    Shared::same,
                    |_| {
                        let edges = mesh.edges();
                        pairs(edges.len(), |i| [edges[i].0, edges[i].1])
                    },
                )),
                Marks::Polygons => Some(kept(
                    &mut made.triangles,
                    mesh.clone(),
                    Shared::same,
                    |mesh| triangles(mesh),
                )),
            },
        }
    }
}

/// Lets go of the lists on the card that nothing here holds any more.
fn forget_dropped(card: Option<&crate::gpu::ViewportGpu>) {
    if let Some(gpu) = card
        && let Some(res) = (gpu.state.renderer.write().callback_resources).get_mut::<Resources>()
    {
        // The views are made again each frame. Lists another display
        // still draws stay.
        res.views.clear();
        res.lists.retain(|_, (list, _)| list.strong_count() > 0);
    }
}

fn pairs(count: usize, of: impl Fn(usize) -> [u32; 2] + Sync) -> Arc<List> {
    let mut bytes = vec![0; count * PAIR_BYTES];
    (bytes.par_chunks_mut(PAIR_BYTES).enumerate())
        .for_each(|(i, out)| out.copy_from_slice(of(i).map(u32::to_le_bytes).as_flattened()));
    Arc::new(List { bytes, count })
}

/// Every polygon as a fan from its first point, each triangle with the way
/// the whole polygon faces: a dented one's own triangles can face elsewhere.
fn triangles(mesh: &Mesh) -> Arc<List> {
    let bytes: Vec<u8> = (mesh.faces.par_chunks(FACES_CUT))
        .flat_map_iter(|faces| {
            let mut out = Vec::with_capacity(faces.len() * 2 * TRIANGLE_BYTES);
            for face in faces {
                let corners = &face.vertices;
                let facing = facing(mesh, corners).map(|v| (v * 32767.).round() as i16);
                for k in 2..corners.len() {
                    let ends = [corners[0], corners[k - 1], corners[k]];
                    out.extend_from_slice(ends.map(u32::to_le_bytes).as_flattened());
                    out.extend_from_slice(facing.map(i16::to_le_bytes).as_flattened());
                }
            }
            out
        })
        .collect();
    let count = bytes.len() / TRIANGLE_BYTES;
    Arc::new(List { bytes, count })
}

/// Newell's normal of the polygon through `corners`, 1 long; 0 without one.
fn facing(mesh: &Mesh, corners: &[u32]) -> [f64; 4] {
    let at = |i: usize| mesh.vertices[corners[i % corners.len()] as usize];
    let normal: glam::DVec3 = (0..corners.len())
        .map(|i| {
            // From the first corner, so a far-off polygon loses nothing.
            let (a, b) = (at(i) - at(0), at(i + 1) - at(0));
            a.cross(b)
        })
        .sum();
    normal.normalize_or_zero().extend(0.).to_array()
}

#[derive(Clone)]
pub(crate) struct Lists {
    points: Arc<List>,
    weights: Arc<List>,
    marks: Option<Arc<List>>,
}

impl Lists {
    /// Lines of their own, by their ends: for `Look::Dashed`.
    pub fn lines(lines: &[[glam::Vec3; 2]]) -> Self {
        let ends = lines.as_flattened();
        Self {
            points: rows(ends.len(), POINT_BYTES, |i, out| {
                let p = ends[i].extend(0.).to_array();
                out.copy_from_slice(p.map(f32::to_le_bytes).as_flattened());
            }),
            weights: rows(0, WEIGHT_BYTES, |_, _| {}),
            marks: None,
        }
    }
    /// Lets go of these, also on the card.
    pub fn release(self, card: Option<&crate::gpu::ViewportGpu>) {
        drop(self);
        forget_dropped(card);
    }
}

/// How marks look. Each look keeps its own uniform in each view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    /// Dots sized and coloured by weight.
    Dots,
    /// Lines coloured by weight.
    Lines,
    /// Squares of one colour and this many points across. Weights aren't
    /// read.
    Squares(eframe::egui::Color32, u8),
    /// Polygons filled with one colour, where they face the eye. Weights
    /// aren't read.
    Filled(eframe::egui::Color32),
    /// Dashed lines of one colour, between each two points of
    /// `Lists::lines`.
    Dashed(eframe::egui::Color32),
}

/// A dashed line's width and the length of its dashes and gaps, in points.
pub(crate) const DASHED_WIDTH: f32 = 1.;
pub(crate) const DASH: f32 = 3.;

/// One view's marks this frame.
pub(crate) struct MarksPaint {
    pub view: u32,
    pub look: Look,
    pub projector: Projector,
    /// The item's place in the world.
    pub world: glam::DMat4,
    pub format: wgpu::TextureFormat,
    pub lists: Lists,
}

/// Numbers in the shader's `View`.
const VIEW_NUMBERS: usize = 36;

impl MarksPaint {
    /// The shader's `View`.
    fn uniform(&self, screen: &egui_wgpu::ScreenDescriptor) -> [f32; VIEW_NUMBERS] {
        let rect: Rect = self.projector.rect();
        let ppp = screen.pixels_per_point;
        let size = screen.size_in_pixels;
        let port = eframe::egui::epaint::ViewportInPixels::from_points(&rect, ppp, size);
        let place = self.projector.placed(self.world);
        let colour = |weight, last: f32| {
            let [r, g, b, _] = palette::falloff_weight(weight).to_array();
            [r, g, b]
                .map(|v| f32::from(v) / 255.)
                .into_iter()
                .chain([last])
        };
        let (one_colour, across) = match self.look {
            Look::Squares(colour, across) => (colour, f32::from(across)),
            Look::Filled(colour) | Look::Dashed(colour) => (colour, 0.),
            Look::Dots | Look::Lines => (Default::default(), 0.),
        };
        let srgb = if self.format.is_srgb() { 1. } else { 0. };
        let mut out = [0.; VIEW_NUMBERS];
        let numbers = (place.rows.iter().flat_map(|r| r.as_vec4().to_array()))
            .chain(colour(0., srgb))
            .chain(colour(1., ppp))
            .chain([
                rect.center().x * ppp - port.left_px as f32,
                rect.center().y * ppp - port.top_px as f32,
                port.width_px.max(1) as f32,
                port.height_px.max(1) as f32,
            ])
            .chain([
                place.scale as f32 * ppp,
                if place.perspective { 1. } else { 0. },
                place.nearest as f32,
                across * 0.5 * ppp,
            ])
            .chain(one_colour.to_array().map(|v| f32::from(v) / 255.))
            .chain(eye_on_item(&place));
        for (to, from) in out.iter_mut().zip(numbers) {
            *to = from;
        }
        out
    }
}

/// Where the eye is among the item's own points (the way it looks, in a flat
/// view), and 1, or -1 where the item's placing mirrors it. All 0, which
/// nothing faces, where the placing flattens it.
fn eye_on_item(place: &PlacedProjector) -> [f32; 4] {
    let [right, up, forward] = place.rows;
    let turn =
        glam::DMat3::from_cols(right.truncate(), up.truncate(), forward.truncate()).transpose();
    let size = turn.determinant();
    if size == 0. || !size.is_finite() {
        return [0.; 4];
    }
    let eye = if place.perspective {
        turn.inverse() * -glam::DVec3::new(right.w, up.w, forward.w)
    } else {
        (turn.inverse() * glam::DVec3::Z).normalize_or_zero()
    };
    // Right, up and forward are a left-handed set.
    eye.extend(-size.signum()).as_vec4().to_array()
}

const SHADER: &str = r#"
struct View {
  // The item's points along the view's right, up and forward, from the eye.
  right: vec4<f32>,
  up: vec4<f32>,
  forward: vec4<f32>,
  // The colours at no weight and full weight; the target is sRGB; pixels a
  // point.
  cool: vec4<f32>,
  warm: vec4<f32>,
  // The view's centre and the viewport's size, in pixels.
  port: vec4<f32>,
  // Pixels a metre (at depth 1 in perspective), perspective, nearest depth,
  // and half a square's side in pixels (0 draws dots and lines).
  lens: vec4<f32>,
  // The squares' or polygons' colour.
  one_colour: vec4<f32>,
  // `eye_on_item`.
  eye: vec4<f32>,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var points: texture_2d<f32>;
@group(0) @binding(2) var weights: texture_2d<f32>;

fn weight(n: u32) -> f32 {
  let size = textureDimensions(weights);
  let at = vec2<u32>(n % size.x, n / size.x);
  if (at.y >= size.y) { return 0.0; }
  return textureLoad(weights, at, 0).x;
}
fn item_point(n: u32) -> vec3<f32> {
  let size = textureDimensions(points);
  return textureLoad(points, vec2<u32>(n % size.x, n / size.x), 0).xyz;
}
// Point `n` in pixels, and 1 where it is in front of the eye.
fn seen(n: u32) -> vec3<f32> {
  let p = vec4<f32>(item_point(n), 1.0);
  let z = dot(view.forward, p);
  if (z < view.lens.z) { return vec3<f32>(0.0); }
  var scale = view.lens.x;
  if (view.lens.y > 0.5) { scale = scale / z; }
  return vec3<f32>(view.port.x + dot(view.right, p) * scale, view.port.y - dot(view.up, p) * scale, 1.0);
}

struct Mark {
  @builtin(position) position: vec4<f32>,
  @location(0) colour: vec4<f32>,
  // Along the line and across it, in pixels from its start.
  @location(1) local: vec2<f32>,
  // The line's length and half its width; a dot's length is -1, a square's or
  // polygon's -2.
  @location(2) size: vec2<f32>,
};
// A square on point `n`, its sides on whole pixels as egui puts them.
fn square(n: u32, corner: u32) -> Mark {
  var out: Mark;
  out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  let p = seen(n);
  if (p.z == 0.0) { return out; }
  var s = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
  var t = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
  let px = floor(p.xy + vec2<f32>(s[corner], t[corner]) * view.lens.w + vec2<f32>(0.5));
  out.position = vec4<f32>(px.x / view.port.z * 2.0 - 1.0, 1.0 - px.y / view.port.w * 2.0, 0.0, 1.0);
  out.colour = view.one_colour;
  out.size = vec2<f32>(-2.0, 0.0);
  return out;
}
// A line between two points from `seen`, with room for soft rims.
fn line(pa: vec3<f32>, pb: vec3<f32>, half_width: f32, colour: vec4<f32>, corner: u32) -> Mark {
  var out: Mark;
  out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  if (pa.z * pb.z == 0.0) { return out; }
  let d = pb.xy - pa.xy;
  let len = length(d);
  if (len <= 1e-4) { return out; }
  let along = d / len;
  var s = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
  var t = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
  out.local = vec2<f32>(mix(-1.0, len + 1.0, s[corner]), t[corner] * (half_width + 0.5));
  let px = pa.xy + along * out.local.x + vec2<f32>(-along.y, along.x) * out.local.y;
  out.position = vec4<f32>(px.x / view.port.z * 2.0 - 1.0, 1.0 - px.y / view.port.w * 2.0, 0.0, 1.0);
  out.colour = colour;
  out.size = vec2<f32>(len, half_width);
  return out;
}
fn mark(a: u32, b: u32, dot_mark: bool, corner: u32) -> Mark {
  var out: Mark;
  out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  let w = min(weight(a), weight(b));
  if (!(w > 0.0)) { return out; }
  let pa = seen(a);
  let pb = seen(b);
  if (pa.z * pb.z == 0.0) { return out; }
  let d = pb.xy - pa.xy;
  var len = length(d);
  var along = vec2<f32>(1.0, 0.0);
  if (len > 1e-4) { along = d / len; }
  var half_width = LINE_WIDTH * 0.5 * view.warm.w;
  if (dot_mark) { half_width = (DOT_LEAST + DOT_MORE * w) * view.warm.w; }
  let reach = half_width + 0.5;
  var s = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
  var t = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
  let before = select(0.5, reach, dot_mark);
  out.local = vec2<f32>(mix(-before, len + before, s[corner]), t[corner] * reach);
  let px = pa.xy + along * out.local.x + vec2<f32>(-along.y, along.x) * out.local.y;
  out.position = vec4<f32>(px.x / view.port.z * 2.0 - 1.0, 1.0 - px.y / view.port.w * 2.0, 0.0, 1.0);
  let full = min(w, 1.0);
  out.colour = vec4<f32>(mix(view.cool.rgb, view.warm.rgb, full), 1.0) * (FAINTEST + (1.0 - FAINTEST) * full);
  out.size = vec2<f32>(select(len, -1.0, dot_mark), half_width);
  return out;
}
@vertex fn every_point(@builtin(vertex_index) corner: u32, @builtin(instance_index) n: u32) -> Mark {
  return mark(n, n, true, corner);
}
@vertex fn listed(@builtin(vertex_index) corner: u32, @location(0) ends: vec2<u32>) -> Mark {
  if (view.lens.w > 0.0) { return square(ends.x, corner); }
  return mark(ends.x, ends.y, ends.x == ends.y, corner);
}
fn linear_from_gamma(c: vec3<f32>) -> vec3<f32> {
  let lower = c / vec3<f32>(12.92);
  let higher = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
  return select(higher, lower, c < vec3<f32>(0.04045));
}
@vertex fn filled(@builtin(vertex_index) corner: u32, @location(0) ends: vec3<u32>, @location(1) facing: vec4<f32>) -> Mark {
  var out: Mark;
  out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  var toward = view.eye.xyz;
  if (view.lens.y > 0.5) { toward = item_point(ends.x) - toward; }
  if (!(dot(toward, facing.xyz) * view.eye.w < 0.0)) { return out; }
  let a = seen(ends.x);
  let b = seen(ends.y);
  let c = seen(ends.z);
  if (a.z * b.z * c.z == 0.0) { return out; }
  var px = a.xy;
  if (corner == 1u) { px = b.xy; }
  if (corner == 2u) { px = c.xy; }
  out.position = vec4<f32>(px.x / view.port.z * 2.0 - 1.0, 1.0 - px.y / view.port.w * 2.0, 0.0, 1.0);
  out.colour = view.one_colour;
  out.size = vec2<f32>(-2.0, 0.0);
  return out;
}
@vertex fn dashed(@builtin(vertex_index) corner: u32, @builtin(instance_index) n: u32) -> Mark {
  return line(seen(2u * n), seen(2u * n + 1u), DASHED_WIDTH * 0.5 * view.warm.w, view.one_colour, corner);
}
// As egui's dashes: full along their length, then gone over a pixel.
@fragment fn dashes(in: Mark) -> @location(0) vec4<f32> {
  let dash = DASH_LENGTH * view.warm.w;
  let x = in.local.x;
  let start = max(floor(x / (2.0 * dash)), 0.0) * 2.0 * dash;
  var outside = max(start - x, x - min(start + dash, in.size.x));
  let next = start + 2.0 * dash;
  if (next < in.size.x) { outside = min(outside, next - x); }
  let cover = clamp(min(in.size.y + 0.5 - abs(in.local.y), 1.0 - outside), 0.0, 1.0);
  return target_colour(in.colour * cover);
}
fn target_colour(c: vec4<f32>) -> vec4<f32> {
  if (view.cool.w > 0.5) { return vec4<f32>(linear_from_gamma(c.rgb), c.a); }
  return c;
}
@fragment fn covered(in: Mark) -> @location(0) vec4<f32> {
  var cover = 0.0;
  if (in.size.x < -1.5) {
    cover = 1.0;
  } else if (in.size.x < 0.0) {
    cover = clamp(in.size.y + 0.5 - length(in.local), 0.0, 1.0);
  } else {
    let ends = clamp(in.local.x + 0.5, 0.0, 1.0) * clamp(in.size.x + 0.5 - in.local.x, 0.0, 1.0);
    cover = clamp(in.size.y + 0.5 - abs(in.local.y), 0.0, 1.0) * ends;
  }
  return target_colour(in.colour * cover);
}
"#;

fn shader_source() -> String {
    [
        ("DASHED_WIDTH", DASHED_WIDTH),
        ("DASH_LENGTH", DASH),
        ("LINE_WIDTH", super::falloff_drag::LINE_WIDTH),
        ("DOT_LEAST", super::falloff_drag::DOT_RADIUS[0]),
        ("DOT_MORE", super::falloff_drag::DOT_RADIUS[1]),
        ("FAINTEST", super::falloff_drag::FAINTEST),
    ]
    .iter()
    .fold(SHADER.to_owned(), |code, (name, value)| {
        code.replace(name, &format!("{value:?}"))
    })
}

/// A list on the card.
enum OnCard {
    Picture(wgpu::TextureView),
    /// Pieces of the marks' points, with the marks in each.
    Pieces(Vec<(wgpu::Buffer, u32)>),
}

/// Kept on the card between frames (egui's callback resources).
struct Resources {
    every_point: wgpu::RenderPipeline,
    listed: wgpu::RenderPipeline,
    filled: wgpu::RenderPipeline,
    dashed: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    views: HashMap<(u32, Look), (wgpu::Buffer, wgpu::BindGroup)>,
    /// By the list's address, which its `Weak` keeps from being used again.
    lists: HashMap<usize, (Weak<List>, OnCard)>,
}

impl Resources {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi falloff marks"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi falloff marks"),
            entries: &[
                entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, uniform),
                entry(1, wgpu::ShaderStages::VERTEX, picture),
                entry(2, wgpu::ShaderStages::VERTEX, picture),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi falloff marks"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry: &str, colours: &str, buffers: &[wgpu::VertexBufferLayout<'_>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi falloff marks"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(colours),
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
        let pair = wgpu::VertexBufferLayout {
            array_stride: PAIR_BYTES as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Uint32x2],
        };
        let triangle = wgpu::VertexBufferLayout {
            array_stride: TRIANGLE_BYTES as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Uint32x3, 1 => Snorm16x4],
        };
        Self {
            every_point: pipeline("every_point", "covered", &[]),
            listed: pipeline("listed", "covered", &[pair]),
            filled: pipeline("filled", "covered", &[triangle]),
            dashed: pipeline("dashed", "dashes", &[]),
            layout,
            views: HashMap::new(),
            lists: HashMap::new(),
        }
    }

    /// Sends `list` with `send` unless the card has it.
    fn hold(&mut self, list: &Arc<List>, send: impl FnOnce(&List) -> OnCard) {
        (self.lists.entry(address(list))).or_insert_with(|| (Arc::downgrade(list), send(list)));
    }
    fn picture(&self, list: &Arc<List>) -> Option<&wgpu::TextureView> {
        match self.lists.get(&address(list)) {
            Some((_, OnCard::Picture(view))) => Some(view),
            _ => None,
        }
    }
}

fn address(list: &Arc<List>) -> usize {
    Arc::as_ptr(list) as usize
}

fn send_picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    list: &List,
    format: wgpu::TextureFormat,
    stride: usize,
) -> OnCard {
    let row = list.count.clamp(1, SIDE) * stride;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Operandi falloff marks list"),
        size: wgpu::Extent3d {
            width: (row / stride) as u32,
            height: (list.bytes.len() / row) as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (k, part) in list.bytes.chunks(row * ROWS_SENT).enumerate() {
        let mut to = texture.as_image_copy();
        to.origin.y = (k * ROWS_SENT) as u32;
        queue.write_texture(
            to,
            part,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: (row / stride) as u32,
                height: (part.len() / row) as u32,
                depth_or_array_layers: 1,
            },
        );
    }
    OnCard::Picture(texture.create_view(&Default::default()))
}

/// Marks of `stride` bytes each, as the vertex stage's own numbers.
fn send_marks(device: &wgpu::Device, list: &List, stride: usize) -> OnCard {
    OnCard::Pieces(
        (list.bytes.chunks(PIECE_BYTES / stride * stride))
            .map(|part| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Operandi falloff marks"),
                    contents: part,
                    usage: wgpu::BufferUsages::VERTEX,
                });
                (buffer, (part.len() / stride) as u32)
            })
            .collect(),
    )
}

impl egui_wgpu::CallbackTrait for MarksPaint {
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
        // Lists nothing draws any more give their room back; the views'
        // groups would hold them, and are made again each frame.
        res.lists.retain(|_, (list, _)| list.strong_count() > 0);
        let Lists {
            points,
            weights,
            marks,
        } = &self.lists;
        res.hold(points, |list| {
            let format = wgpu::TextureFormat::Rgba32Float;
            send_picture(device, queue, list, format, POINT_BYTES)
        });
        res.hold(weights, |list| {
            let format = wgpu::TextureFormat::R32Float;
            send_picture(device, queue, list, format, WEIGHT_BYTES)
        });
        let stride = match self.look {
            Look::Filled(_) => TRIANGLE_BYTES,
            Look::Dots | Look::Lines | Look::Squares(..) | Look::Dashed(_) => PAIR_BYTES,
        };
        if let Some(marks) = marks {
            res.hold(marks, |list| send_marks(device, list, stride));
        }
        let uniform = self.uniform(screen);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Operandi falloff marks view"),
            contents: uniform.map(f32::to_ne_bytes).as_flattened(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let (Some(points), Some(weights)) = (res.picture(points), res.picture(weights)) else {
            return Vec::new();
        };
        let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi falloff marks"),
            layout: &res.layout,
            entries: &[
                bind(0, buffer.as_entire_binding()),
                bind(1, wgpu::BindingResource::TextureView(points)),
                bind(2, wgpu::BindingResource::TextureView(weights)),
            ],
        });
        res.views.insert((self.view, self.look), (buffer, group));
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
        let Some((_, group)) = res.views.get(&(self.view, self.look)) else {
            return;
        };
        pass.set_bind_group(0, group, &[]);
        let Some(marks) = &self.lists.marks else {
            let points = self.lists.points.count as u32;
            let (pipeline, count) = match self.look {
                Look::Dashed(_) => (&res.dashed, points / 2),
                _ => (&res.every_point, points),
            };
            pass.set_pipeline(pipeline);
            pass.draw(0..6, 0..count);
            return;
        };
        if let Some((_, OnCard::Pieces(pieces))) = res.lists.get(&address(marks)) {
            let (pipeline, corners) = match self.look {
                Look::Filled(_) => (&res.filled, 3),
                Look::Dots | Look::Lines | Look::Squares(..) | Look::Dashed(_) => (&res.listed, 6),
            };
            pass.set_pipeline(pipeline);
            for (buffer, count) in pieces {
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..corners, 0..*count);
            }
        }
    }
}

#[cfg(test)]
#[path = "falloff_marks_gpu_tests.rs"]
pub(crate) mod tests;
