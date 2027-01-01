//! Reused light on a real (headless) graphics card, with pictures of a
//! scene simple enough to work out here: a red ball before a striped wall.
use super::reuse_light::*;
use egui_wgpu::wgpu;
use glam::DVec3;
use half::f16;
use std::sync::Arc;

const VIEW: [u32; 2] = [160, 96];
const BLOCK: u32 = 8;
const BALL: DVec3 = DVec3::new(0., 0., -2.);
const BALL_RADIUS: f64 = 0.4;
const WALL: f64 = -5.;

fn camera(x: f64) -> PictureCamera {
    PictureCamera {
        eye: DVec3::new(x, 0., 0.),
        right: DVec3::X,
        up: DVec3::Y,
        forward: -DVec3::Z,
        half_height_tan: 0.4,
    }
}

/// What the ray through `at` (view pixels) hits: its light, all of it
/// times `lit`, and its distance.
fn hit(camera: &PictureCamera, at: [f64; 2], lit: f64) -> ([f64; 3], f64) {
    let [w, h] = VIEW.map(f64::from);
    let x = (at[0] / w * 2. - 1.) * camera.half_height_tan * w / h;
    let y = (1. - at[1] / h * 2.) * camera.half_height_tan;
    let ray = camera.forward + camera.right * x + camera.up * y;
    let to_ball = BALL - camera.eye;
    let (a, b) = (ray.length_squared(), ray.dot(to_ball));
    let inside = b * b - a * (to_ball.length_squared() - BALL_RADIUS * BALL_RADIUS);
    if inside > 0. {
        return ([0.7 * lit, 0., 0.], (b - inside.sqrt()) / a);
    }
    let distance = (WALL - camera.eye.z) / ray.z;
    let stripe = ((camera.eye + ray * distance).x * 6.).sin() * 0.2 + 0.4;
    ([0.1 * lit, stripe * lit, 0.3 * lit], distance)
}

/// A picture with one texel per `block` pixels, the way Cycles sends it.
fn picture(pose: u64, camera: PictureCamera, block: u32, lit: f64) -> LivePixels {
    let size = VIEW.map(|n| n.div_ceil(block));
    let (mut light, mut distance) = (Vec::new(), Vec::new());
    for y in 0..size[1] {
        for x in 0..size[0] {
            let at = [x, y].map(|n| (f64::from(n) + 0.5) * f64::from(block));
            let (colour, far) = hit(&camera, at, lit);
            light.extend(colour.map(f16::from_f64));
            light.push(f16::ONE);
            distance.push(far as f32);
        }
    }
    LivePixels {
        epoch: 1,
        pose,
        camera,
        view: VIEW,
        size,
        texel: [block as f32; 2],
        light: Arc::new(light),
        distance: Arc::new(distance),
        worth: worth(0, false, block == 1),
    }
}

/// A view that reuses light, away from the app.
pub(crate) struct TestView {
    state: egui_wgpu::RenderState,
    reuser: Reuser,
    kept: Option<Kept>,
    key: u64,
}

impl TestView {
    pub(crate) fn new() -> Option<Self> {
        let state = crate::performance_tests::headless_gpu()?;
        Some(Self {
            reuser: Reuser::new(&state.device, 1),
            state,
            kept: None,
            key: 0,
        })
    }

    pub(crate) fn take(&mut self, pixels: &LivePixels) {
        self.key += 1;
        let (device, queue) = (&self.state.device, &self.state.queue);
        self.reuser
            .take(device, queue, &mut self.kept, self.key, pixels);
    }

    /// Waits for the graphics card.
    pub(crate) fn finish(&self) {
        let device = &self.state.device;
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }

    /// Display RGBA, top row first, as the view shows it from `camera`.
    pub(crate) fn shown(&mut self, camera: PictureCamera, [w, h]: [u32; 2]) -> Vec<[u8; 4]> {
        let (device, queue) = (&self.state.device, &self.state.queue);
        let kept = self.kept.as_mut().unwrap();
        let group = self.reuser.to_draw(device, queue, kept, camera).unwrap();
        let target = |format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let colour = target(wgpu::TextureFormat::Rgba8Unorm);
        let depth = target(wgpu::TextureFormat::Depth32Float);
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &colour.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.create_view(&Default::default()),
                depth_ops: Some(Default::default()),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        self.reuser.draw(&mut pass, &group);
        drop(pass);
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            colour.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            colour.size(),
        );
        queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.finish();
        let bytes = buffer.slice(..).get_mapped_range();
        let rows = bytes.chunks(row as usize);
        rows.flat_map(|line| line[..w as usize * 4].as_chunks::<4>().0.to_vec())
            .collect()
    }

    fn view(&mut self, x: f64) -> Vec<[u8; 4]> {
        self.shown(camera(x), VIEW)
    }
}

/// The scene from `x`, in display colours.
fn truth(x: f64, lit: f64) -> Vec<[u8; 4]> {
    let encoded = |c: f64| {
        let curve = 1.055 * c.powf(1. / 2.4) - 0.055;
        let c = if c <= 0.0031308 { c * 12.92 } else { curve };
        (c.min(1.) * 255.).round() as u8
    };
    let pixels = (0..VIEW[0] * VIEW[1]).map(|i| {
        let at = [i % VIEW[0], i / VIEW[0]].map(|n| f64::from(n) + 0.5);
        let [r, g, b] = hit(&camera(x), at, lit).0.map(encoded);
        [r, g, b, 255]
    });
    pixels.collect()
}

fn off(a: &[u8; 4], b: &[u8; 4]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
}

/// The share of pixels more than `by` display steps off.
fn share_off(a: &[[u8; 4]], b: &[[u8; 4]], by: u8) -> f64 {
    let far = a.iter().zip(b).filter(|(a, b)| off(a, b) > by).count();
    far as f64 / a.len() as f64
}

/// Skips the rest of a test on a machine without a graphics card.
macro_rules! view_or_return {
    () => {
        match TestView::new() {
            Some(view) => view,
            None => return,
        }
    };
}

#[test]
fn a_moving_picture_keeps_the_clean_detail() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    let blocks = picture(2, camera(0.1), BLOCK, 1.);
    view.take(&blocks);
    let shown = view.view(0.1);
    // Only edges and what the ball uncovered may differ.
    assert!(share_off(&shown, &truth(0.1, 1.), 6) < 0.05);
    // A camera that moved on since is shown from where it is now.
    let shown = view.view(0.12);
    assert!(share_off(&shown, &truth(0.12, 1.), 10) < 0.06);
    // Without the clean picture there are only the blocks to go by.
    let mut without = view_or_return!();
    without.take(&blocks);
    assert!(share_off(&without.view(0.1), &truth(0.1, 1.), 6) > 0.2);
}

/// Where the ball was there is wall now, while moving and at rest.
#[test]
fn a_moved_camera_leaves_no_ghost() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    let ghosts = |shown: &[[u8; 4]], x: f64| {
        let wanted = truth(x, 1.);
        let red = |p: &[u8; 4]| p[0] > 150 && p[1] < 60;
        // The ball's own edge may be off by a block.
        let near = |i: usize| {
            let (w, r) = (VIEW[0] as i32, BLOCK as i32);
            let (px, py) = (i as i32 % w, i as i32 / w);
            (-r..=r).any(|dy| {
                (-r..=r).any(|dx| {
                    let (x, y) = (px + dx, py + dy);
                    let inside = x >= 0 && y >= 0 && x < w && y < VIEW[1] as i32;
                    inside && red(&wanted[(y * w + x) as usize])
                })
            })
        };
        let left = shown.iter().enumerate();
        left.filter(|(i, p)| p[0] > 120 && !near(*i)).count()
    };
    let mut x = 0.;
    for pose in 2..14 {
        x += 0.05;
        view.take(&picture(pose, camera(x), BLOCK, 1.));
        assert_eq!(ghosts(&view.view(x), x), 0, "at {x}");
    }
    let mut still = picture(20, camera(x), 1, 1.);
    still.worth = worth(1, false, false);
    view.take(&still);
    assert_eq!(ghosts(&view.view(x), x), 0);
    assert!(share_off(&view.view(x), &truth(x, 1.), 12) < 0.05);
}

/// Without a graphics card Cycles itself starts each pose coarse.
#[test]
fn a_pose_with_coarse_pictures_of_its_own_still_reuses_light() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    view.take(&picture(2, camera(0.1), BLOCK, 1.));
    let mut noisy = picture(2, camera(0.1), 1, 1.);
    let mut dots = noisy.light.to_vec();
    for (i, pixel) in dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let noise = f16::from_f32(if i % 2 == 0 { 0.5 } else { 1.5 });
        pixel[..3].iter_mut().for_each(|c| *c *= noise);
    }
    noisy.light = Arc::new(dots);
    noisy.worth = worth(1, false, false);
    view.take(&noisy);
    assert!(share_off(&view.view(0.1), &truth(0.1, 1.), 12) < 0.1);
}

/// The renderer's own picture, not a trace of what was there before.
#[test]
fn a_finished_picture_holds_no_old_light() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    view.take(&picture(2, camera(0.1), BLOCK, 1.));
    let mut still = picture(3, camera(0.1), 1, 0.9);
    still.worth = worth(1, false, false);
    assert!(!still.stands_alone());
    view.take(&still);
    let mixed = view.view(0.1);
    still.worth = worth(1, false, true);
    assert!(still.stands_alone());
    view.take(&still);
    let finished = view.view(0.1);
    assert_eq!(share_off(&finished, &truth(0.1, 0.9), 1), 0.);
    assert_ne!(mixed, finished);
}

/// An edit, a material or a light: the next picture starts clean.
#[test]
fn a_new_epoch_forgets_old_light() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    view.take(&picture(2, camera(0.1), BLOCK, 1.));
    let mut edited = picture(3, camera(0.1), BLOCK, 0.3);
    edited.epoch = 2;
    view.take(&edited);
    let shown = view.view(0.1);
    let mut fresh = view_or_return!();
    fresh.take(&edited);
    assert_eq!(shown, fresh.view(0.1));
    let mut still = picture(4, camera(0.1), 1, 0.6);
    still.epoch = 3;
    still.worth = worth(1, false, false);
    view.take(&still);
    assert_eq!(share_off(&view.view(0.1), &truth(0.1, 0.6), 1), 0.);
}

/// Light that depends on the angle (a reflection) follows the fresh
/// pictures, though the clean one says otherwise.
#[test]
fn fresh_light_wins_where_it_changed() {
    let mut view = view_or_return!();
    view.take(&picture(1, camera(0.), 1, 1.));
    for pose in 2..32 {
        view.take(&picture(pose, camera(0.1), BLOCK, 0.4));
    }
    let (shown, wanted) = (view.view(0.1), truth(0.1, 0.4));
    let mean = |p: &[[u8; 4]]| p.iter().map(|p| f64::from(p[2])).sum::<f64>() / p.len() as f64;
    let (shown, wanted) = (mean(&shown), mean(&wanted));
    assert!((shown - wanted).abs() < 6., "{shown} for {wanted}");
}

#[test]
fn old_light_counts_less_the_more_samples_there_are() {
    assert!(worth(1, false, false) < worth(4, false, false));
    assert!(worth(4, false, false) < worth(4, true, false));
    assert_eq!(worth(1, false, true), worth(10_000, false, false));
}
