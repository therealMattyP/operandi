//! Reusing light between a live renderer's pictures (the Cycles view).
//!
//! A moved camera makes Cycles start again from coarse, noisy blocks,
//! though most of what the view shows was already rendered cleanly from
//! the last angle. This keeps that last clean picture and each pixel's
//! distance on the graphics card and shows it from the new camera:
//!
//! - **warp** draws the old picture as a surface (a grid of its distances)
//!   seen from the new camera. Spots it couldn't see stay empty.
//! - **gather** adds each coarse moving picture to the *recent light*, a
//!   half-size running average carried along the same way.
//! - **compose** makes the moving picture: the warped clean picture, moved
//!   to the recent light where the two differ by more than the noise
//!   (reflections, highlights), and the recent light in the empty spots.
//! - **settle** blends that into the full-size pictures once the camera
//!   stops. The old light's share falls to nothing ([`worth`]), so the
//!   finished picture is the renderer's own, to the last bit.
//!
//! Only a camera move reuses light. Anything else that changes the picture
//! (an edit, a material, a light, a setting) comes with a new `epoch`,
//! which forgets it all: old light would be wrong there.
use egui_wgpu::wgpu;
use glam::DVec3;
use half::f16;
use std::sync::Arc;

const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DISTANCE: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The recent light averages about this many pictures.
const RECENT_PICTURES: f32 = 10.;
/// The recent light has one texel per this many view pixels.
const RECENT_SCALE: u32 = 2;
/// Texels between the warp grid's corners. The light is still read at full
/// detail; only where a surface ends is it this coarse.
const GRID_STEP: u32 = 2;
/// What a clean pixel's old light is worth, in samples. A still picture
/// worth as much has no old light left.
const CLEAN_WORTH: f32 = 64.;
/// Denoising makes a picture look like one of this many times the samples.
const DENOISED_WORTH: f32 = 4.;

/// What a still picture is worth next to old light, in samples.
pub fn worth(samples: u32, denoised: bool, finished: bool) -> f32 {
    if finished {
        return CLEAN_WORTH;
    }
    let times = if denoised { DENOISED_WORTH } else { 1. };
    (samples.max(1) as f32 * times).min(CLEAN_WORTH)
}

/// The perspective camera a picture was rendered from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureCamera {
    pub eye: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub forward: DVec3,
    /// Tangent of half the vertical field of view.
    pub half_height_tan: f64,
}

/// One picture from the live renderer, with what reusing its light needs.
#[derive(Clone, Debug)]
pub struct LivePixels {
    /// Pictures that share light have the same one.
    pub epoch: u64,
    /// The pose it belongs to: refined pictures of one pose share it.
    pub pose: u64,
    pub camera: PictureCamera,
    /// The whole view's size in pixels.
    pub view: [u32; 2],
    /// This picture's size, and how many view pixels one of its texels
    /// covers each way, from the top left corner. A picture smaller than
    /// the view is one of a moving camera.
    pub size: [u32; 2],
    pub texel: [f32; 2],
    /// Linear RGBA, top row first.
    pub light: Arc<Vec<f16>>,
    /// Along the view axis, top row first. Empty: not known, so the
    /// picture is shown as it is.
    pub distance: Arc<Vec<f32>>,
    /// [`worth`]; full-size pictures only.
    pub worth: f32,
}

impl LivePixels {
    fn still(&self) -> bool {
        self.size == self.view
    }

    /// Nothing but this picture is shown.
    pub fn stands_alone(&self) -> bool {
        self.still() && self.worth >= CLEAN_WORTH
    }
}

/// Light and distance textures of one size.
struct Layer {
    light: wgpu::TextureView,
    distance: wgpu::TextureView,
    size: [u32; 2],
}

/// Where the shown picture came from.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    key: u64,
    pose: u64,
    camera: PictureCamera,
    /// A full-size picture: `shown` is the newest clean one.
    still: bool,
}

/// One view's kept light.
pub struct Kept {
    view: [u32; 2],
    epoch: u64,
    /// The last clean picture while the camera moves; while it is still,
    /// the old light fresh pictures blend into.
    clean: Layer,
    clean_camera: Option<PictureCamera>,
    /// The still pose whose old light `clean` holds.
    old_pose: Option<u64>,
    warped: Layer,
    shown: Layer,
    recent: [Layer; 2],
    depth: [wgpu::TextureView; 2],
    now: Option<Shown>,
    /// The camera `warped` shows `shown` from, when it does.
    late: Option<PictureCamera>,
}

impl Kept {
    fn new(device: &wgpu::Device, view: [u32; 2], epoch: u64) -> Self {
        let small = view.map(|n| n.div_ceil(RECENT_SCALE));
        let use_ = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let layer = |size| Layer {
            light: texture(device, size, LIGHT, use_).create_view(&Default::default()),
            distance: texture(device, size, DISTANCE, use_).create_view(&Default::default()),
            size,
        };
        let depth = |size| {
            texture(device, size, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default())
        };
        Self {
            view,
            epoch,
            clean: layer(view),
            clean_camera: None,
            old_pose: None,
            warped: layer(view),
            shown: layer(view),
            recent: [layer(small), layer(small)],
            depth: [depth(view), depth(small)],
            now: None,
            late: None,
        }
    }

    fn forget(&mut self, epoch: u64) {
        self.epoch = epoch;
        self.now = None;
        self.clean_camera = None;
        self.old_pose = None;
        self.late = None;
    }
}

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Operandi reused light"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// What a pass is told besides its textures (`Params` in the shader).
#[derive(Clone, Copy)]
struct Told {
    from: PictureCamera,
    to: PictureCamera,
    grid: [u32; 2],
    view: [u32; 2],
    /// View pixels per texel of the new picture.
    texel: [f32; 2],
    /// The new picture's.
    worth: f32,
    /// There is recent light; to `warp`, the picture is the clean one.
    recent: bool,
}

impl Told {
    fn bytes(&self) -> Vec<u8> {
        let (from, to) = (&self.from, &self.to);
        // The old camera seen from the new one. Worked out in f64 first:
        // both can be far from the scene's origin.
        let offset = from.eye - to.eye;
        let row = |axis: DVec3| {
            [
                axis.dot(from.right),
                axis.dot(from.up),
                axis.dot(from.forward),
                axis.dot(offset),
            ]
        };
        let aspect = f64::from(self.view[0]) / f64::from(self.view[1]);
        let lens = |c: &PictureCamera| [c.half_height_tan * aspect, c.half_height_tan];
        let ([fx, fy], [tx, ty]) = (lens(from), lens(to));
        let mut bytes = Vec::with_capacity(112);
        for numbers in [row(to.right), row(to.up), row(to.forward), [fx, fy, tx, ty]] {
            bytes.extend(numbers.iter().flat_map(|n| (*n as f32).to_le_bytes()));
        }
        let grid = [self.grid[0], self.grid[1], GRID_STEP, 0];
        bytes.extend(grid.iter().flat_map(|n| n.to_le_bytes()));
        let [w, h] = self.view.map(|n| n as f32);
        let recent = if self.recent { 1. } else { 0. };
        for n in [w, h, CLEAN_WORTH, self.worth] {
            bytes.extend(n.to_le_bytes());
        }
        for n in [RECENT_PICTURES, recent, self.texel[0], self.texel[1]] {
            bytes.extend(n.to_le_bytes());
        }
        bytes
    }
}

/// The warp grid's corners over a picture of `size`.
fn grid(size: [u32; 2]) -> [u32; 2] {
    size.map(|n| n.div_ceil(GRID_STEP).max(2))
}

/// The grid's triangles, for the sizes warped last.
struct GridIndices {
    grid: [u32; 2],
    buffer: wgpu::Buffer,
    count: u32,
}

impl GridIndices {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, grid: [u32; 2]) -> Self {
        let [columns, rows] = grid;
        let corners = (0..rows - 1).flat_map(|y| {
            (0..columns - 1).flat_map(move |x| {
                let a = y * columns + x;
                let b = a + columns;
                [a, b, a + 1, a + 1, b, b + 1]
            })
        });
        let bytes: Vec<u8> = corners.flat_map(u32::to_le_bytes).collect();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi reused light grid"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &bytes);
        Self {
            grid,
            buffer,
            count: (bytes.len() / 4) as u32,
        }
    }
}

/// The passes, shared by every view.
pub struct Reuser {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    warp: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    settle: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
    grids: Vec<GridIndices>,
}

impl Reuser {
    /// `samples`: the view's own pass is this multisampled.
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi reused light"),
            source: wgpu::ShaderSource::Wgsl(include_str!("reuse_light.wgsl").into()),
        });
        let layout = bindings(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi reused light"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let make = |vertex, fragment, targets: &[_], depth, samples| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi reused light"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets,
                }),
                primitive: Default::default(),
                depth_stencil: Option::map(depth, |depth_compare| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: depth_compare != wgpu::CompareFunction::Always,
                    depth_compare,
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
        let layer: [Option<wgpu::ColorTargetState>; 2] =
            [Some(LIGHT.into()), Some(DISTANCE.into())];
        let full = |fragment| make("full_view", fragment, &layer, None, 1);
        let nearest = Some(wgpu::CompareFunction::GreaterEqual);
        let view = [Some(wgpu::TextureFormat::Rgba8Unorm.into())];
        let over_all = Some(wgpu::CompareFunction::Always);
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            warp: make("warp_corner", "warp", &layer, nearest, 1),
            gather: full("gather"),
            compose: full("compose"),
            settle: full("settle"),
            show: make("full_view", "show", &view, over_all, samples),
            layout,
            grids: Vec::new(),
        }
    }

    /// Takes in `pixels`, picture number `key` (nothing to do for one it
    /// already has), and works out the picture to show.
    pub fn take(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kept: &mut Option<Kept>,
        key: u64,
        pixels: &LivePixels,
    ) {
        let view = pixels.view.map(|n| n.max(1));
        let kept = match kept {
            Some(kept) if kept.view == view => kept,
            _ => kept.insert(Kept::new(device, view, pixels.epoch)),
        };
        if kept.epoch != pixels.epoch {
            kept.forget(pixels.epoch);
        }
        if kept.now.is_some_and(|now| now.key == key) {
            return;
        }
        let size = pixels.size;
        let texels = size[0] as usize * size[1] as usize;
        if texels == 0 || pixels.light.len() != texels * 4 || pixels.distance.len() != texels {
            return;
        }
        self.prepare_grids(device, queue, kept);
        let fresh = upload(device, queue, pixels);
        let mut run = Run {
            device,
            queue,
            encoder: device.create_command_encoder(&Default::default()),
            reuser: self,
        };
        if pixels.still() {
            run.still(kept, &fresh, pixels);
        } else {
            run.moving(kept, &fresh, pixels);
        }
        queue.submit([run.encoder.finish()]);
        kept.late = None;
        kept.now = Some(Shown {
            key,
            pose: pixels.pose,
            camera: pixels.camera,
            still: pixels.still(),
        });
    }

    /// The picture for a view now looking through `camera`, for [`Self::draw`].
    /// Pictures arrive slower than the screen refreshes, so the last one is
    /// moved on to the newest camera.
    pub fn to_draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kept: &mut Kept,
        camera: PictureCamera,
    ) -> Option<wgpu::BindGroup> {
        let now = kept.now?;
        let mut run = Run {
            device,
            queue,
            encoder: device.create_command_encoder(&Default::default()),
            reuser: self,
        };
        let moved = now.camera != camera;
        if moved && kept.late != Some(camera) {
            let told = told(kept.view, now.camera, camera);
            run.warp(told, &kept.shown, &kept.warped, &kept.depth[0]);
            kept.late = Some(camera);
        }
        let told = Told {
            recent: moved,
            ..told(kept.view, camera, camera)
        };
        let group = run.group(told, [&kept.warped, &kept.shown]);
        queue.submit([run.encoder.finish()]);
        Some(group)
    }

    /// Draws [`Self::to_draw`]'s picture over the whole view.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, picture: &wgpu::BindGroup) {
        pass.set_pipeline(&self.show);
        pass.set_bind_group(0, picture, &[]);
        pass.draw(0..3, 0..1);
    }

    fn prepare_grids(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, kept: &Kept) {
        let wanted = [kept.shown.size, kept.recent[0].size].map(grid);
        for grid in wanted {
            if !self.grids.iter().any(|g| g.grid == grid) {
                // Another view may still use its sizes: drop only the oldest.
                self.grids.truncate(7);
                self.grids.insert(0, GridIndices::new(device, queue, grid));
            }
        }
    }
}

fn bindings(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: both,
        ty,
        count: None,
    };
    let picture = |binding, filterable| {
        entry(
            binding,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        )
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi reused light"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            picture(2, true),
            picture(3, false),
            picture(4, true),
            picture(5, false),
        ],
    })
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &LivePixels) -> Layer {
    let size = pixels.size;
    let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let make = |format, bytes: Vec<u8>| {
        let texture = texture(device, size, format, usage);
        queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes.len() as u32 / size[1]),
                rows_per_image: Some(size[1]),
            },
            texture.size(),
        );
        texture.create_view(&Default::default())
    };
    let light = pixels.light.iter().flat_map(|n| n.to_le_bytes()).collect();
    let distance = pixels
        .distance
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    Layer {
        light: make(LIGHT, light),
        distance: make(DISTANCE, distance),
        size,
    }
}

fn told(view: [u32; 2], from: PictureCamera, to: PictureCamera) -> Told {
    Told {
        from,
        to,
        grid: [0; 2],
        view,
        texel: [1.; 2],
        worth: CLEAN_WORTH,
        recent: false,
    }
}

/// One picture's passes, in one command buffer.
struct Run<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    encoder: wgpu::CommandEncoder,
    reuser: &'a Reuser,
}

impl Run<'_> {
    /// A coarse picture while the camera moves.
    fn moving(&mut self, kept: &mut Kept, fresh: &Layer, pixels: &LivePixels) {
        let mut step = Told {
            texel: pixels.texel,
            ..told(kept.view, pixels.camera, pixels.camera)
        };
        if kept.now.is_some_and(|now| now.still) {
            // The move starts here: the picture shown is the clean one.
            std::mem::swap(&mut kept.clean, &mut kept.shown);
            kept.clean_camera = kept.now.map(|now| now.camera);
            kept.old_pose = None;
        }
        self.carry(kept, pixels.camera);
        let [old, new] = &kept.recent;
        self.fill(&self.reuser.gather, step, [old, fresh], new);
        step.recent = true;
        self.fill(&self.reuser.compose, step, [&kept.warped, new], &kept.shown);
        kept.recent.swap(0, 1);
    }

    /// A full-size picture: the camera stands still.
    fn still(&mut self, kept: &mut Kept, fresh: &Layer, pixels: &LivePixels) {
        let step = told(kept.view, pixels.camera, pixels.camera);
        // The pose's first full-size picture; coarse ones may come before it.
        let first = kept.old_pose != Some(pixels.pose)
            && kept
                .now
                .is_some_and(|now| !now.still || now.pose != pixels.pose);
        if first && !pixels.stands_alone() {
            // What the view showed, from this pose: the old light every
            // picture of the pose blends into.
            let moved = kept.now.is_some_and(|now| !now.still);
            if !moved {
                std::mem::swap(&mut kept.clean, &mut kept.shown);
                kept.clean_camera = kept.now.map(|now| now.camera);
            }
            self.carry(kept, pixels.camera);
            let recent = Told {
                recent: moved,
                // The recent light's own detail, not a block's.
                texel: [RECENT_SCALE as f32 * 2.; 2],
                ..step
            };
            let from = [&kept.warped, &kept.recent[0]];
            self.fill(&self.reuser.compose, recent, from, &kept.clean);
            kept.clean_camera = Some(pixels.camera);
            kept.old_pose = Some(pixels.pose);
        }
        // A pose that began without old light never mixes any in.
        let worth = if kept.old_pose == Some(pixels.pose) {
            pixels.worth
        } else {
            CLEAN_WORTH
        };
        let step = Told { worth, ..step };
        self.fill(&self.reuser.settle, step, [&kept.clean, fresh], &kept.shown);
    }

    /// Moves the clean picture (into `warped`) and the recent light (into
    /// `recent[0]`) to `camera`. A move's recent light starts as the clean
    /// picture; without either, both are left empty.
    fn carry(&mut self, kept: &mut Kept, camera: PictureCamera) {
        let clean = kept.clean_camera.unwrap_or(camera);
        let to_clean = Told {
            recent: true,
            ..told(kept.view, clean, camera)
        };
        if kept.clean_camera.is_some() {
            self.warp(to_clean, &kept.clean, &kept.warped, &kept.depth[0]);
        } else {
            self.empty(&kept.warped);
        }
        let from = match kept.now {
            Some(now) if !now.still => Some(told(kept.view, now.camera, camera)),
            _ => None,
        };
        match from {
            Some(told) => self.warp(told, &kept.recent[0], &kept.recent[1], &kept.depth[1]),
            None if kept.clean_camera.is_some() => {
                self.warp(to_clean, &kept.clean, &kept.recent[1], &kept.depth[1]);
            }
            None => self.empty(&kept.recent[1]),
        }
        kept.recent.swap(0, 1);
    }

    fn warp(&mut self, told: Told, from: &Layer, to: &Layer, depth: &wgpu::TextureView) {
        let grid = grid(from.size);
        let group = self.group(Told { grid, ..told }, [from, from]);
        let Some(indices) = self.reuser.grids.iter().find(|g| g.grid == grid) else {
            return;
        };
        let mut pass = pass(&mut self.encoder, to, Some(depth));
        pass.set_pipeline(&self.reuser.warp);
        pass.set_bind_group(0, &group, &[]);
        pass.set_index_buffer(indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..indices.count, 0, 0..1);
    }

    fn fill(&mut self, pipeline: &wgpu::RenderPipeline, told: Told, from: [&Layer; 2], to: &Layer) {
        let group = self.group(told, from);
        let mut pass = pass(&mut self.encoder, to, None);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn empty(&mut self, layer: &Layer) {
        pass(&mut self.encoder, layer, None);
    }

    fn group(&self, told: Told, [old, new]: [&Layer; 2]) -> wgpu::BindGroup {
        let bytes = told.bytes();
        let params = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi reused light"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&params, 0, &bytes);
        let views = [&old.light, &old.distance, &new.light, &new.distance];
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.reuser.sampler),
            },
        ];
        entries.extend(
            (2..)
                .zip(views)
                .map(|(binding, view)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                }),
        );
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi reused light"),
            layout: &self.reuser.layout,
            entries: &entries,
        })
    }
}

/// A pass into `to`, which starts out empty (distance 0).
fn pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    to: &Layer,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'e> {
    let target = |view| {
        Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Operandi reused light"),
        color_attachments: &[target(&to.light), target(&to.distance)],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}
