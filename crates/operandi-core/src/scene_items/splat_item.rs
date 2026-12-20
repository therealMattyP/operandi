//! Gaussian Splats items: a 3D Gaussian Splatting capture (`.ply`) drawn in
//! the viewport as real Gaussians (the app's `splat_gpu.rs`). The item holds
//! only the file name and how to show and clean it up; the splats are read
//! from the file (`splat_cloud.rs`) and never saved in the scene. Native
//! version 72.
//!
//! The controls follow Leonard Billeke's GSplatKit for Modo (MIT, his own
//! code, brought here by him): Size and Softness of the Gaussians, view-
//! dependent colour (SH band 1), grading, and display-only cleanup (Hide
//! Below Opacity, Hide Above Size, colour key, luma and saturation ranges,
//! floater removal, a box or sphere Crop Volume). Bake writes exactly the
//! shown splats to a new file, byte copies of the original records.
//!
//! Provisional (GS-Q1 in docs/SPECIFICATION_QUESTIONS.md): Modo has no
//! splat item, so channel names (GSplatKit's `gs*`), defaults and the panel
//! are Operandi's own; Cycles rendering comes later. Deformers and a proxy
//! mesh move the splats (splat_stack.rs, GS-Q2).
use crate::Result;
use crate::scene::{Scene, Transform};
use crate::splat_cloud::{LoadOptions, SplatCloud};
use crate::splat_filter::{CropShape, SplatFilters};
use crate::splat_stack::{ProxyDrive, SplatDrive};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The new item's name and the Add Item entry.
pub const SPLATS_NAME: &str = "Gaussian Splats";

/// Most splats read for display by default: about 220 MB on the graphics
/// card. Bake always reads every record.
pub const DEFAULT_MAX_POINTS: u32 = 2_000_000;

/// Neighbours averaged for the floater filter (GSplatKit's k).
pub const ISOLATION_NEIGHBOURS: usize = 6;

/// A Gaussian Splats item's settings. Every field has a default, so a
/// scene keeps opening when one is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SplatItem {
    /// The 3DGS `.ply`, as typed or picked; empty shows nothing.
    pub file: String,
    /// Read at most this many splats (every n-th record); 0 reads all.
    pub max_points: u32,
    /// Turn the file's COLMAP axes (Y down) into Y up.
    pub flip_axes: bool,
    /// Multiplies every splat's size.
    pub size: f64,
    /// How fast a splat fades toward its edge (GSplatKit's default 4).
    pub softness: f64,
    pub opacity: f64,
    /// View-dependent colour from the file's SH band 1.
    pub use_sh: bool,
    pub exposure: f64,
    pub gamma: f64,
    pub saturation: f64,
    /// Linear multiplier.
    pub tint: [f64; 3],
    /// Skip splats outside the view while sorting.
    pub frustum_cull: bool,
    /// Skip splats smaller than this on screen, in pixels; 0 is off.
    pub min_pixels: f64,
    /// Widen splats smaller than this on screen to it, fading them by the
    /// same area, which turns hard dots into a smooth surface; 0 is off.
    pub smooth_pixels: f64,

    // Cleanup (display only until baked).
    pub alpha_min: f64,
    /// 0 is off.
    pub scale_max: f64,
    pub key: bool,
    pub key_color: [f64; 3],
    pub key_tolerance: f64,
    /// Keep only the keyed colour instead of hiding it.
    pub key_keep_only: bool,
    pub luma_min: f64,
    pub luma_max: f64,
    pub sat_min: f64,
    pub sat_max: f64,
    /// Hide splats whose mean distance to their nearest neighbours is
    /// above this (floaters); 0 is off.
    pub outlier_max: f64,
    pub crop: bool,
    pub crop_sphere: bool,
    pub crop_min: [f64; 3],
    pub crop_max: [f64; 3],
    pub crop_invert: bool,

    /// The proxy mesh item the splats follow (Skin, Wrap or any stack on
    /// it), 0 for none (splat_stack.rs).
    pub proxy: u64,

    /// The splats' box when the file was last read, in the item's own
    /// space (`[min, max]`), so the item frames before (or without) it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[DVec3; 2]>,
}

impl Default for SplatItem {
    fn default() -> Self {
        let f = SplatFilters::default();
        Self {
            file: String::new(),
            max_points: DEFAULT_MAX_POINTS,
            flip_axes: true,
            size: 1.0,
            softness: 4.0,
            opacity: 1.0,
            use_sh: true,
            exposure: 1.0,
            gamma: 1.0,
            saturation: 1.0,
            tint: [1.0; 3],
            frustum_cull: true,
            min_pixels: 0.0,
            smooth_pixels: 2.0,
            alpha_min: f.alpha_min.into(),
            scale_max: f.scale_max.into(),
            key: false,
            key_color: f.key_colour.as_dvec3().to_array(),
            key_tolerance: f.key_tolerance.into(),
            key_keep_only: false,
            luma_min: 0.0,
            luma_max: 1.0,
            sat_min: 0.0,
            sat_max: 1.0,
            outlier_max: 0.0,
            crop: false,
            crop_sphere: false,
            crop_min: [-1.0; 3],
            crop_max: [1.0; 3],
            crop_invert: false,
            proxy: 0,
            bounds: None,
        }
    }
}

/// What reading the file depends on: a change here reads it again, any
/// other change only redraws.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SplatSource {
    pub file: String,
    pub max_points: u32,
    pub flip_axes: bool,
    pub size_bits: u32,
}

impl SplatSource {
    pub fn options(&self) -> LoadOptions {
        LoadOptions {
            max_points: self.max_points,
            flip_axes: self.flip_axes,
            size_scale: f32::from_bits(self.size_bits),
        }
    }
}

impl SplatItem {
    pub fn validate(&self) -> Result<()> {
        let finite = [
            self.size,
            self.softness,
            self.opacity,
            self.exposure,
            self.gamma,
            self.saturation,
            self.min_pixels,
            self.smooth_pixels,
            self.alpha_min,
            self.scale_max,
            self.key_tolerance,
            self.luma_min,
            self.luma_max,
            self.sat_min,
            self.sat_max,
            self.outlier_max,
        ]
        .iter()
        .chain(&self.tint)
        .chain(&self.key_color)
        .chain(&self.crop_min)
        .chain(&self.crop_max)
        .all(|v| v.is_finite());
        if !finite {
            return Err("Gaussian Splats values must be finite".into());
        }
        if self.size <= 0.0 || self.size > 1e3 {
            return Err("Size must be above 0".into());
        }
        if !(0.0..=100.0).contains(&self.softness) {
            return Err("Softness must be between 0 and 100".into());
        }
        if !(0.01..=10.0).contains(&self.gamma) {
            return Err("Gamma must be between 0.01 and 10".into());
        }
        if [
            self.opacity,
            self.exposure,
            self.saturation,
            self.min_pixels,
            self.smooth_pixels,
            self.scale_max,
            self.key_tolerance,
            self.outlier_max,
        ]
        .iter()
        .chain(&self.tint)
        .any(|v| *v < 0.0)
        {
            return Err("Gaussian Splats values can't be negative".into());
        }
        if self
            .crop_min
            .iter()
            .zip(&self.crop_max)
            .any(|(lo, hi)| lo > hi)
        {
            return Err("Crop Min must not be above Crop Max".into());
        }
        if let Some([lo, hi]) = self.bounds
            && (!lo.is_finite() || !hi.is_finite() || lo.cmpgt(hi).any())
        {
            return Err("Gaussian Splats bounds must be finite, with min ≤ max".into());
        }
        if self.file.len() > 4096 {
            return Err("The splat file's name is too long".into());
        }
        Ok(())
    }

    pub fn source_key(&self) -> SplatSource {
        SplatSource {
            file: self.file.trim().to_owned(),
            max_points: self.max_points,
            flip_axes: self.flip_axes,
            size_bits: (self.size as f32).to_bits(),
        }
    }

    /// The cleanup settings as a filter.
    pub fn filters(&self) -> SplatFilters {
        let v = |a: [f64; 3]| DVec3::from_array(a).as_vec3();
        SplatFilters {
            alpha_min: self.alpha_min as f32,
            scale_max: self.scale_max as f32,
            key_on: self.key,
            key_colour: v(self.key_color),
            key_tolerance: self.key_tolerance as f32,
            key_invert: self.key_keep_only,
            luma_min: self.luma_min as f32,
            luma_max: self.luma_max as f32,
            saturation_min: self.sat_min as f32,
            saturation_max: self.sat_max as f32,
            isolation_max: self.outlier_max as f32,
            crop_on: self.crop,
            crop_shape: if self.crop_sphere {
                CropShape::Sphere
            } else {
                CropShape::Box
            },
            crop_min: v(self.crop_min),
            crop_max: v(self.crop_max),
            crop_invert: self.crop_invert,
        }
    }

    /// Settings with every cleanup filter off (after a bake, the new file
    /// holds only what was shown).
    pub fn without_cleanup(&self) -> Self {
        let d = Self::default();
        Self {
            alpha_min: d.alpha_min,
            scale_max: d.scale_max,
            key: false,
            luma_min: d.luma_min,
            luma_max: d.luma_max,
            sat_min: d.sat_min,
            sat_max: d.sat_max,
            outlier_max: d.outlier_max,
            crop: false,
            ..self.clone()
        }
    }
}

/// The box of `cloud`'s splat centres, in the item's space.
pub fn cloud_bounds(cloud: &SplatCloud) -> Option<[DVec3; 2]> {
    cloud
        .bounds()
        .map(|(lo, hi)| [lo.as_dvec3(), hi.as_dvec3()])
}

/// Reads `splats`' file for display (its `max_points`).
pub fn read(splats: &SplatItem) -> Result<SplatCloud> {
    let path = std::path::Path::new(splats.file.trim());
    if splats.file.trim().is_empty() {
        return Err("No splat file yet".into());
    }
    let bytes = operandi_files::read_whole(path, crate::MAX_IMPORT_BYTES)?;
    crate::splat_cloud::load(&bytes, splats.source_key().options())
}

/// Bake: every record of `splats`' file that its cleanup shows, as a new
/// 3DGS PLY (byte copies, every attribute kept). Reads the whole file,
/// whatever Max Points says. With a `drive` (its proxy and deformers),
/// the splats are written where they show: centre, rotation, scales and
/// SH band 1 change, everything else is copied. Returns the bytes and how
/// many were kept.
pub fn bake(splats: &SplatItem, drive: &SplatDrive) -> Result<(Vec<u8>, usize)> {
    bake_from(splats, &read_source(splats)?, drive)
}

/// `splats`' whole file, for [`bake_from`].
pub fn read_source(splats: &SplatItem) -> Result<Vec<u8>> {
    let path = std::path::Path::new(splats.file.trim());
    if splats.file.trim().is_empty() {
        return Err("No splat file to bake".into());
    }
    operandi_files::read_whole(path, crate::MAX_IMPORT_BYTES)
}

/// [`bake`] from the file's `bytes`, read once (a sequence bakes many
/// frames from one read).
pub fn bake_from(splats: &SplatItem, bytes: &[u8], drive: &SplatDrive) -> Result<(Vec<u8>, usize)> {
    let options = LoadOptions {
        max_points: 0,
        ..splats.source_key().options()
    };
    let cloud = crate::splat_cloud::load(bytes, options)?;
    let filters = splats.filters();
    let isolation = filters
        .needs_isolation()
        .then(|| crate::splat_filter::isolation(&cloud.splats, ISOLATION_NEIGHBOURS));
    let keep: Vec<u32> = filters
        .visible(&cloud.splats, isolation.as_deref())
        .into_iter()
        .map(|i| cloud.splats[i as usize].index)
        .collect();
    if keep.is_empty() {
        return Err("The cleanup hides every splat: nothing to bake".into());
    }
    if drive.is_empty() {
        let out = crate::splat_cloud::write_records(bytes, &keep)?;
        return Ok((out, keep.len()));
    }
    let (deformation, statuses) = drive
        .run(
            &cloud.splats,
            None,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .ok_or("Bake was stopped")?;
    if let Some(why) = statuses.iter().find_map(|s| match s {
        crate::mesh_stack::OpStatus::Failed(why) => Some(why),
        _ => None,
    }) {
        return Err(format!("A deformer failed, so Bake stopped: {why}"));
    }
    // The cloud read every record, in order.
    let flip = splats.flip_axes;
    let out = crate::splat_cloud::write_records_with(bytes, &keep, |i, header, record| {
        let i = i as usize;
        if let (Some(&p), Some(&j)) = (deformation.moved.get(i), deformation.jacobian.get(i)) {
            crate::splat_stack::patch_record(header, record, p, j, flip);
        }
    })?;
    Ok((out, keep.len()))
}

impl crate::ItemData {
    /// A Gaussian Splats item.
    pub fn is_splats(&self) -> bool {
        self.splats.is_some()
    }
    /// Whether the item can have a Mesh Stack: a mesh, or Gaussian Splats
    /// or a VDB Volume (whose stacks take deformers only, splat_stack.rs
    /// and volume_stack.rs).
    pub fn takes_mesh_stack(&self) -> bool {
        self.is_mesh() || self.deformers_only()
    }
    /// Whether the item's Mesh Stack takes deformers only: Gaussian Splats
    /// (GS-Q2) and VDB Volumes (VDB-Q2).
    pub fn deformers_only(&self) -> bool {
        self.is_splats() || self.is_volume()
    }
}

/// What moves Gaussian Splats `item`'s splats in `shown` (the evaluated
/// scene; `scene` is the document): its proxy's points, then its own
/// deformer steps. `current` evaluates linked stacks now (Bake); without
/// it, `Ok(None)` while a linked result is pending.
pub fn drive(
    scene: &Scene,
    shown: &Scene,
    runtime: &crate::mesh_stack::Runtime,
    item: u64,
    current: bool,
) -> Result<Option<SplatDrive>> {
    let it = scene
        .item(item)
        .filter(|i| i.is_splats())
        .ok_or("Select a Gaussian Splats item")?;
    let splats = it
        .splats
        .as_deref()
        .ok_or("Select a Gaussian Splats item")?;
    let (ops, inputs) = match &it.mesh_stack {
        Some(stack) => match runtime.op_inputs(scene, it, current) {
            Some(inputs) => (stack.ops.clone(), inputs),
            None => return Ok(None),
        },
        None => (Vec::new(), Vec::new()),
    };
    let proxy = if splats.proxy == 0 {
        None
    } else {
        Some(proxy_points(scene, shown, item, splats.proxy)?)
    };
    Ok(Some(SplatDrive { proxy, ops, inputs }))
}

/// Proxy `proxy`'s points in item `item`'s space (a Gaussian Splats item
/// or a VDB Volume, volume_stack.rs).
pub(crate) fn proxy_points(
    scene: &Scene,
    shown: &Scene,
    item: u64,
    proxy: u64,
) -> Result<ProxyDrive> {
    let missing = "The proxy mesh is gone: make a new one or clear Proxy";
    let rest_item = scene.item(proxy).filter(|i| i.is_mesh()).ok_or(missing)?;
    let shown_item = shown.item(proxy).filter(|i| i.is_mesh()).ok_or(missing)?;
    let into =
        |s: &Scene| -> Result<glam::DMat4> { Ok(s.world_to_local(item)? * s.world_matrix(proxy)?) };
    let (rest_m, shown_m) = (into(scene)?, into(shown)?);
    let rest: Vec<glam::Vec3> = rest_item
        .mesh
        .vertices
        .iter()
        .map(|p| rest_m.transform_point3(*p).as_vec3())
        .collect();
    let deformed: Vec<glam::Vec3> = shown_item
        .mesh
        .vertices
        .iter()
        .map(|p| shown_m.transform_point3(*p).as_vec3())
        .collect();
    if rest.is_empty() {
        return Err("The proxy mesh has no points".into());
    }
    if rest.len() != deformed.len() {
        return Err(
            "The proxy's stack adds or removes points; only deformers can drive splats".into(),
        );
    }
    Ok(ProxyDrive {
        item: proxy,
        rest,
        deformed,
    })
}

impl Scene {
    /// Add a Gaussian Splats item at the end of the item list, at the
    /// origin. The selection is left alone.
    pub fn add_splats(&mut self, splats: SplatItem) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        splats.validate()?;
        let name = self.free_name(SPLATS_NAME);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            transform: Transform::default(),
            transform_stack: None,
            mesh: crate::Mesh::default().into(),
            parent: None,
            source_id: None,
            source_display_name: None,
            subdivision: None,
            backdrop: None,
            camera: None,
            light: None,
            texture: None,
            locator: None,
            falloff: None,
            environment: None,
            common: Default::default(),
            elements: Default::default(),
            hides_children: false,
            mesh_stack: None,
            kit: None,
            volume: None,
            splats: Some(Box::new(splats)),
            instance_of: None,
            replicator: None,
            multires: None,
            usd_origin: None,
            reference: None,
            generator: None,
            push_apart: None,
        }));
        Ok(id)
    }

    /// A proxy for Gaussian Splats or VDB Volume `item`: a new mesh item
    /// of `points` (no polygons; in the item's space) under it, set as its
    /// Proxy. Returns the new item's id.
    pub fn add_splat_proxy(&mut self, item: u64, points: Vec<DVec3>) -> Result<u64> {
        let name = self
            .item(item)
            .filter(|i| i.deformers_only())
            .map(|i| format!("{} Proxy", i.name))
            .ok_or("Select a Gaussian Splats item or a VDB Volume")?;
        if points.is_empty() || points.iter().any(|p| !p.is_finite()) {
            return Err("The file isn't read yet: wait for it, then make the proxy".into());
        }
        self.new_mesh_named(Some(name))?;
        let proxy = self.items.last_mut().ok_or("The proxy couldn't be added")?;
        let id = proxy.id;
        proxy.parent = Some(item);
        proxy.mesh = crate::Mesh {
            vertices: points,
            ..Default::default()
        }
        .into();
        if let Some(target) = self.item_mut(item) {
            if let Some(s) = target.splats.as_mut() {
                s.proxy = id;
            }
            if let Some(v) = target.volume.as_mut() {
                v.proxy = id;
            }
        }
        Ok(id)
    }

    /// Replace the settings of Gaussian Splats `item` (one undo step
    /// through `Command::EditSplats`).
    pub fn set_splats(&mut self, item: u64, splats: SplatItem) -> Result<()> {
        splats.validate()?;
        let slot = self
            .item_mut(item)
            .and_then(|i| i.splats.as_mut())
            .ok_or("Select a Gaussian Splats item")?;
        if **slot == splats {
            return Err("The Gaussian Splats have these settings already".into());
        }
        **slot = splats;
        Ok(())
    }
}
