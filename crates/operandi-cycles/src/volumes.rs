//! Smoke and fire in renders (physics stage 7): VDB grids rendered with
//! Cycles' Principled Volume. A volume's grids come from an OpenVDB file,
//! read by OpenVDB inside the library, or from dense voxels in memory (a
//! simulated frame the runtime still holds).
//!
//! Needs a Cycles library built with OpenVDB and NanoVDB: this Cycles keeps
//! 3D images only as NanoVDB grids. A library without them renders the
//! scene without its volumes (`volumes_supported`).
use glam::DMat4;
use operandi_core::scene::Scene;
use operandi_core::volume::Volume;
use operandi_core::volume_bricks::{self, LoadOptions};
use operandi_core::volume_memory;
use operandi_core::volume_sequence::SequenceName;
use std::path::Path;
use std::sync::Arc;

/// The viewport's fire colour where Blackbody is 0 (volume_gpu.rs).
const FLAT_FLAME: [f32; 3] = [1.0, 0.45, 0.12];
/// The viewport's density calibration (VDBKit): extinction per voxel for
/// Density 1 and a density grid value of 1.
const DENSITY_PER_VOXEL: f64 = 4.0;

/// Where a volume's grids come from.
#[derive(Clone, Debug, PartialEq)]
pub enum VolumeGrids {
    /// An OpenVDB file and the grids' names in it (empty = no such grid).
    File {
        path: String,
        density: String,
        temperature: String,
        flame: String,
    },
    /// Dense voxels, x fastest, then y, then z: `dims` voxels of
    /// `voxel_size` from `origin` (voxel 0's near corner), in the volume's
    /// own space. An empty grid is no such grid.
    Dense {
        dims: [u32; 3],
        origin: [f32; 3],
        voxel_size: f32,
        density: Arc<Vec<f32>>,
        temperature: Arc<Vec<f32>>,
        flame: Arc<Vec<f32>>,
    },
}

/// How a volume looks: Cycles' Principled Volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeLook {
    /// Scattering colour, linear RGB.
    pub color: [f32; 3],
    /// Extinction per metre for a density grid value of 1.
    pub density: f32,
    pub absorption_color: [f32; 3],
    /// -1 (back) .. 1 (forward) scattering.
    pub anisotropy: f32,
    /// Glow from heat (Cycles' blackbody); 0 for none.
    pub blackbody_intensity: f32,
    pub blackbody_tint: [f32; 3],
    /// Kelvin added to the temperature grid (Operandi's smoke stores
    /// kelvin above the air's temperature).
    pub temperature_offset: f32,
    /// Glow per unit of the flame grid; 0 for none.
    pub flame_strength: f32,
    pub flame_color: [f32; 3],
    /// Glow from heat as the viewport draws a VDB Volume's fire: emission
    /// per metre `strength * k²`, k the temperature grid's place in
    /// `low..high` (0..1), coloured by a mix of `color` and the blackbody
    /// colour at 800 + 5700 k kelvin, by `blackbody`. Unused when the
    /// volume has a flame grid and a flame strength.
    pub fire: Fire,
    /// Ray-marching step in voxels; 0 lets Cycles choose.
    pub step_scale: f32,
    /// Samples the grids with cubic interpolation instead of linear. A
    /// thin flame sheet a voxel or two thick shows the voxels as stripes
    /// with linear sampling; cubic smooths them out.
    pub smooth: bool,
}

impl Default for VolumeLook {
    fn default() -> Self {
        Self {
            color: [0.5, 0.5, 0.5],
            density: 1.0,
            absorption_color: [0.0, 0.0, 0.0],
            anisotropy: 0.0,
            blackbody_intensity: 0.0,
            blackbody_tint: [1.0, 1.0, 1.0],
            temperature_offset: 293.15,
            flame_strength: 0.0,
            flame_color: [1.0, 0.4, 0.1],
            fire: Fire::default(),
            step_scale: 0.0,
            smooth: true,
        }
    }
}

/// The viewport's fire ([`VolumeLook::fire`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fire {
    /// Emission per metre at the hot end; 0 for none.
    pub strength: f32,
    pub low: f32,
    pub high: f32,
    pub color: [f32; 3],
    pub blackbody: f32,
    /// Flame Core: above 0 the colour turns `core_color` as the
    /// temperature grid goes from `core_range[0]` to `core_range[1]`
    /// (smoothstep); 0 for none.
    pub core: f32,
    pub core_color: [f32; 3],
    pub core_range: [f32; 2],
}

/// One volume ready for Cycles.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderVolume {
    pub grids: VolumeGrids,
    /// Voxels below this count as empty.
    pub cutoff: f32,
    /// Row-major 3x4 matrix from the volume's own space to the world.
    pub transform: [f32; 12],
    pub look: VolumeLook,
    /// The item's name (Cryptomatte Object id).
    pub name: String,
}

#[cfg(feature = "cycles")]
pub(crate) mod ffi {
    use super::{RenderVolume, VolumeGrids};
    use std::ffi::{CString, c_char, c_int};
    use std::ptr::null;

    /// `OcVolume` in operandi_cycles.h.
    #[repr(C)]
    pub(crate) struct OcVolume {
        file: *const c_char,
        density_grid: *const c_char,
        temperature_grid: *const c_char,
        flame_grid: *const c_char,
        dims: [u32; 3],
        origin: [f32; 3],
        voxel_size: f32,
        density: *const f32,
        temperature: *const f32,
        flame: *const f32,
        cutoff: f32,
        transform: [f32; 12],
        color: [f32; 3],
        density_scale: f32,
        absorption_color: [f32; 3],
        anisotropy: f32,
        blackbody_intensity: f32,
        blackbody_tint: [f32; 3],
        temperature_offset: f32,
        flame_strength: f32,
        flame_color: [f32; 3],
        fire_strength: f32,
        fire_low: f32,
        fire_high: f32,
        fire_color: [f32; 3],
        fire_blackbody: f32,
        fire_core_color: [f32; 3],
        fire_core: f32,
        fire_core_low: f32,
        fire_core_high: f32,
        step_scale: f32,
        smooth: c_int,
        name: *const c_char,
    }

    /// The C strings an [`OcVolume`] points at, kept alive for the call.
    #[derive(Default)]
    pub(crate) struct VolumeNames {
        strings: Vec<[Option<CString>; 5]>,
    }

    fn c(s: &str) -> Option<CString> {
        (!s.is_empty()).then(|| CString::new(s).ok()).flatten()
    }

    fn ptr(s: &Option<CString>) -> *const c_char {
        s.as_ref().map_or(null(), |c| c.as_ptr())
    }

    fn values(v: &[f32], len: usize) -> *const f32 {
        if v.len() == len && len > 0 {
            v.as_ptr()
        } else {
            null()
        }
    }

    impl VolumeNames {
        pub(crate) fn of(volumes: &[RenderVolume]) -> Self {
            let strings = volumes
                .iter()
                .map(|v| match &v.grids {
                    VolumeGrids::File {
                        path,
                        density,
                        temperature,
                        flame,
                    } => [c(path), c(density), c(temperature), c(flame), c(&v.name)],
                    VolumeGrids::Dense { .. } => [None, None, None, None, c(&v.name)],
                })
                .collect();
            Self { strings }
        }
    }

    /// The volumes as the C side reads them; they borrow `volumes` and
    /// `names` (made from the same volumes).
    pub(crate) fn oc_volumes(volumes: &[RenderVolume], names: &VolumeNames) -> Vec<OcVolume> {
        volumes
            .iter()
            .zip(&names.strings)
            .map(|(v, n)| {
                let (dims, origin, voxel_size, d, t, f) = match &v.grids {
                    VolumeGrids::File { .. } => ([0; 3], [0.0; 3], 0.0, null(), null(), null()),
                    VolumeGrids::Dense {
                        dims,
                        origin,
                        voxel_size,
                        density,
                        temperature,
                        flame,
                    } => {
                        let len = dims.iter().map(|&n| n as usize).product();
                        (
                            *dims,
                            *origin,
                            *voxel_size,
                            values(density, len),
                            values(temperature, len),
                            values(flame, len),
                        )
                    }
                };
                let l = &v.look;
                OcVolume {
                    file: ptr(&n[0]),
                    density_grid: ptr(&n[1]),
                    temperature_grid: ptr(&n[2]),
                    flame_grid: ptr(&n[3]),
                    dims,
                    origin,
                    voxel_size,
                    density: d,
                    temperature: t,
                    flame: f,
                    cutoff: v.cutoff,
                    transform: v.transform,
                    color: l.color,
                    density_scale: l.density,
                    absorption_color: l.absorption_color,
                    anisotropy: l.anisotropy,
                    blackbody_intensity: l.blackbody_intensity,
                    blackbody_tint: l.blackbody_tint,
                    temperature_offset: l.temperature_offset,
                    flame_strength: l.flame_strength,
                    flame_color: l.flame_color,
                    fire_strength: l.fire.strength,
                    fire_low: l.fire.low,
                    fire_high: l.fire.high,
                    fire_color: l.fire.color,
                    fire_blackbody: l.fire.blackbody,
                    fire_core_color: l.fire.core_color,
                    fire_core: l.fire.core,
                    fire_core_low: l.fire.core_range[0],
                    fire_core_high: l.fire.core_range[1],
                    step_scale: l.step_scale,
                    smooth: c_int::from(l.smooth),
                    name: ptr(&n[4]),
                }
            })
            .collect()
    }
}

/// Every shown VDB Volume of `scene` at its current frame, looking as the
/// viewport draws it: the same file (a simulation's current frame, a
/// sequence's frame), the same grids, placement, density and fire. A
/// volume whose file can't be read is left out and named in the second
/// list.
pub fn scene_volumes(scene: &Scene) -> (Vec<RenderVolume>, Vec<String>) {
    let frame = scene.time.current_frame();
    let mut out = Vec::new();
    let mut failed = Vec::new();
    for item in scene.items.iter().filter(|i| scene.shows(i)) {
        let Some(volume) = item.volume.as_deref() else {
            continue;
        };
        if volume.file.trim().is_empty() {
            continue;
        }
        let Ok(world) = scene.world_matrix(item.id) else {
            continue;
        };
        let simulated = scene
            .smoke_files
            .get(item.id)
            .is_some_and(|file| file == Path::new(&volume.file));
        let source = if simulated || !volume.plays_sequence() {
            volume.source_key()
        } else {
            let range = SequenceName::split(&volume.file).and_then(|n| n.scan());
            volume.source_key_at(frame, range)
        };
        match render_volume(volume, &source.file, &LoadOptions::of(&source), world) {
            Ok(v) => out.push(RenderVolume {
                name: item.name.clone(),
                ..v
            }),
            Err(e) => failed.push(format!("{}: {e}", item.name)),
        }
    }
    (out, failed)
}

/// One VDB Volume read from `file`, placed by `world` (its item's matrix).
fn render_volume(
    volume: &Volume,
    file: &str,
    options: &LoadOptions,
    world: DMat4,
) -> Result<RenderVolume, String> {
    // The viewport's read: the grid names it picks, the file's box, the
    // voxel size and the hot range fire is drawn in.
    let bricks = volume_bricks::load(Path::new(file), options)?;
    let voxel = bricks.voxel_size.max(1e-9);
    let temperature = bricks.temperature_grid.clone().unwrap_or_default();
    let grids = match volume_memory::voxels(Path::new(file)) {
        Some(dense) => {
            let grid = |name: &str| {
                Arc::new(
                    dense
                        .grids
                        .iter()
                        .find(|(n, _)| !name.is_empty() && n == name)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default(),
                )
            };
            VolumeGrids::Dense {
                dims: dense.dims,
                origin: dense.origin.as_vec3().to_array(),
                voxel_size: dense.voxel_size as f32,
                density: grid(&bricks.density_grid),
                temperature: grid(&temperature),
                flame: Arc::new(Vec::new()),
            }
        }
        None => VolumeGrids::File {
            path: file.to_string(),
            density: bricks.density_grid.clone(),
            temperature: temperature.clone(),
            flame: String::new(),
        },
    };
    let place = world * volume.placement(bricks.file_bounds);
    let [lo, hi] = bricks.temperature_range;
    let span = (hi - lo).max(1e-5);
    let fire = if temperature.is_empty() || volume.emission <= 0.0 {
        Fire::default()
    } else {
        Fire {
            strength: (volume.emission * volume.exposure * volume.opacity.clamp(0.0, 1.0) / voxel)
                as f32,
            low: lo + volume.temp_min as f32 * span,
            high: lo + volume.temp_max as f32 * span,
            color: FLAT_FLAME,
            blackbody: volume.blackbody.clamp(0.0, 1.0) as f32,
            core: volume.core.clamp(0.0, 1.0) as f32,
            core_color: volume.core_color.map(|c| c as f32),
            core_range: volume.core_range([lo, hi]),
        }
    };
    Ok(RenderVolume {
        grids,
        cutoff: options.cutoff,
        transform: crate::transform_rows(place),
        look: VolumeLook {
            color: volume.smoke_color.map(|c| c as f32),
            density: (volume.density * DENSITY_PER_VOXEL * volume.opacity.clamp(0.0, 1.0) / voxel)
                as f32,
            fire,
            ..VolumeLook::default()
        },
        name: String::new(),
    })
}
