//! A live picture can be smaller than the item mask drawn over it.
use super::ViewportGpu;
use crate::storm_gpu::{Renderer, ViewportPicture};
use egui_wgpu::wgpu;

// A tilted plane, a nearer strip, sky and a farther strip. Screen depth
// is affine on the plane, including under perspective projection.
fn plane(x: f32, y: f32) -> f32 {
    0.3 + 0.04 * x + 0.03 * y
}

fn picture(perspective: bool) -> ViewportPicture {
    let depth = (0..4).flat_map(|y| {
        (0..8).flat_map(move |x| {
            let d = match x {
                5 => 0.1,
                6 => return f32::MAX.to_le_bytes(),
                7 => 0.9,
                _ => plane(x as f32 + 0.5, y as f32 + 0.5),
            };
            let z = if perspective { 1.0 / (1.0 - d) } else { d };
            z.to_le_bytes()
        })
    });
    ViewportPicture {
        key: 1,
        width: 8,
        height: 4,
        rgba: vec![255; 8 * 4 * 4].into(),
        depth: Some(depth.collect::<Vec<u8>>().into()),
        perspective,
        near_or_range: 1.,
        pixel_size: 1,
        hide_overlays: false,
        own_sky: false,
        light: None,
    }
}

fn draw_depth(gpu: &ViewportGpu, frame: &ViewportPicture, width: u32) -> Vec<f32> {
    let device = &gpu.state.device;
    let queue = &gpu.state.queue;
    let mut renderer = Renderer::new(device, 1);
    let prepared = renderer.prepare(device, queue, 0, frame);
    let target = |format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height: width / 2,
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
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &colour.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.create_view(&Default::default()),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        renderer.draw(&mut pass, &prepared);
    }
    queue.submit([encoder.finish()]);
    // Both formats have four bytes per pixel. Read back the actual depth attachment.
    gpu.read_view_color(&depth)
        .unwrap()
        .1
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect()
}

#[test]
fn enlarged_live_depth_follows_the_plane_and_keeps_thin_occluders() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let gpu = ViewportGpu::new(state);
    for perspective in [false, true] {
        let frame = picture(perspective);
        // An odd width tests fractional enlargement without a pixel centre on the strip boundary.
        for width in [8, 11, 16] {
            let dx = frame.width as f32 / width as f32;
            let dy = frame.height as f32 / (width / 2) as f32;
            let depth = draw_depth(&gpu, &frame, width);
            for (i, &actual) in depth.iter().enumerate() {
                let x = (i as u32 % width) as f32 * dx + dx / 2.;
                let y = (i as u32 / width) as f32 * dy + dy / 2.;
                let expected = match x as u32 {
                    5 => 0.1,
                    6 => 1.,
                    7 => 0.9,
                    // Only the interior has neighbours on both sides.
                    1..=3 if (1.0..3.0).contains(&y) => plane(x, y),
                    _ => continue,
                };
                assert!(
                    (actual - expected).abs() < 1e-5,
                    "perspective={perspective}, width={width}, ({x}, {y}): {actual} vs {expected}"
                );
            }
        }
    }
}
