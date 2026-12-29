//! VAC-G01..05. Analytic, two-sided plane grids have no finite world-origin
//! patch. All intersections use the same camera rays and major planes as input.
//! Density/fade are Operandi rendering choices, not measured reference defaults.
use crate::{Camera, View, theme::viewport as palette};
use eframe::egui::Rect;
use egui_wgpu::wgpu::{self, util::DeviceExt};
use glam::{DMat3, DVec3};

fn focus_distance(camera: &Camera, rect: Rect, normal: DVec3, center: DVec3) -> f64 {
    if camera.view != View::Perspective {
        return camera.distance;
    }
    camera
        .normal_point(rect.center(), rect, normal, center)
        .map(|p| {
            (p - camera.basis().0)
                .dot(camera.basis().3)
                .max(camera.distance)
        })
        .unwrap_or(camera.distance)
        .clamp(0.0001, 1e12)
}
thread_local! {
    /// Fixed grid square size (Preferences > Grid and Work Plane), if any.
    static FIXED: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
/// Use a fixed grid square size, or `None` for dynamic spacing.
pub fn set_fixed(size: Option<f64>) {
    FIXED.with(|f| f.set(size.filter(|s| s.is_finite() && *s > 0.)));
}
/// Plane and Grid Increments: which spacings the dynamic grid steps
/// through as you zoom (GS-12/33). Each choice is a series repeated for
/// every power of ten: "10, 20, 50" is ... 0.1, 0.2, 0.5, 1, 2, 5 ...
/// The aliases are the names saved before 2026-12-25.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Increments {
    #[serde(alias = "Tens")]
    Ten,
    TenTwenty,
    TenTwentyFive,
    TenTwentyAndTwentyFive,
    #[serde(alias = "OneFive")]
    TenFifty,
    /// The old Powers of 2 has no series of its own here; this one steps
    /// nearest to it.
    #[default]
    #[serde(alias = "OneTwoFive", alias = "Twos")]
    TenTwentyFifty,
    TenTwentyFiveFifty,
}
impl Increments {
    pub const ALL: [Self; 7] = [
        Self::Ten,
        Self::TenTwenty,
        Self::TenTwentyFive,
        Self::TenTwentyAndTwentyFive,
        Self::TenFifty,
        Self::TenTwentyFifty,
        Self::TenTwentyFiveFifty,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Ten => "10",
            Self::TenTwenty => "10, 20",
            Self::TenTwentyFive => "10, 25",
            Self::TenTwentyAndTwentyFive => "10, 20, 25",
            Self::TenFifty => "10, 50",
            Self::TenTwentyFifty => "10, 20, 50",
            Self::TenTwentyFiveFifty => "10, 25, 50",
        }
    }
    /// The series within one power of ten, and the start of the next.
    fn series(self) -> &'static [f64] {
        match self {
            Self::Ten => &[1., 10.],
            Self::TenTwenty => &[1., 2., 10.],
            Self::TenTwentyFive => &[1., 2.5, 10.],
            Self::TenTwentyAndTwentyFive => &[1., 2., 2.5, 10.],
            Self::TenFifty => &[1., 5., 10.],
            Self::TenTwentyFifty => &[1., 2., 5., 10.],
            Self::TenTwentyFiveFifty => &[1., 2.5, 5., 10.],
        }
    }
    /// The smallest step in this series at least `desired`.
    pub fn step(self, desired: f64) -> f64 {
        let decade = 10_f64.powf(desired.log10().floor());
        let fraction = desired / decade;
        let step = self.series().iter().find(|&&s| fraction <= s);
        decade * step.copied().unwrap_or(10.)
    }
}
thread_local! {
    static INCREMENTS: std::cell::Cell<Increments> = const { std::cell::Cell::new(Increments::TenTwentyFifty) };
}
pub fn set_increments(increments: Increments) {
    INCREMENTS.with(|c| c.set(increments));
}
thread_local! {
    /// Coordinate Rounding's Fixed Increment: (size, forced). Fixed keeps
    /// the dynamic grid from getting finer than `size`; Forced Fixed holds
    /// it at `size` at every zoom.
    static FLOOR: std::cell::Cell<Option<(f64, bool)>> = const { std::cell::Cell::new(None) };
}
pub fn set_floor(floor: Option<(f64, bool)>) {
    FLOOR.with(|c| c.set(floor.filter(|(s, _)| s.is_finite() && *s > 0.)));
}
/// The normal of major plane `plane` (0 XZ, 1 YZ, 2 XY).
fn major_normal(plane: u8) -> DVec3 {
    match plane {
        1 => DVec3::X,
        2 => DVec3::Z,
        _ => DVec3::Y,
    }
}
pub fn spacing(camera: &Camera, rect: Rect, plane: u8, center: DVec3) -> f64 {
    spacing_along(camera, rect, major_normal(plane), center)
}
/// `spacing` for the plane through `center` with normal `normal` (a
/// turned work plane, WP-01).
pub fn spacing_along(camera: &Camera, rect: Rect, normal: DVec3, center: DVec3) -> f64 {
    let desired = focus_distance(camera, rect, normal, center) * 28.
        / (rect.height().max(1.) as f64 * camera.lens);
    // A fixed grid keeps its size until its lines would crowd (closer than
    // the dynamic grid's spacing), then spaces dynamically.
    if let Some(size) = FIXED.with(std::cell::Cell::get)
        && size >= desired
        && !matches!(FLOOR.with(std::cell::Cell::get), Some((_, true)))
    {
        return size;
    }
    let step = INCREMENTS.with(std::cell::Cell::get).step(desired);
    match FLOOR.with(std::cell::Cell::get) {
        Some((size, true)) => size,
        Some((size, false)) => step.max(size),
        None => step,
    }
}
/// The major plane an axis-aligned view (Top, Front, Side…) looks straight
/// at, or `None` for Perspective and free Orthographic.
pub fn axis_view_plane(camera: &Camera) -> Option<u8> {
    if matches!(camera.view, View::Perspective | View::Orthographic) {
        return None;
    }
    Some(camera.plane_faced(DMat3::IDENTITY))
}
/// How a grid layer draws its plane's two axis lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axes {
    Hidden,
    /// In the X, Y and Z axis colours.
    Colored,
    /// In the grid's own grey (GS-31/32).
    Grey,
}
pub struct Display {
    pub plane: u8,
    /// A turned work plane's axes (columns X, normal, Z; WP-01): the grid
    /// lies in its X-Z plane instead of on `plane`.
    pub turn: Option<DMat3>,
    pub center: DVec3,
    pub axes: Axes,
    pub workplane: bool,
    pub visible: bool,
    pub opacity: f32,
    /// Draw only the plane's two zero lines, solid and dark, across the
    /// whole viewport (the Top/Front/Side views' centre lines).
    pub zero_axes: bool,
    /// Draw Faded Grid: lines fade out with distance from the eye.
    pub fade: bool,
}
pub struct PlaneGrid {
    pub data: Vec<f32>,
}
impl PlaneGrid {
    pub fn new(camera: &Camera, rect: Rect, display: Display, scale: f32) -> Self {
        let Display {
            plane,
            turn,
            center,
            axes,
            workplane,
            visible,
            opacity,
            zero_axes,
            fade,
        } = display;
        let (eye, right, up, forward) = camera.basis();
        let (u, v) = match (turn, plane) {
            (Some(frame), _) => (frame.x_axis, frame.z_axis),
            (None, 1) => (DVec3::Y, DVec3::Z),
            (None, 2) => (DVec3::X, DVec3::Y),
            (None, _) => (DVec3::X, DVec3::Z),
        };
        let normal = u.cross(v).normalize_or_zero();
        let step = spacing_along(camera, rect, normal, center);
        // Recenter in double precision on a major lattice intersection before
        // uploading floats. Distant mesh positions do not lose fine divisions.
        let target = camera
            .normal_point(rect.center(), rect, normal, center)
            .unwrap_or(camera.target)
            - center;
        let origin = center
            + u * (target.dot(u) / (step * 5.)).floor() * step * 5.
            + v * (target.dot(v) / (step * 5.)).floor() * step * 5.;
        let mut data = Vec::new();
        let mut push =
            |v: DVec3, w: f64| data.extend([v.x as f32, v.y as f32, v.z as f32, w as f32]);
        push(eye - origin, step);
        push(right, rect.width() as f64 / rect.height().max(1.) as f64);
        push(up, focus_distance(camera, rect, normal, center));
        push(
            forward,
            if camera.view == View::Perspective {
                1.
            } else {
                0.
            },
        );
        push(u, (rect.width() * scale) as f64);
        push(v, (rect.height() * scale) as f64);
        let c = if workplane {
            palette::work_plane()
        } else {
            palette::grid()
        };
        push(
            DVec3::new(c.r() as f64, c.g() as f64, c.b() as f64) / 255.,
            if axes != Axes::Hidden || zero_axes {
                1.
            } else {
                0.
            },
        );
        for a in [u, v] {
            // The world axis this grid axis runs nearest (exact for a
            // major plane; a turned plane's tint follows its nearest).
            let m = a.abs();
            let index = if m.x >= m.y && m.x >= m.z {
                0
            } else if m.y >= m.z {
                1
            } else {
                2
            };
            let c = if zero_axes {
                palette::zero_axes()
            } else if axes == Axes::Grey {
                palette::grid()
            } else {
                palette::grid_axes()[index]
            };
            push(
                DVec3::new(c.r() as f64, c.g() as f64, c.b() as f64) / 255.,
                origin.dot(if a == u { v } else { u }) - center.dot(if a == u { v } else { u }),
            );
        }
        data.extend([
            if visible { 1. } else { 0. },
            scale,
            if opacity.is_finite() {
                opacity.clamp(0., 1.)
            } else {
                0.
            },
            if zero_axes { 1. } else { 0. },
        ]);
        // The view's lens: the grid's rays must match the mesh's projection,
        // which follows `camera.lens` (Maximise/Restore and Flatness of
        // Perspective change it; Camera view sets it).
        // view.z, view.w: the perspective near clip (and 0), or the
        // orthographic depth offset and range, so the grid's depth matches
        // the meshes' (`gpu_scene::camera_uniform`).
        let (depth_a, depth_b) = if camera.view == View::Perspective {
            (camera.near(), 0.)
        } else {
            camera.ortho_depth()
        };
        data.extend([
            camera.lens as f32,
            if fade { 1. } else { 0. },
            depth_a as f32,
            depth_b as f32,
        ]);
        Self { data }
    }
}
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    /// Depth-tested against what is drawn: over meshes (drawn after the
    /// solid ones) and Perspective backdrops (original-compatible A5).
    tested: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}
impl Renderer {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi analytic workplane grid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Grid snapshot"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Grid pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let make = |entry: &str, compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Infinite major-plane grid"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: false,
                    depth_compare: compare,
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
        let pipeline = make("fs", wgpu::CompareFunction::Always);
        // Original-compatible A5: only the grid in front of what is drawn.
        let tested = make("fs_depth", wgpu::CompareFunction::Less);
        Self {
            pipeline,
            tested,
            layout,
        }
    }
    pub fn prepare(&self, device: &wgpu::Device, grid: &PlaneGrid) -> wgpu::BindGroup {
        let bytes: Vec<_> = grid.data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Grid immutable camera/plane snapshot"),
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Grid bindings"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        })
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, bindings: &[wgpu::BindGroup]) {
        self.draw_with(pass, bindings, false);
    }
    /// `tested`: only where the grid is nearer than the depth already
    /// drawn (a Perspective backdrop over meshes, original-compatible A5).
    pub fn draw_with(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &[wgpu::BindGroup],
        tested: bool,
    ) {
        pass.set_pipeline(if tested { &self.tested } else { &self.pipeline });
        for binding in bindings {
            pass.set_bind_group(0, binding, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
