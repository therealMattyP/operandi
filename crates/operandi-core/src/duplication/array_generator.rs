//! Array Generator sampling (generator.rs, Particles & Replicator concept
//! step 2): points laid out as a grid, a circle or a line in the
//! generator's own space, for an Instancer's Point Source, as Modo's
//! Particle Generator does (Array, Radial, Linear). The layouts follow
//! the reference's measured behaviour (RP2-Q15); where ours differs on
//! purpose it says so.
//!
//! The generator item's own transform places, turns and sizes the layout,
//! so moving the generator moves every copy. Point `i` keeps id `i`
//! (Sequential Ids) or a scrambled id from `i` and the Seed (Random Ids);
//! a scrambled id is still unique and never changes a point's place or
//! order. Turns are right-handed: a positive turn about Y takes +X to −Z.
//!
//! - **Grid:** Count X × Y × Z points over Size X, Y, Z metres (Size /
//!   (Count − 1) apart), Z filling fastest, then Y, then X. Centred on the
//!   origin or starting there. An axis with one point sits at 0 (the
//!   reference puts it at −Size/2 when centred).
//! - **Circle:** Count points on a circle of Radius about Y, angle 0 at +X
//!   and counter-clockwise seen from above: point `i` at Start + Offset +
//!   i · (End − Start) / Count, so the last point is one step before End
//!   Angle and a full circle never repeats its first. Align turns each
//!   point's +X outward and +Z against the direction of travel. Not
//!   centred, the ring moves by +Radius along X.
//! - **Line:** Count points, Length apart: Step Rotation bends the path
//!   at every point, Rotation turns each point in place more than the one
//!   before (X, Y and Z about the axes they're named after; the reference
//!   mixes them up), and Step Scale adds its change per point
//!   (`1 + i · (Scale − 1)` per axis). Start At begins the same chain at
//!   that point; centred, the average position moves to the origin.
use super::point_set::PointSet;
use crate::{Result, Scene};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Deserializer, Serialize};

/// The most points per axis or per circle and line, and the furthest
/// Start At.
pub const MAX_COUNT: u32 = 100_000;

/// How an Array Generator lays out its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrayShape {
    #[default]
    Grid,
    Circle,
    Line,
}

impl ArrayShape {
    pub const ALL: [ArrayShape; 3] = [ArrayShape::Grid, ArrayShape::Circle, ArrayShape::Line];
    pub fn label(self) -> &'static str {
        match self {
            ArrayShape::Grid => "Grid",
            ArrayShape::Circle => "Circle",
            ArrayShape::Line => "Line",
        }
    }
}

/// An Array Generator's layout (`Generator::array`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ArrayLayout {
    pub shape: ArrayShape,
    /// Grid: points per axis. Circle and Line use X. A fraction is cut
    /// down and a negative count reads 0 (no points).
    #[serde(deserialize_with = "whole_counts")]
    pub count: [u32; 3],
    /// Grid: metres from the first to the last point per axis. Line: the
    /// step from one point to the next (Length).
    pub size: DVec3,
    /// Grid and Line: centred on the generator's origin. Circle: off
    /// moves the ring by +Radius along X.
    pub centered: bool,
    /// Circle: metres.
    pub radius: f64,
    /// Circle: degrees about Y, 0 on +X.
    pub start_angle: f64,
    pub end_angle: f64,
    /// Circle: degrees added to every point's angle.
    pub offset: f64,
    /// Line: degrees per axis each point turns in place more than the one
    /// before (doesn't bend the path).
    pub rotation: DVec3,
    /// Line: degrees per axis the path bends at each point.
    pub step_rotation: DVec3,
    /// Line: percent per axis; each point adds Step Scale − 100 % to the
    /// size of the one before (100: all alike).
    pub step_scale: DVec3,
    /// Line: the chain's first point shown.
    pub start_at: u32,
    /// Ids scrambled from the index and the Seed instead of 0, 1, 2…
    pub random_ids: bool,
}

impl Default for ArrayLayout {
    fn default() -> Self {
        Self {
            shape: ArrayShape::Grid,
            count: [4, 4, 4],
            size: DVec3::ONE,
            centered: true,
            radius: 1.,
            start_angle: 0.,
            end_angle: 360.,
            offset: 0.,
            rotation: DVec3::ZERO,
            step_rotation: DVec3::ZERO,
            step_scale: DVec3::splat(100.),
            start_at: 0,
            random_ids: false,
        }
    }
}

/// Counts as whole numbers: a fraction cut down, a negative one 0.
fn whole_counts<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<[u32; 3], D::Error> {
    let raw = <[f64; 3]>::deserialize(d)?;
    // `as` saturates: a negative or NaN count reads 0, a huge one is
    // refused by `validate`.
    Ok(raw.map(|n| n.floor() as u32))
}

impl ArrayLayout {
    pub fn validate(&self) -> Result<()> {
        if self.count.iter().any(|&n| n > MAX_COUNT) || self.start_at > MAX_COUNT {
            return Err(format!(
                "Counts and Start At are whole numbers up to {MAX_COUNT}"
            ));
        }
        let numbers = [self.radius, self.start_angle, self.end_angle, self.offset];
        let vectors = [
            self.size,
            self.rotation,
            self.step_rotation,
            self.step_scale,
        ];
        if !numbers.iter().all(|v| v.is_finite()) || !vectors.iter().all(|v| v.is_finite()) {
            return Err("Array Generator settings must be finite".into());
        }
        Ok(())
    }

    /// How many points the layout makes, before Max Points.
    pub fn count(&self) -> u64 {
        match self.shape {
            ArrayShape::Grid => self.count.iter().map(|&n| u64::from(n)).product(),
            ArrayShape::Circle | ArrayShape::Line => u64::from(self.count[0]),
        }
    }
}

/// How many points Array Generator `g` makes, Max Points included.
pub(crate) fn array_count(g: &super::generator::Generator) -> u64 {
    let count = g.array.as_ref().map_or(0, ArrayLayout::count);
    match g.max_points {
        0 => count,
        max => count.min(max),
    }
}

/// One laid-out point: position, turn and scale in the generator's space.
type Laid = (DVec3, DQuat, DVec3);

/// Up to `limit` points (and Max Points) of Array Generator item `id` with
/// settings `g`, in the generator's own space.
pub(crate) fn array_points(
    scene: &Scene,
    id: u64,
    g: &super::generator::Generator,
    limit: usize,
) -> Option<PointSet> {
    let layout = g.array.as_ref()?;
    let n = usize::try_from(array_count(g))
        .unwrap_or(usize::MAX)
        .min(limit);
    let mut set = PointSet {
        world: scene.world_matrix(id).ok()?,
        ..Default::default()
    };
    let laid: Vec<Laid> = match layout.shape {
        ArrayShape::Grid => (0..n)
            .map(|i| (grid_point(layout, i), DQuat::IDENTITY, DVec3::ONE))
            .collect(),
        ArrayShape::Circle => (0..n).map(|i| circle_point(layout, i, g.align)).collect(),
        // Centring averages the whole line, Max Points included.
        ArrayShape::Line => line_points(layout, n),
    };
    for (i, (position, turn, scale)) in laid.into_iter().enumerate() {
        set.push(point_id(layout, g.seed, i), position, turn, scale);
    }
    Some(set)
}

/// Point `i`'s id: its index, or the index scrambled by the Seed (a
/// one-to-one mix, so ids stay unique).
fn point_id(layout: &ArrayLayout, seed: u32, i: usize) -> u64 {
    if !layout.random_ids {
        return i as u64;
    }
    let mut z = (i as u64) ^ (u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Where point `k` of `n` sits along `size`: `size / (n − 1)` apart, from
/// −size/2 when centred, else from 0; a single point sits at 0.
fn along(k: u32, n: u32, size: f64, centered: bool) -> f64 {
    if n <= 1 {
        return 0.;
    }
    let at = size * f64::from(k) / f64::from(n - 1);
    if centered { at - size / 2. } else { at }
}

fn grid_point(layout: &ArrayLayout, i: usize) -> DVec3 {
    let [_, ny, nz] = layout.count.map(|n| u64::from(n.max(1)));
    let i = i as u64;
    // Z fastest, then Y, then X: index = z + nz·y + nz·ny·x.
    let z = (i % nz) as u32;
    let y = ((i / nz) % ny) as u32;
    let x = (i / (nz * ny)) as u32;
    let [cx, cy, cz] = layout.count;
    let c = layout.centered;
    DVec3::new(
        along(x, cx, layout.size.x, c),
        along(y, cy, layout.size.y, c),
        along(z, cz, layout.size.z, c),
    )
}

fn circle_point(layout: &ArrayLayout, i: usize, align: bool) -> Laid {
    let n = f64::from(layout.count[0].max(1));
    let step = (layout.end_angle - layout.start_angle) / n;
    let angle = (layout.start_angle + layout.offset + step * i as f64).to_radians();
    let mut position = DVec3::new(angle.cos(), 0., -angle.sin()) * layout.radius;
    if !layout.centered {
        position.x += layout.radius;
    }
    // About Y by the angle: +X points outward, +Z against the travel.
    let turn = if align {
        DQuat::from_rotation_y(angle)
    } else {
        DQuat::IDENTITY
    };
    (position, turn, DVec3::ONE)
}

/// A turn by `degrees` per axis as a point's own Rotation: about Z, then
/// Y, then X, each by the negated angle (the order and signs Point
/// Transform uses too).
pub(crate) fn own_turn(degrees: DVec3) -> DQuat {
    let r = -degrees * (std::f64::consts::PI / 180.);
    DQuat::from_rotation_x(r.x) * DQuat::from_rotation_y(r.y) * DQuat::from_rotation_z(r.z)
}

/// The first `n` points of the Line from Start At: a chain where each
/// step goes Length along the frame bent by Step Rotation.
fn line_points(layout: &ArrayLayout, n: usize) -> Vec<Laid> {
    let s = layout.step_rotation * (std::f64::consts::PI / 180.);
    let bend_y = DQuat::from_rotation_y(-s.y);
    let bend_xz = DQuat::from_rotation_x(-s.x) * DQuat::from_rotation_z(-s.z);
    let first = layout.start_at as usize;
    let mut frame = bend_y;
    let mut at = DVec3::ZERO;
    let mut out = Vec::with_capacity(n);
    for j in 0..first + n {
        if j > 0 {
            let step = (frame * bend_xz).normalize();
            at += step * layout.size;
            frame = (step * bend_y).normalize();
        }
        if j < first {
            continue;
        }
        let k = j as f64;
        let turn = (frame * own_turn(layout.rotation * k)).normalize();
        let scale = DVec3::ONE + (layout.step_scale / 100. - DVec3::ONE) * k;
        out.push((at, turn, scale));
    }
    if layout.centered && !out.is_empty() {
        let mean = out.iter().map(|p| p.0).sum::<DVec3>() / out.len() as f64;
        out.iter_mut().for_each(|p| p.0 -= mean);
    }
    out
}
