//! VDB Volume items: smoke and fire from an OpenVDB file, drawn in the
//! viewport by ray marching (the app's `volume_gpu.rs`). The item holds
//! only the file name and how to show it; the voxels are read from the
//! file (`volume_bricks.rs`) and never saved in the scene. Native version
//! 69.
//!
//! The look follows Leonard Billeke's VDBKit for Modo (MIT, his own code,
//! brought here by him): density and temperature grids, self-shadowing
//! toward the view's light, blackbody emission for fire, and the controls
//! that matter most for real caches (Density Scale, Self Shadow, Ray
//! Steps, Emission, Temp Min / Max, Density Cutoff).
//!
//! Provisional (VDB-Q1 in docs/SPECIFICATION_QUESTIONS.md): channel names,
//! defaults and the panel are Operandi's own; rendering in Cycles and
//! sequences come later. Deformers and a proxy mesh bend the volume
//! without touching its voxels (volume_stack.rs, VDB-Q2).
use crate::Result;
use crate::scene::{Scene, Transform};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};

/// The new item's name and the Add Item entry.
pub const VOLUME_NAME: &str = "VDB Volume";

/// Which file axis feeds each of the item's X, Y and Z (exporters disagree
/// about which axis is up).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisOrder {
    #[default]
    Xyz,
    Xzy,
    Yxz,
    Yzx,
    Zxy,
    Zyx,
}

impl AxisOrder {
    pub const ALL: [AxisOrder; 6] = [
        AxisOrder::Xyz,
        AxisOrder::Xzy,
        AxisOrder::Yxz,
        AxisOrder::Yzx,
        AxisOrder::Zxy,
        AxisOrder::Zyx,
    ];
    pub const NAMES: &'static [&'static str] = &["XYZ", "XZY", "YXZ", "YZX", "ZXY", "ZYX"];
    /// For item axis k, the file axis it shows.
    pub fn source_axes(self) -> [usize; 3] {
        match self {
            AxisOrder::Xyz => [0, 1, 2],
            AxisOrder::Xzy => [0, 2, 1],
            AxisOrder::Yxz => [1, 0, 2],
            AxisOrder::Yzx => [1, 2, 0],
            AxisOrder::Zxy => [2, 0, 1],
            AxisOrder::Zyx => [2, 1, 0],
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&a| a == self).unwrap_or(0)
    }
}

/// A VDB Volume item's settings. Every field has a default, so a scene
/// keeps opening when one is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Volume {
    /// The .vdb file, as typed or picked; empty shows nothing.
    pub file: String,
    /// The density grid's name; empty picks `density` (or `smoke`, `d`,
    /// then the first float grid).
    pub density_grid: String,
    /// The temperature grid's name; empty picks `temperature` (or
    /// `flames`, `flame`, `heat`, `fire`, `temp`), if there is one.
    pub temperature_grid: String,
    /// Voxels below this density count as empty; their 8³ bricks are
    /// dropped. Higher uses less memory but loses thin wisps.
    pub cutoff: f64,
    /// Most graphics memory one volume may take, in MiB; a bigger volume
    /// is read at every 2nd (3rd...) voxel until it fits.
    pub max_memory: u32,
    /// Multiplies the file's own size (0.01 turns centimetres into metres).
    pub unit_scale: f64,
    /// Puts the volume's centre at the item's origin, so the item turns
    /// around the smoke.
    pub center: bool,
    pub axis_order: AxisOrder,
    /// Most samples along one ray: quality against speed.
    pub steps: u32,
    /// Sample spacing, in voxels.
    pub step_scale: f64,
    /// Density Scale: the first control for smoke too thin or too solid.
    pub density: f64,
    pub opacity: f64,
    /// Linear RGB.
    pub smoke_color: [f64; 3],
    /// Toward the light, in the item's own space (VDBKit's default: up,
    /// a little to the side and front).
    pub light_dir: [f64; 3],
    pub light_color: [f64; 3],
    /// Light that reaches every voxel, shadowed or not (0–1).
    pub ambient: f64,
    /// Use Scene Lights: the Advanced viewport lights the smoke with the
    /// scene's own lights and their mesh shadows, as renders do, instead
    /// of Light Direction and Light Color (those stay the fallback for a
    /// view without scene lights). Left out of the file when off.
    #[serde(skip_serializing_if = "is_false")]
    pub scene_lights: bool,
    /// Self Shadow strength; 0 turns the shadow rays off.
    pub shadow: f64,
    pub shadow_steps: u32,
    /// How far a shadow ray reaches, in voxels.
    pub shadow_reach: f64,
    /// Fire brightness; needs a temperature grid.
    pub emission: f64,
    /// Where in the file's hot range fire starts and peaks (0–1).
    pub temp_min: f64,
    pub temp_max: f64,
    /// 0 is a flat flame colour, 1 the blackbody ramp.
    pub blackbody: f64,
    /// Flame Core: the top share (0–1) of the file's whole hot range, not
    /// of Temp Min..Max, where the fire turns `core_color` instead of its
    /// blackbody or flat colour, from none at `1 - core` to all of it at
    /// the hottest. With a lowered Temp Max the body of a flame glows
    /// fully while only its hottest part turns the core colour. With a simulated
    /// fire's flame grid that is where fuel burns hardest: the blue base
    /// of a candle or the inner cone of a gas burner. 0 is off, and is
    /// left out of the file (scene feature `flame_core`).
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub core: f64,
    /// Linear RGB of the Flame Core; its brightness scales the glow there.
    #[serde(skip_serializing_if = "is_default_core_color")]
    pub core_color: [f64; 3],
    pub exposure: f64,
    /// Gamma on the volume's light (VDBKit `vdbGamma`); 1 leaves it as
    /// it is, higher lifts the dim parts.
    #[serde(skip_serializing_if = "is_one")]
    pub gamma: f64,
    /// Offsets each ray's start a little, which hides banding.
    pub jitter: bool,
    /// The file is one frame of a numbered cache (`smoke.0042.vdb`): the
    /// volume shows the frame at the scene's current frame plus
    /// `frame_offset` (volume_sequence.rs).
    #[serde(skip_serializing_if = "is_false")]
    pub sequence: bool,
    /// Added to the scene's frame to pick the cache's frame.
    #[serde(skip_serializing_if = "is_zero")]
    pub frame_offset: i64,
    /// Sequence frames kept read beside the shown one, so playing back
    /// and scrubbing don't read them again (VDBKit `vdbCacheFrames`).
    #[serde(skip_serializing_if = "is_default_cache")]
    pub cache_frames: u32,
    /// The box the volume filled when it was last read, in the item's own
    /// space (`[min, max]`), so the item frames and shows where it is
    /// before (or without) the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[DVec3; 2]>,
    /// The proxy mesh item the volume follows (Skin, Wrap or any stack on
    /// it), 0 for none (volume_stack.rs). Left out of the file when 0, so
    /// a scene without one still opens in a version 71 build.
    #[serde(skip_serializing_if = "is_no_item")]
    pub proxy: u64,
}

fn is_no_item(v: &u64) -> bool {
    *v == 0
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            file: String::new(),
            density_grid: String::new(),
            temperature_grid: String::new(),
            cutoff: 0.001,
            max_memory: 512,
            unit_scale: 1.0,
            center: false,
            axis_order: AxisOrder::Xyz,
            steps: 192,
            step_scale: 1.0,
            density: 1.0,
            opacity: 1.0,
            smoke_color: [0.62, 0.64, 0.68],
            light_dir: [0.4, 0.8, 0.3],
            light_color: [1.0, 0.95, 0.88],
            ambient: 0.25,
            scene_lights: false,
            shadow: 1.0,
            shadow_steps: 6,
            shadow_reach: 256.0,
            emission: 0.3,
            temp_min: 0.0,
            temp_max: 1.0,
            blackbody: 1.0,
            core: 0.0,
            core_color: DEFAULT_CORE_COLOR,
            exposure: 1.0,
            gamma: 1.0,
            jitter: true,
            sequence: false,
            frame_offset: 0,
            cache_frames: DEFAULT_CACHE_FRAMES,
            bounds: None,
            proxy: 0,
        }
    }
}

/// Whether `scene` has a volume lit by the scene's lights, which an older
/// build would refuse (`scene-features/volume_scene_lights.feature`).
pub(crate) fn has_scene_lit_volumes(scene: &Scene) -> bool {
    (scene.items.iter()).any(|i| i.volume.as_deref().is_some_and(|v| v.scene_lights))
}

/// A dim blue: a candle's base or a gas flame's cone glows far less than
/// the yellow body of the flame above it.
pub const DEFAULT_CORE_COLOR: [f64; 3] = [0.1, 0.2, 0.8];

/// Whether a scene has a VDB Volume (or a Smoke Domain's look) with a
/// Flame Core (`scene-features/flame_core.feature`).
pub(crate) fn has_flame_core(scene: &Scene) -> bool {
    (scene.items.iter()).any(|i| {
        i.volume
            .as_deref()
            .is_some_and(|v| v.core != 0.0 || v.core_color != DEFAULT_CORE_COLOR)
    })
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}
fn is_default_core_color(c: &[f64; 3]) -> bool {
    *c == DEFAULT_CORE_COLOR
}

/// Sequence frames kept read by default, and the most allowed.
pub const DEFAULT_CACHE_FRAMES: u32 = 16;
pub const MAX_CACHE_FRAMES: u32 = 512;

fn is_one(v: &f64) -> bool {
    *v == 1.0
}
fn is_false(b: &bool) -> bool {
    !*b
}
fn is_zero(v: &i64) -> bool {
    *v == 0
}
fn is_default_cache(v: &u32) -> bool {
    *v == DEFAULT_CACHE_FRAMES
}

/// Largest Ray Steps and Shadow Steps (the shader's loop bounds).
pub const MAX_STEPS: u32 = 1024;
pub const MAX_SHADOW_STEPS: u32 = 32;

impl Volume {
    pub fn validate(&self) -> Result<()> {
        let finite = [
            self.cutoff,
            self.unit_scale,
            self.step_scale,
            self.density,
            self.opacity,
            self.ambient,
            self.shadow,
            self.shadow_reach,
            self.emission,
            self.temp_min,
            self.temp_max,
            self.blackbody,
            self.core,
            self.exposure,
            self.gamma,
        ]
        .iter()
        .chain(&self.smoke_color)
        .chain(&self.core_color)
        .chain(&self.light_color)
        .chain(&self.light_dir)
        .all(|v| v.is_finite());
        if !finite {
            return Err("A VDB Volume's values must be finite".into());
        }
        if self.unit_scale <= 0.0 || self.unit_scale > 1e6 {
            return Err("Unit Scale must be above 0".into());
        }
        if !(0.05..=100.0).contains(&self.step_scale) {
            return Err("Step Scale must be between 0.05 and 100 voxels".into());
        }
        if !(8..=MAX_STEPS).contains(&self.steps) {
            return Err(format!("Ray Steps must be between 8 and {MAX_STEPS}"));
        }
        if self.shadow_steps > MAX_SHADOW_STEPS {
            return Err(format!("Shadow Steps must be at most {MAX_SHADOW_STEPS}"));
        }
        if !(0.0..=1.0).contains(&self.core) {
            return Err("Flame Core must be between 0 % and 100 %".into());
        }
        if self.core_color.iter().any(|c| *c < 0.0) {
            return Err("Core Color can't be negative".into());
        }
        if !(0.1..=10.0).contains(&self.gamma) {
            return Err("Gamma must be between 0.1 and 10".into());
        }
        if self.cache_frames > MAX_CACHE_FRAMES {
            return Err(format!("Cache Frames must be at most {MAX_CACHE_FRAMES}"));
        }
        if self.frame_offset.abs() > 1_000_000 {
            return Err("Frame Offset is out of range".into());
        }
        if self.max_memory < 16 || self.max_memory > 65536 {
            return Err("Max Memory must be between 16 and 65536 MiB".into());
        }
        if self.cutoff < 0.0
            || self.density < 0.0
            || self.shadow < 0.0
            || self.shadow_reach < 0.0
            || self.emission < 0.0
            || self.exposure < 0.0
        {
            return Err(
                "A VDB Volume's density, shadow, emission and exposure can't be negative".into(),
            );
        }
        if let Some([lo, hi]) = self.bounds
            && (!lo.is_finite()
                || !hi.is_finite()
                || lo.cmpgt(hi).any()
                || lo.abs().max_element() > 1e9
                || hi.abs().max_element() > 1e9)
        {
            return Err("A VDB Volume's bounds must be finite, with min ≤ max".into());
        }
        if self.file.len() > 4096
            || self.density_grid.len() > 256
            || self.temperature_grid.len() > 256
        {
            return Err("A VDB Volume's file or grid name is too long".into());
        }
        Ok(())
    }

    /// The temperature values the Flame Core fades in between, in a file
    /// whose hot range is `range` (`[low, high]`).
    pub fn core_range(&self, [lo, hi]: [f32; 2]) -> [f32; 2] {
        let span = (hi - lo).max(1e-5);
        let core = self.core.clamp(0.0, 1.0) as f32;
        [hi - core * span, hi.max(lo + 1e-5)]
    }

    /// The file's world space into the item's own space: the axis order,
    /// then Unit Scale, after moving the centre of `file_bounds` (the
    /// volume's box in the file's space) to the origin when Center is on.
    pub fn placement(&self, file_bounds: [DVec3; 2]) -> DMat4 {
        let centre = if self.center {
            (file_bounds[0] + file_bounds[1]) * 0.5
        } else {
            DVec3::ZERO
        };
        let axes = self.axis_order.source_axes();
        let mut cols = [DVec3::ZERO; 3];
        for (k, &src) in axes.iter().enumerate() {
            // Item axis k reads file axis src: column src has a 1 in row k.
            cols[src][k] = 1.0;
        }
        let swap = DMat4::from_cols(
            cols[0].extend(0.0),
            cols[1].extend(0.0),
            cols[2].extend(0.0),
            glam::DVec4::W,
        );
        DMat4::from_scale(DVec3::splat(self.unit_scale)) * swap * DMat4::from_translation(-centre)
    }

    /// The bricks' texel space (texel i's centre at i + 0.5, the box from
    /// 0 to [`Bricks::texel_dims`](crate::volume_bricks::Bricks::texel_dims))
    /// into the item's own space: what the viewport ray marches in, and
    /// what the deformers' lattice is laid out in (volume_stack.rs).
    pub fn box_to_item(&self, bricks: &crate::volume_bricks::Bricks) -> DMat4 {
        let stride = f64::from(bricks.stride);
        let texel_to_index = DMat4::from_translation(bricks.origin.as_dvec3())
            * DMat4::from_scale(DVec3::splat(stride))
            * DMat4::from_translation(DVec3::splat(-0.5));
        self.placement(bricks.file_bounds) * bricks.index_to_world * texel_to_index
    }

    /// `file_bounds` placed in the item's space (the box of its corners).
    pub fn placed_bounds(&self, file_bounds: [DVec3; 2]) -> [DVec3; 2] {
        let m = self.placement(file_bounds);
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for i in 0..8 {
            let p = DVec3::new(
                if i & 1 == 0 {
                    file_bounds[0].x
                } else {
                    file_bounds[1].x
                },
                if i & 2 == 0 {
                    file_bounds[0].y
                } else {
                    file_bounds[1].y
                },
                if i & 4 == 0 {
                    file_bounds[0].z
                } else {
                    file_bounds[1].z
                },
            );
            let q = m.transform_point3(p);
            lo = lo.min(q);
            hi = hi.max(q);
        }
        [lo, hi]
    }

    /// What reading the file depends on: a change here reads it again,
    /// any other change only redraws.
    pub fn source_key(&self) -> VolumeSource {
        VolumeSource {
            file: self.file.clone(),
            density_grid: self.density_grid.clone(),
            temperature_grid: self.temperature_grid.clone(),
            cutoff_bits: (self.cutoff as f32).to_bits(),
            max_memory: self.max_memory,
        }
    }
}

/// The settings a volume's voxels are read with (`Volume::source_key`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VolumeSource {
    pub file: String,
    pub density_grid: String,
    pub temperature_grid: String,
    pub cutoff_bits: u32,
    pub max_memory: u32,
}

impl VolumeSource {
    pub fn cutoff(&self) -> f32 {
        f32::from_bits(self.cutoff_bits)
    }
}

impl crate::ItemData {
    /// A VDB Volume item.
    pub fn is_volume(&self) -> bool {
        self.volume.is_some()
    }
}

impl Scene {
    /// Add a VDB Volume at the end of the item list, at the origin, with
    /// no file yet. The selection is left alone.
    pub fn add_volume(&mut self, volume: Volume) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        volume.validate()?;
        let name = self.free_name(VOLUME_NAME);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            transform: Transform::default(),
            mesh: crate::Mesh::default().into(),
            volume: Some(Box::new(volume)),
            ..Default::default()
        }));
        Ok(id)
    }

    /// Replace the settings of VDB Volume `item` (one undo step through
    /// `Command::EditVolume`).
    pub fn set_volume(&mut self, item: u64, volume: Volume) -> Result<()> {
        volume.validate()?;
        let slot = self
            .item_mut(item)
            .and_then(|i| i.volume.as_mut())
            .ok_or("Select a VDB Volume")?;
        if **slot == volume {
            return Err("The VDB Volume has these settings already".into());
        }
        **slot = volume;
        Ok(())
    }
}

/// The box `volume`'s file fills in the file's world space, from the
/// density grid's header; `None` when there is no file or it can't be
/// read (the viewport says why).
pub fn file_space_bounds(volume: &Volume) -> Option<[DVec3; 2]> {
    if volume.file.trim().is_empty() {
        return None;
    }
    crate::volume_bricks::file_bounds(
        std::path::Path::new(volume.file.trim()),
        &volume.density_grid,
    )
    .ok()
}
