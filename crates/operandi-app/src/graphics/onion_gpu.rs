//! Onion skins in the 3D view (spec OS-04), drawn through the item-kind
//! hook (item_kinds_gpu.rs) in two steps:
//!
//! 1. before the view's passes, every copy into a picture of its own with a
//!    depth buffer of its own, so only the nearest copy is left at a point
//!    and copies never add up;
//! 2. in the blended pass, that picture over the scene, wherever no surface
//!    of the scene is in front of it. Where a copy's face lies on the live
//!    mesh's, the live mesh wins (ours: the reference flickers there).
//!
//! The pictures have the view's sample count, and every sample of a pixel is
//! compared with the scene, so the copies' edges are as smooth as its own.
use crate::item_kinds_gpu::{Frame, KindRenderer, Targets};
use egui_wgpu::wgpu::{self, util::DeviceExt};
use operandi_core::duplication::onion_shapes::SkinShape;
use std::collections::HashMap;
use std::sync::Arc;

/// The item kind name for `KindDraw::kind`.
pub const KIND: &str = "onion.skins";

/// A corner on the card: its place and its face's normal (three `f32`
/// each), then colour and alpha (one byte each).
const CORNER_BYTES: u64 = 28;

/// Every copy a view shows, as triangles in world space.
pub struct Payload {
    corners: Vec<u8>,
}

impl Payload {
    /// The mesh items of `shapes`; `None` when they have no polygons.
    pub fn new<'a>(shapes: impl Iterator<Item = &'a SkinShape>) -> Option<Self> {
        let mut corners = Vec::new();
        for shape in shapes {
            let [r, g, b] = shape.skin.color;
            let look = [r, g, b, shape.skin.alpha].map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
            for item in &shape.items {
                let Some(mesh) = &item.mesh else {
                    continue;
                };
                let world: Vec<glam::DVec3> = mesh
                    .vertices
                    .iter()
                    .map(|v| item.world.transform_point3(*v))
                    .collect();
                for (i, face) in mesh.faces.iter().enumerate() {
                    // A face that can't be filled isn't in the view either.
                    for triangle in mesh.surface_triangles(i).unwrap_or_default() {
                        let at = triangle.map(|k| world[face.vertices[k] as usize]);
                        let normal = (at[1] - at[0]).cross(at[2] - at[0]).normalize_or_zero();
                        for p in at {
                            for v in p.to_array().into_iter().chain(normal.to_array()) {
                                corners.extend_from_slice(&(v as f32).to_le_bytes());
                            }
                            corners.extend_from_slice(&look);
                        }
                    }
                }
            }
        }
        (!corners.is_empty()).then_some(Payload { corners })
    }

    #[cfg(test)]
    pub(crate) fn triangles(&self) -> u64 {
        self.corners.len() as u64 / CORNER_BYTES / 3
    }
}

/// The copies into their own picture.
const SKIN_SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
@group(0) @binding(0) var<uniform> cam: Camera;

struct Out {
  @builtin(position) position: vec4<f32>,
  @location(0) normal: vec3<f32>,
  @location(1) color: vec4<f32>,
  // From the point to the eye.
  @location(2) to_eye: vec3<f32>,
};

@vertex fn vs(@location(0) p: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) color: vec4<f32>) -> Out {
  let d = p - cam.eye.xyz;
  let z = dot(d, cam.forward.xyz);
  let x = dot(d, cam.right.xyz) * cam.params.x;
  let y = dot(d, cam.up.xyz) * cam.params.y;
  var out: Out;
  out.normal = normal;
  out.color = color;
  if (cam.params.z > 0.5) {
    out.position = vec4<f32>(x, y, z - cam.params.w, z);
    out.to_eye = -d;
  } else {
    out.position = vec4<f32>(x, y, (z + cam.eye.w) / cam.params.w, 1.0);
    out.to_eye = -cam.forward.xyz;
  }
  return out;
}

// What a face edge-on to the view keeps of its colour.
const EDGE_ON: f32 = 0.45;

@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
  let facing = abs(dot(normalize(in.normal), normalize(in.to_eye)));
  return vec4<f32>(in.color.rgb * mix(EDGE_ON, 1.0, facing), in.color.a);
}
"#;

/// That picture over the scene. `//{textures}` is filled for the sample
/// count.
const OVER_SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
@group(0) @binding(0) var<uniform> cam: Camera;
//{textures}

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// How much nearer than a surface a copy has to be to show, so a face lying
// on the live mesh doesn't flicker: a share of the distance, and the depth
// buffer's own last digits.
const NEARER: f32 = 1.0001;
const ROUNDING: f32 = 3e-7;

// The copy at `part` of the pixel, or nothing where the scene is in front.
fn copy_at(p: vec2<i32>, part: i32) -> vec4<f32> {
  let skin = 1.0 - textureLoad(skin_depth, p, part);
  let scene = 1.0 - textureLoad(scene_depth, p, part);
  // In perspective 1 - depth is one over the distance.
  let share = select(1.0, NEARER, cam.params.z > 0.5);
  if (skin <= scene * share + ROUNDING) { return vec4<f32>(0.0); }
  let c = textureLoad(skins, p, part);
  return vec4<f32>(c.rgb * c.a, c.a);
}

@fragment fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  var sum = vec4<f32>(0.0);
  for (var part = 0; part < PARTS; part++) {
    sum += copy_at(vec2<i32>(at.xy), part);
  }
  if (sum.a == 0.0) { discard; }
  return sum / f32(PARTS);
}
"#;

fn over_source(samples: u32) -> String {
    let (color, depth) = if samples > 1 {
        (
            "texture_multisampled_2d<f32>",
            "texture_depth_multisampled_2d",
        )
    } else {
        ("texture_2d<f32>", "texture_depth_2d")
    };
    let textures = format!(
        "@group(0) @binding(1) var skins: {color};
@group(0) @binding(2) var skin_depth: {depth};
@group(0) @binding(3) var scene_depth: {depth};
const PARTS: i32 = {samples};"
    );
    OVER_SHADER.replace("//{textures}", &textures)
}

struct Pipelines {
    skins: wgpu::RenderPipeline,
    over: wgpu::RenderPipeline,
    camera_layout: wgpu::BindGroupLayout,
    over_layout: wgpu::BindGroupLayout,
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

const CAMERA: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};

impl Pipelines {
    fn new(device: &wgpu::Device, targets: Targets) -> Self {
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: targets.samples > 1,
        };
        let color = wgpu::TextureSampleType::Float { filterable: false };
        let camera_layout = layout("Operandi onion skins", &[entry(0, CAMERA)]);
        let over_layout = layout(
            "Operandi onion skins, over",
            &[
                entry(0, CAMERA),
                entry(1, texture(color)),
                entry(2, texture(wgpu::TextureSampleType::Depth)),
                entry(3, texture(wgpu::TextureSampleType::Depth)),
            ],
        );
        let corner = wgpu::VertexBufferLayout {
            array_stride: CORNER_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4],
        };
        let depth = wgpu::DepthStencilState {
            format: targets.depth,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        };
        let make = |label, source: String, layout, buffers: &[_], depth_stencil, blend| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    buffers,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: targets.color,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil,
                multisample: wgpu::MultisampleState {
                    count: targets.samples,
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        };
        Self {
            skins: make(
                "Operandi onion skins",
                SKIN_SHADER.to_owned(),
                &camera_layout,
                &[corner],
                Some(depth),
                None,
            ),
            over: make(
                "Operandi onion skins, over",
                over_source(targets.samples),
                &over_layout,
                &[],
                None,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ),
            camera_layout,
            over_layout,
        }
    }
}

/// The copies on the card.
struct Resident {
    /// Held, so a later frame's data can't take its address.
    payload: Arc<Payload>,
    buffer: wgpu::Buffer,
}

/// One view's picture of the copies.
struct Picture {
    size: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    targets: Targets,
    /// Made the first time there are copies to draw, like the simulated
    /// points' (particle_gpu.rs, #1747).
    pipelines: Option<Pipelines>,
    resident: Option<Resident>,
    pictures: HashMap<u32, Picture>,
    /// This frame's group for each view that shows copies.
    prepared: HashMap<u32, wgpu::BindGroup>,
}

impl Renderer {
    pub fn new(targets: Targets) -> Self {
        Self {
            targets,
            pipelines: None,
            resident: None,
            pictures: HashMap::new(),
            prepared: HashMap::new(),
        }
    }

    /// A different sample count uses the same uploaded copies.
    pub(crate) fn take_scene_assets(&mut self, previous: &mut Self) {
        self.resident = previous.resident.take();
        self.pictures.clear();
        self.prepared.clear();
    }

    pub(crate) fn forget_view(&mut self, view: u32) {
        self.pictures.remove(&view);
        self.prepared.remove(&view);
    }

    fn picture(&mut self, frame: &Frame<'_>) {
        let kept = self.pictures.get(&frame.view);
        if kept.is_some_and(|p| p.size == frame.size) {
            return;
        }
        let make = |format| {
            let texture = frame.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Operandi onion skins"),
                size: wgpu::Extent3d {
                    width: frame.size[0],
                    height: frame.size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.targets.samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let picture = Picture {
            size: frame.size,
            color: make(self.targets.color),
            depth: make(self.targets.depth),
        };
        self.pictures.insert(frame.view, picture);
    }

    fn upload(&mut self, device: &wgpu::Device, payload: &Arc<Payload>) {
        let kept = self.resident.as_ref();
        if kept.is_some_and(|r| Arc::ptr_eq(&r.payload, payload)) {
            return;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Operandi onion skins"),
            contents: &payload.corners,
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.resident = Some(Resident {
            payload: payload.clone(),
            buffer,
        });
    }
}

impl KindRenderer for Renderer {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn prepare(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder) {
        self.prepared.remove(&frame.view);
        let payload = frame.items.first().map(|d| d.payload.clone());
        let Some(payload) = payload.and_then(|p| p.downcast::<Payload>().ok()) else {
            self.pictures.remove(&frame.view);
            if self.pictures.is_empty() {
                // No view shows copies: the card's memory goes back.
                self.resident = None;
            }
            return;
        };
        // More than one buffer can hold: show none rather than fail.
        if payload.corners.len() as u64 > frame.device.limits().max_buffer_size {
            return;
        }
        self.upload(frame.device, &payload);
        self.picture(frame);
        let pipelines = self
            .pipelines
            .get_or_insert_with(|| Pipelines::new(frame.device, self.targets));
        let (Some(resident), Some(picture)) = (&self.resident, self.pictures.get(&frame.view))
        else {
            return;
        };
        let camera: Vec<u8> = frame.camera.iter().flat_map(|f| f.to_le_bytes()).collect();
        let camera = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi onion skins camera"),
                contents: &camera,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = |label, layout, resources: &[wgpu::BindingResource<'_>]| {
            let entries: Vec<_> = resources
                .iter()
                .zip(0..)
                .map(|(resource, binding)| wgpu::BindGroupEntry {
                    binding,
                    resource: resource.clone(),
                })
                .collect();
            frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &entries,
            })
        };
        let skins = group(
            "Operandi onion skins",
            &pipelines.camera_layout,
            &[camera.as_entire_binding()],
        );
        let over = group(
            "Operandi onion skins, over",
            &pipelines.over_layout,
            &[
                camera.as_entire_binding(),
                wgpu::BindingResource::TextureView(&picture.color),
                wgpu::BindingResource::TextureView(&picture.depth),
                wgpu::BindingResource::TextureView(frame.depth),
            ],
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Operandi onion skins"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &picture.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &picture.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipelines.skins);
        pass.set_bind_group(0, &skins, &[]);
        pass.set_vertex_buffer(0, resident.buffer.slice(..));
        pass.draw(
            0..(payload.corners.len() as u64 / CORNER_BYTES) as u32,
            0..1,
        );
        drop(pass);
        self.prepared.insert(frame.view, over);
    }

    fn draw_blended(&self, pass: &mut wgpu::RenderPass<'_>, view: u32) {
        if let (Some(group), Some(pipelines)) = (self.prepared.get(&view), &self.pipelines) {
            pass.set_pipeline(&pipelines.over);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn blends(&self, view: u32) -> bool {
        self.prepared.contains_key(&view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_compile_for_every_sample_count() {
        crate::material_gpu::valid(SKIN_SHADER).expect("the skins' shader validates");
        for samples in [1, 4] {
            crate::material_gpu::valid(&over_source(samples)).expect("the over shader validates");
        }
    }
}
