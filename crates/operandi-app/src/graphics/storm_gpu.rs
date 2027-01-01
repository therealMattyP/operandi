//! Live renderer pictures composited into a 3D view.
//!
//! The live helper (`operandi_core::kit_live`) sends a colour picture
//! (premultiplied 8-bit sRGB, the way the view stores its own pixels) and
//! each pixel's distance along the view axis. Both are uploaded once per
//! picture and drawn first in the view's main pass as one full-screen
//! triangle that writes the colour and, from the distance, the depth the
//! view's own camera would give that point (`project` in gpu.rs:
//! `1 − near / z` in perspective, `z / range` in orthographic, where the
//! helper's camera sits at the orthographic depth offset). Everything
//! drawn after it (grid, selection wire, points, handles) is then
//! depth-tested against Storm's surfaces as it is against Operandi's own.
use crate::graphics::reuse_light::{Kept, LivePixels, PictureCamera, Reuser};
use egui_wgpu::wgpu;
use std::collections::HashMap;
use std::sync::Arc;

/// What one view draws from a live renderer this frame.
#[derive(Clone)]
pub struct ViewportPicture {
    /// The picture's sequence number: a new one is uploaded.
    pub key: u64,
    /// Physical pixels per Cycles texel, anchored at the viewport origin.
    /// [`STRETCHED`] fills the view, whatever the picture's size.
    pub pixel_size: u32,
    /// Skip raster scene overlays while the live camera is moving or settling.
    pub hide_overlays: bool,
    pub width: u32,
    pub height: u32,
    /// Premultiplied sRGB RGBA, top row first.
    pub rgba: Arc<Vec<u8>>,
    /// Little-endian `f32` distances, top row first. Without them (Cycles,
    /// a kit's picture file) Operandi's own surfaces give the depth.
    pub depth: Option<Arc<Vec<u8>>>,
    /// Perspective (else orthographic) and the view's near clip
    /// (perspective) or depth range (orthographic), as `camera_uniform`.
    pub perspective: bool,
    pub near_or_range: f32,
    /// Keep the picture's own background (the scene's environment as its
    /// sky; the view's Background is Environment). Off: where it drew
    /// nothing, the view's own background shows, as in every other display
    /// style (Jason 2026-12-21).
    pub own_sky: bool,
    /// Cycles' picture, whose light the next ones reuse (reuse_light.rs);
    /// `rgba` is empty then.
    pub light: Option<LiveLight>,
}

/// A picture that reuses light, and the camera the view shows it from now.
#[derive(Clone)]
pub struct LiveLight {
    pub pixels: LivePixels,
    pub camera: PictureCamera,
}

/// A [`ViewportPicture::pixel_size`]: stretch the picture over the view.
pub const STRETCHED: u32 = 0;

const SHADER: &str = r#"
struct Params { mode: vec4<f32> };
@group(0) @binding(0) var colour_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> p: Params;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  var o: Out;
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
  return o;
}
fn pixel(uv: vec2<f32>) -> vec2<i32> {
  let size = vec2<f32>(textureDimensions(colour_tex));
  return vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - 1.0));
}
@fragment fn fs_colour(in: Out) -> @location(0) vec4<f32> {
  if (p.mode.z < 0.5) { return textureLoad(colour_tex, pixel(in.uv), 0); }
  // Fragment positions are physical pixel centres in this view's own target.
  let texel = vec2<u32>(in.pos.xy) / u32(p.mode.z);
  return textureLoad(colour_tex, min(texel, textureDimensions(colour_tex) - 1u), 0);
}
// A reduced frame covers several screen pixels per depth sample. A
// constant depth across that footprint cuts holes in sloping item masks.
// Interpolate in projected depth (affine on a plane). Limit each slope
// to the smaller one-sided difference so a silhouette stays a step.
fn slope(lo: f32, mid: f32, hi: f32) -> f32 {
  let a = mid - lo;
  let b = hi - mid;
  return select(0.0, sign(a) * min(abs(a), abs(b)), a * b > 0.0);
}
fn project_depth(z: f32) -> f32 {
  if (z >= 1e30) { return 1.0; }
  if (p.mode.x > 0.5) { return 1.0 - p.mode.y / max(z, p.mode.y); }
  return clamp(z / p.mode.y, 0.0, 1.0);
}
fn neighbour(at: vec2<i32>, last: vec2<i32>, centre: f32) -> f32 {
  let z = textureLoad(depth_tex, clamp(at, vec2<i32>(0), last), 0).r;
  return select(project_depth(z), centre, z >= 1e30);
}
struct Frag { @location(0) colour: vec4<f32>, @builtin(frag_depth) depth: f32 };
@fragment fn fs(in: Out) -> Frag {
  let size = textureDimensions(depth_tex);
  let pos = in.uv * vec2<f32>(size);
  // Allow for rounding in the interpolated UVs at native size.
  const native_step = 0.999;
  let enlarged = any(fwidth(pos) < vec2<f32>(native_step));
  let texel = pixel(in.uv);
  let c = textureLoad(colour_tex, texel, 0);
  let z = textureLoad(depth_tex, texel, 0).r;
  // Nothing drawn here and no sky of its own: the view's background shows.
  if (z >= 1e30 && p.mode.w < 0.5) { discard; }
  var d = project_depth(z);
  if (enlarged && z < 1e30) {
    let last = vec2<i32>(size) - vec2<i32>(1);
    let x = vec2<i32>(1, 0);
    let y = vec2<i32>(0, 1);
    let sx = slope(neighbour(texel-x, last, d), d, neighbour(texel+x, last, d));
    let sy = slope(neighbour(texel-y, last, d), d, neighbour(texel+y, last, d));
    let offset = pos - (vec2<f32>(texel) + vec2<f32>(0.5));
    d = clamp(d + dot(offset, vec2<f32>(sx, sy)), 0.0, 1.0);
  }
  var f: Frag;
  f.colour = c;
  f.depth = d;
  return f;
}
"#;

/// One view's uploaded picture.
struct Picture {
    key: u64,
    size: [u32; 2],
    colour: wgpu::Texture,
    depth: wgpu::Texture,
    writes_depth: bool,
    params: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// Draws Storm's pictures; one per view.
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    colour_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    pictures: HashMap<u32, Picture>,
    samples: u32,
    /// Made with the first picture that reuses light.
    reuser: Option<Reuser>,
    kept: HashMap<u32, Option<Kept>>,
}

/// A view's bindings for this frame.
pub struct Prepared {
    view: u32,
    pub writes_depth: bool,
    /// The picture of a view that reuses light.
    light: Option<wgpu::BindGroup>,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi Storm picture shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Storm picture"),
            entries: &[
                texture(0),
                texture(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Storm picture pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |writes_depth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi Storm picture"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if writes_depth { "fs" } else { "fs_colour" }),
                    compilation_options: Default::default(),
                    // The picture replaces what is there (the cleared view).
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                // Storm's surfaces' depth, for everything drawn over them.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: writes_depth,
                    depth_compare: wgpu::CompareFunction::Always,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        };
        Self {
            pipeline: pipeline(true),
            colour_pipeline: pipeline(false),
            layout,
            pictures: HashMap::new(),
            samples,
            reuser: None,
            kept: HashMap::new(),
        }
    }

    /// Upload `storm`'s picture for `view` if it is new.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: u32,
        frame: &ViewportPicture,
    ) -> Prepared {
        if let Some(light) = &frame.light {
            return self.prepare_light(device, queue, view, frame.key, light);
        }
        self.kept.remove(&view);
        let size = [frame.width.max(1), frame.height.max(1)];
        let writes_depth = frame.depth.is_some();
        let fits = frame.rgba.len() == (size[0] * size[1] * 4) as usize
            && frame
                .depth
                .as_ref()
                .is_none_or(|depth| depth.len() == frame.rgba.len());
        if self
            .pictures
            .get(&view)
            .is_none_or(|p| p.size != size || p.writes_depth != writes_depth)
        {
            let make = |label, format, size: [u32; 2]| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            };
            let colour = make(
                "Live renderer colour",
                wgpu::TextureFormat::Rgba8Unorm,
                size,
            );
            let depth = make(
                "Live renderer distance",
                wgpu::TextureFormat::R32Float,
                if writes_depth { size } else { [1, 1] },
            );
            let params = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Storm picture params"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Storm picture"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &colour.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &depth.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: params.as_entire_binding(),
                    },
                ],
            });
            self.pictures.insert(
                view,
                Picture {
                    // Never a real sequence: the first picture uploads.
                    key: u64::MAX,
                    size,
                    colour,
                    depth,
                    writes_depth,
                    params,
                    group,
                },
            );
        }
        let picture = self.pictures.get_mut(&view).expect("made above");
        if picture.key != frame.key && fits {
            let write = |texture: &wgpu::Texture, bytes: &[u8]| {
                queue.write_texture(
                    texture.as_image_copy(),
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size[0] * 4),
                        rows_per_image: Some(size[1]),
                    },
                    wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                )
            };
            write(&picture.colour, &frame.rgba);
            if let Some(depth) = &frame.depth {
                write(&picture.depth, depth);
            }
            picture.key = frame.key;
        }
        let params: Vec<u8> = [
            if frame.perspective { 1f32 } else { 0. },
            frame.near_or_range.max(1e-9),
            frame.pixel_size as f32,
            if frame.own_sky { 1. } else { 0. },
        ]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
        queue.write_buffer(&picture.params, 0, &params);
        Prepared {
            view,
            writes_depth,
            light: None,
        }
    }

    fn prepare_light(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: u32,
        key: u64,
        light: &LiveLight,
    ) -> Prepared {
        self.pictures.remove(&view);
        let samples = self.samples;
        let reuser = self
            .reuser
            .get_or_insert_with(|| Reuser::new(device, samples));
        let kept = self.kept.entry(view).or_default();
        reuser.take(device, queue, kept, key, &light.pixels);
        let light = kept
            .as_mut()
            .and_then(|kept| reuser.to_draw(device, queue, kept, light.camera));
        Prepared {
            view,
            writes_depth: false,
            light,
        }
    }

    /// Draw the picture (first in the view's main pass).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, prepared: &Prepared) {
        if let Some((reuser, light)) = self.reuser.as_ref().zip(prepared.light.as_ref()) {
            reuser.draw(pass, light);
        } else if let Some(p) = self.pictures.get(&prepared.view) {
            pass.set_pipeline(if prepared.writes_depth {
                &self.pipeline
            } else {
                &self.colour_pipeline
            });
            pass.set_bind_group(0, &p.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Free a view's picture (Storm turned off, the view closed).
    pub fn forget(&mut self, view: u32) {
        self.pictures.remove(&view);
        self.kept.remove(&view);
    }
}
