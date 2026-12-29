//! Fire probe (physics stage 7): simulates a small flame with Operandi's
//! smoke solver and renders frames of it with Cycles, smoke and fire as
//! volumes. A cloud check of the whole path, not a test.
//!
//!   cargo run --release -p operandi-cycles --features cycles --example fire_probe -- OUT_DIR
//!
//! Env: FIRE_VOXEL (m, default 0.01), FIRE_FRAMES (default 48), FIRE_SIZE
//! (picture height, default 360), FIRE_SAMPLES (default 64), FIRE_MODE
//! (`ramp`, the viewport's fire, or `blackbody`, physical; default ramp),
//! FIRE_GPU (1: the graphics card; default 0).
use glam::DVec3;
use operandi_cycles::volumes::{Fire, RenderVolume, VolumeGrids, VolumeLook};
use operandi_cycles::{RenderMesh, Settings, View, render, scene_meshes};
use operandi_physics::*;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn setup(voxel: f32, frames: i32) -> SimSetup {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.04 },
        Pose::at([0.0, 0.06, 0.0]),
    );
    source.density = 0.3;
    source.temperature = 350.0;
    source.fuel = 8.0;
    source.velocity = [0.0, 0.3, 0.0];
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.25, 0.0, -0.25], [0.25, 0.9, 0.25], voxel);
    desc.sources.push(source);
    desc.fire = Some(FireSettings {
        ignition_temperature: 150.0,
        burn_rate: 6.0,
        heat: 500.0,
        smoke: 0.3,
        ..FireSettings::default()
    });
    desc.vorticity = 0.6;
    desc.heat_lift = 0.02;
    desc.temperature_dissipation = 1.5;
    desc.density_dissipation = 0.3;
    desc.closed_walls = [false, false, true, false, false, false];
    // Through serde, so the probe builds whatever optional solver fields
    // this version has: the rest keep their defaults.
    serde_json::from_value(serde_json::json!({
        "settings": {
            "frame_start": 1,
            "frame_end": frames,
            "frame_rate": { "num": 24, "den": 1 },
            "substeps": 2,
            "iterations": 8,
            "gravity": [0.0, -9.81, 0.0],
            "seed": 7,
            "checkpoint_interval": 1000,
        },
        "bodies": [],
        "colliders": [],
        "smokes": [desc],
    }))
    .unwrap()
}

/// The `p`-th percentile of the temperatures where something burns.
fn hot_percentile(f: &SmokeFrame, p: f32) -> f32 {
    let mut t: Vec<f32> = f
        .temperature
        .iter()
        .zip(&f.flame)
        .filter(|(_, fl)| **fl > 1e-3)
        .map(|(t, _)| *t)
        .collect();
    if t.is_empty() {
        return 0.0;
    }
    t.sort_by(f32::total_cmp);
    t[((t.len() - 1) as f32 * p) as usize]
}

fn volume(f: &SmokeFrame, mode: &str) -> RenderVolume {
    let near = [0, 1, 2].map(|a| f.origin[a] + f.active_min[a] as f32 * f.voxel_size);
    let (lo, hi) = (hot_percentile(f, 0.3), hot_percentile(f, 0.97));
    let look = if mode == "blackbody" {
        VolumeLook {
            color: [0.35, 0.35, 0.35],
            density: 60.0,
            blackbody_intensity: 1.0,
            ..VolumeLook::default()
        }
    } else {
        VolumeLook {
            color: [0.35, 0.35, 0.35],
            density: 60.0,
            fire: Fire {
                strength: 60.0,
                low: lo,
                high: hi,
                color: [1.0, 0.45, 0.12],
                blackbody: 1.0,
                ..Default::default()
            },
            ..VolumeLook::default()
        }
    };
    eprintln!("hot range {lo:.0} .. {hi:.0} K above ambient");
    RenderVolume {
        grids: VolumeGrids::Dense {
            dims: f.active_dims(),
            origin: near,
            voxel_size: f.voxel_size,
            density: Arc::new(f.density.clone()),
            temperature: Arc::new(f.temperature.clone()),
            flame: Arc::new(Vec::new()),
        },
        cutoff: 1e-4,
        transform: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        look,
        name: "Fire".into(),
    }
}

fn floor() -> Vec<RenderMesh> {
    let mut scene = operandi_core::scene::Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = operandi_core::mesh::Mesh::box_mesh(DVec3::ZERO, DVec3::new(4.0, 0.02, 4.0), 1)
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(0.0, -0.01, 0.0);
    scene_meshes(&scene).unwrap()
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("OUT_DIR"));
    std::fs::create_dir_all(&out).unwrap();
    let voxel = env("FIRE_VOXEL", 0.01f32);
    let frames = env("FIRE_FRAMES", 48i32);
    let size = env("FIRE_SIZE", 360u32);
    let samples = env("FIRE_SAMPLES", 64u32);
    let mode: String = env("FIRE_MODE", "ramp".to_string());
    let t = std::time::Instant::now();
    let mut sim = Simulation::new(setup(voxel, frames)).unwrap();
    sim.advance_to(frames, &AtomicBool::new(false), |_| {})
        .unwrap();
    eprintln!("simulated {frames} frames in {:.1?}", t.elapsed());
    let meshes = floor();
    let eye = DVec3::new(0.0, 0.35, 1.6);
    let target = DVec3::new(0.0, 0.3, 0.0);
    let forward = (target - eye).normalize();
    let right = forward.cross(DVec3::Y).normalize();
    let up = right.cross(forward);
    for frame in (frames / 4..=frames).step_by((frames / 4).max(1) as usize) {
        let f = sim.frame(frame).unwrap().state.smokes[0].clone();
        let mut s = Settings::studio(
            size * 3 / 4,
            size,
            View::perspective(eye, right, up, forward, 0.3),
        );
        s.samples = samples;
        s.gpu = env("FIRE_GPU", 0u8) != 0;
        s.denoise = false;
        // A dark room: the fire is the brightest thing in it.
        s.sun_strength = env("FIRE_SUN", 0.15f32);
        s.world.clear();
        s.volumes = vec![volume(&f, &mode)];
        let t = std::time::Instant::now();
        let image = render(&meshes, &s).unwrap();
        eprintln!(
            "frame {frame}: rendered on {} in {:.1?}",
            image.device,
            t.elapsed()
        );
        let path = out.join(format!("fire-{mode}-{frame:03}.png"));
        let rgba: Vec<u8> = image
            .rgba
            .chunks(4)
            .flat_map(|p| {
                let srgb = |c: f32| {
                    let c = c.clamp(0.0, 1.0);
                    let v = if c <= 0.003_130_8 {
                        12.92 * c
                    } else {
                        1.055 * c.powf(1.0 / 2.4) - 0.055
                    };
                    (v * 255.0 + 0.5) as u8
                };
                [srgb(p[0]), srgb(p[1]), srgb(p[2]), 255]
            })
            .collect();
        image::save_buffer(
            &path,
            &rgba,
            image.width,
            image.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
