//! The Ocean mesh op: moves every point of a mesh (a finely divided plane,
//! say) as a wind-driven sea would at the scene's time, and writes the
//! foam on it as a weight map. A Water force (physics_water.rs) that names
//! the item lets bodies float on the same sea.
//!
//! The sea is `operandi-physics`' ocean (Tessendorf's FFT waves from a
//! JONSWAP, TMA or Pierson-Moskowitz spectrum), evaluated in world X and Z
//! so moving the item doesn't drag the waves along and floating bodies
//! read the sea the viewport shows. Lasting foam is stepped from a few
//! half-lives before the shown time (`OceanFoamFrame`), so any frame can
//! be shown on its own and gives the same foam.
//!
//! Every name, default and range here is Operandi's own and
//! *provisional*; there is no reference spec.
use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec3};
use operandi_physics::ocean::{Ocean, OceanDesc, OceanFoam, OceanFoamFrame, OceanId, SpectrumKind};
use serde::{Deserialize, Serialize};

use crate::physics::physics_shown::WakeGrid;
use serde_json::Value;

use crate::mesh_stack_builtin::choice;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Item, Mesh, Result, Scene};

/// The op's saved id.
pub const OCEAN_OP_ID: &str = "physics.ocean";
/// Grid sizes the Resolution choice offers, per side.
const RESOLUTIONS: [u32; 6] = [32, 64, 128, 256, 512, 1024];
/// Lasting foam is stepped this many times a second...
const FOAM_STEPS_PER_SECOND: f64 = 12.0;
/// ...from this many half-lives back (older foam has faded to 3 %).
const FOAM_HALF_LIVES: f64 = 5.0;
/// Oceans whose waves are drawn, kept for the next run.
const KEPT_OCEANS: usize = 4;

/// The Ocean op's values (camelCase in files).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct OceanOp {
    /// m: the largest tile's side.
    pub size: f64,
    /// An index into [`RESOLUTIONS`].
    pub resolution: u32,
    pub cascades: u32,
    /// 0 Pierson-Moskowitz, 1 JONSWAP, 2 TMA.
    pub spectrum: u32,
    pub wind_speed: f64,
    pub wind_direction: f64,
    /// m of open water the wind has blown over (JONSWAP, TMA).
    pub fetch: f64,
    /// JONSWAP's peak enhancement (gamma).
    pub peak: f64,
    pub swell: f64,
    pub against_wind: f64,
    pub chop: f64,
    pub height_scale: f64,
    pub min_wavelength: f64,
    /// m of water; 0 is deep water.
    pub depth: f64,
    /// Seconds; 0 never repeats.
    pub loop_seconds: f64,
    pub time_offset: f64,
    pub seed: u32,
    pub foam_threshold: f64,
    pub foam_softness: f64,
    /// Seconds; 0 shows only the foam the waves make now.
    pub foam_half_life: f64,
    pub foam_gain: f64,
    /// The weight map the foam goes in; empty writes none.
    pub foam_map: String,
}

impl Default for OceanOp {
    fn default() -> OceanOp {
        let d = OceanDesc::default();
        let f = OceanFoam::default();
        OceanOp {
            size: f64::from(d.size),
            resolution: 3,
            cascades: d.cascades,
            spectrum: 1,
            wind_speed: f64::from(d.wind_speed),
            wind_direction: 0.0,
            fetch: 100_000.0,
            peak: 3.3,
            swell: f64::from(d.swell),
            against_wind: f64::from(d.against_wind),
            chop: f64::from(d.chop),
            height_scale: 1.0,
            min_wavelength: f64::from(d.min_wavelength),
            depth: 0.0,
            loop_seconds: 0.0,
            time_offset: 0.0,
            seed: 0,
            foam_threshold: f64::from(f.threshold),
            foam_softness: f64::from(f.softness),
            foam_half_life: f64::from(f.half_life),
            foam_gain: f64::from(f.gain),
            foam_map: "foam".into(),
        }
    }
}

impl OceanOp {
    /// The physics ocean these values make, its calm sea at `level`.
    pub fn desc(&self, id: u64, level: f64) -> OceanDesc {
        let (fetch, peak) = (self.fetch as f32, self.peak as f32);
        OceanDesc {
            id: OceanId(id),
            level: level as f32,
            size: self.size as f32,
            resolution: RESOLUTIONS[(self.resolution as usize).min(RESOLUTIONS.len() - 1)],
            cascades: self.cascades,
            spectrum: match self.spectrum {
                0 => SpectrumKind::PiersonMoskowitz,
                2 => SpectrumKind::Tma { fetch, peak },
                _ => SpectrumKind::Jonswap { fetch, peak },
            },
            wind_speed: self.wind_speed as f32,
            wind_direction: self.wind_direction as f32,
            swell: self.swell as f32,
            against_wind: self.against_wind as f32,
            chop: self.chop as f32,
            height_scale: self.height_scale as f32,
            min_wavelength: self.min_wavelength as f32,
            depth: (self.depth > 0.0).then_some(self.depth as f32),
            loop_seconds: (self.loop_seconds > 0.0).then_some(self.loop_seconds as f32),
            time_offset: self.time_offset as f32,
            gravity: 9.81,
            seed: u64::from(self.seed),
            foam: OceanFoam {
                threshold: self.foam_threshold as f32,
                softness: self.foam_softness as f32,
                half_life: self.foam_half_life.max(0.0) as f32,
                gain: self.foam_gain as f32,
            },
        }
    }
}

impl TypedOp for OceanOp {
    fn validate(&self) -> Result<()> {
        if self.resolution as usize >= RESOLUTIONS.len() || self.spectrum > 2 {
            return Err("Ocean resolution or spectrum is out of range".into());
        }
        if self.fetch <= 0.0 || !self.fetch.is_finite() || self.peak < 1.0 {
            return Err("Ocean fetch must be above 0 and peak at least 1".into());
        }
        operandi_physics::ocean::Ocean::new(&self.desc(0, 0.0))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Its item's world placement (the waves are laid out in the world),
    /// then the wake of each Water force floating bodies on this item.
    fn scene_reads(_values: &Value, scene: &Scene, item: u64) -> Vec<f64> {
        let Ok(m) = scene.world_matrix(item) else {
            return Vec::new();
        };
        let mut out: Vec<f64> = m.to_cols_array().into();
        for force in scene.physics_forces() {
            let floats_here = force.physics_force().is_some_and(|f| f.water == Some(item));
            if let Some(w) = scene.water_wakes.get(force.id).filter(|_| floats_here) {
                w.to_reads(&mut out);
            }
        }
        out
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let world = match ctx.reads.get(..16).map(<[f64; 16]>::try_from) {
            Some(Ok(m)) => DMat4::from_cols_array(&m),
            _ => DMat4::IDENTITY,
        };
        let wakes = wakes_in(ctx.reads.get(16..).unwrap_or_default());
        if world.determinant() == 0.0 || !world.is_finite() {
            return Err("The Ocean needs an item whose transform isn't flattened".into());
        }
        let to_local = world.inverse();
        let ocean = drawn_ocean(&self.desc(0, 0.0))?;
        let seconds = ctx.time.seconds();
        let mut tile = ocean.tile_at(seconds as f32);
        if self.foam_half_life > 0.0 && !self.foam_map.trim().is_empty() {
            tile = tile.with_memory(Arc::new(lasting_foam(&ocean, seconds)));
        }
        let mut out = ctx.input.clone();
        let mut foam = std::collections::BTreeMap::new();
        for (i, v) in out.vertices.iter_mut().enumerate() {
            let p = world.transform_point3(*v);
            let at = tile.at_rest(p.x as f32, p.z as f32);
            let o = at.offset;
            let wake: f64 = wakes.iter().map(|w| w.height(p.x, p.z)).sum();
            let rise = f64::from(o[1]) + wake;
            let moved = p + DVec3::new(f64::from(o[0]), rise, f64::from(o[2]));
            *v = to_local.transform_point3(moved);
            let f = tile.foam_at_rest(p.x as f32, p.z as f32, at.jacobian);
            if f > 0.0 {
                foam.insert(i as u32, f64::from(f));
            }
        }
        let name = self.foam_map.trim();
        if !name.is_empty() {
            out.attributes.point_weights.insert(name.to_owned(), foam);
        }
        Ok(out)
    }
}

/// The wakes after the world matrix in an Ocean op's reads.
fn wakes_in(mut reads: &[f64]) -> Vec<WakeGrid> {
    let mut out = Vec::new();
    while let Some(w) = WakeGrid::from_reads(reads) {
        reads = &reads[4 + w.side * w.side..];
        out.push(w);
    }
    out
}

/// The ocean for these settings, drawn once and kept (drawing its waves
/// is the slow part).
fn drawn_ocean(desc: &OceanDesc) -> Result<Arc<Ocean>> {
    static KEPT: Mutex<Vec<(OceanDesc, Arc<Ocean>)>> = Mutex::new(Vec::new());
    let mut kept = KEPT
        .lock()
        .map_err(|_| "Ocean cache poisoned".to_string())?;
    if let Some(i) = kept.iter().position(|(d, _)| d == desc) {
        let hit = kept.remove(i);
        let ocean = hit.1.clone();
        kept.push(hit);
        return Ok(ocean);
    }
    let ocean = Arc::new(Ocean::new(desc).map_err(|e| e.to_string())?);
    if kept.len() >= KEPT_OCEANS {
        kept.remove(0);
    }
    kept.push((desc.clone(), ocean.clone()));
    Ok(ocean)
}

/// Lasting foam at `seconds`: stepped on whole steps from a few
/// half-lives back, so any time gives the same foam however it was
/// reached; the last run is kept and carried on when time moves forward.
fn lasting_foam(ocean: &Ocean, seconds: f64) -> operandi_physics::foam_field::FoamField {
    static LAST: Mutex<Option<(OceanDesc, i64, i64, OceanFoamFrame)>> = Mutex::new(None);
    let dt = 1.0 / FOAM_STEPS_PER_SECOND;
    let window = f64::from(ocean.desc().foam.half_life) * FOAM_HALF_LIVES;
    let end = (seconds / dt).floor() as i64;
    let start = ((seconds - window) / dt).floor() as i64;
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    let (from, mut frame) = match last.take() {
        // Carry on from a run that began at the same step.
        Some((d, s, e, f)) if &d == ocean.desc() && s == start && e <= end => (e, f),
        _ => (start, OceanFoamFrame::new(ocean)),
    };
    for k in from..end {
        frame.advance(
            ocean,
            (k as f64 * dt) as f32,
            ((k + 1) as f64 * dt) as f32,
            1,
        );
    }
    let field = frame.field.clone();
    *last = Some((ocean.desc().clone(), start, end, frame));
    field
}

/// The Ocean op on `item`'s stack, if it has an enabled one, and the sea
/// it makes (its calm sea at the item's world height, in world X and Z).
pub fn ocean_of(scene: &Scene, item: &Item, id: u64) -> Option<OceanDesc> {
    let stack = item.mesh_stack.as_ref()?;
    let row = stack
        .ops
        .iter()
        .find(|op| op.enabled && op.kind.type_id() == OCEAN_OP_ID)?;
    let op: OceanOp = serde_json::from_value(row.kind.values()).ok()?;
    let level = scene.world_matrix(item.id).ok()?.w_axis.y;
    Some(op.desc(id, level))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let mut op = Typed::<OceanOp>::new(
        OCEAN_OP_ID,
        "Ocean",
        crate::meshops::meshop_deformer_common::FOLDER,
        false,
        vec![
            Field::new("size", "Tile Size", FieldKind::Distance),
            choice(
                "resolution",
                "Resolution",
                &["32", "64", "128", "256", "512", "1024"],
            ),
            Field::new("cascades", "Tiles", FieldKind::Count { min: 1, max: 4 }),
            choice(
                "spectrum",
                "Spectrum",
                &["Pierson-Moskowitz", "JONSWAP", "TMA (shallow)"],
            ),
            Field::new("windSpeed", "Wind Speed (m/s)", FieldKind::Number),
            Field::new("windDirection", "Wind Direction", FieldKind::Angle),
            Field::new("fetch", "Fetch", FieldKind::Distance),
            Field::new("peak", "Peak Sharpness", FieldKind::Number),
            Field::new("swell", "Swell", FieldKind::Percent),
            Field::new("againstWind", "Waves Against Wind", FieldKind::Percent),
            Field::new("chop", "Chop", FieldKind::Number),
            Field::new("heightScale", "Height Scale", FieldKind::Number),
            Field::new("minWavelength", "Shortest Wave", FieldKind::Distance),
            Field::new("depth", "Water Depth (0 deep)", FieldKind::Distance),
            Field::new("loopSeconds", "Loop Length (s, 0 off)", FieldKind::Number),
            Field::new("timeOffset", "Time Offset (s)", FieldKind::Number),
            Field::new(
                "seed",
                "Seed",
                FieldKind::Count {
                    min: 0,
                    max: 1_000_000,
                },
            ),
            Field::new("foamThreshold", "Foam Threshold", FieldKind::Number),
            Field::new("foamSoftness", "Foam Softness", FieldKind::Number),
            Field::new("foamHalfLife", "Foam Half-Life (s)", FieldKind::Number),
            Field::new("foamGain", "Foam Build-Up", FieldKind::Number),
            Field::new("foamMap", "Foam Map", FieldKind::Text),
        ],
    );
    op.time = true;
    vec![Arc::new(op)]
}
