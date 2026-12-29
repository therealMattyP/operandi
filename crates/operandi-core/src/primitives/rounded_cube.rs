//! The rounded Cube (spec rounded-cube-quad-ball-2026-12-02 RC-01..RC-05;
//! measured cases PRIM-C-06 and PRIM-B3-02).
//!
//! The box is a stack of rings around the rounding Axis. Each ring is a
//! cross-section of the box: a rectangle whose corners are rounded with
//! one corner profile. Going along the axis, the same profile rounds the
//! ends: ring `i` of an end is the corner profile scaled by the profile's
//! `x` and lifted by its `y`. The last ring of each end is the flat cap's
//! border, where the rounded corners shrink to single points (the
//! triangles), and a grid of quads fills the cap. The box keeps its size:
//! the flat part of each face ends Radius in from the edge.
//!
//! Sharp adds a holding row on each flat face next to the rounding, so a
//! subdivided box keeps crisp edges (RC-03). The holding row's place
//! isn't in the spec; the rule below reproduces every measured case to the
//! sixth decimal (*provisional*, RQ-1).
use crate::{CubeRounding, Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::f64::consts::FRAC_PI_2;

/// Sharp's holding row sits this fraction of one even step in from the
/// rounding's edge, where an even step `u` solves `u · segments = (π/2) ·
/// (1 − u)` (the inner arc's segment length equals the step). Fitted to
/// the measured Radius Segments 1, 2 and 3 cases (provisional, RQ-1).
const SHARP_HOLDING_FRACTION: f64 = 0.8;
/// Points closer than this (relative to the box's largest side) are one
/// point. Only a Radius as big as half a side makes points meet.
const WELD_TOLERANCE: f64 = 1e-9;
/// Largest Bulge accepted, and the smallest (the curve's exponent
/// `2 / (2 + bulge)` must stay positive).
pub const BULGE_LIMIT: f64 = 10.;
pub const BULGE_FLOOR: f64 = -1.;
/// The Cube's polygon budget: the mesh size limit, so memory is the only
/// thing that stops a big rounded Cube.
const FACE_BUDGET: usize = crate::MAX_MESH_ELEMENTS;

/// The corner profile from the side's tangent point (1, 0) to the cap's
/// (0, 1), in units of Radius around the rounding's centre: `x` is
/// outward from the side, `y` toward the cap.
///
/// Bulge makes the round fuller: a superellipse with exponent
/// `2 / (2 + bulge)` instead of a circle. That matches the measured
/// rounding along the axis; across the axis the measured box differed a
/// little (its holding row moved too), so Bulge is *provisional* (RQ-1).
pub(crate) fn corner_profile(segments: u32, sharp: bool, bulge: f64) -> Vec<DVec2> {
    let power = 2. / (2. + bulge);
    let arc = |i: u32| {
        let t = FRAC_PI_2 * f64::from(i) / f64::from(segments);
        DVec2::new(t.cos().max(0.).powf(power), t.sin().max(0.).powf(power))
    };
    let mut profile = Vec::with_capacity(segments as usize + 3);
    if sharp {
        let step = FRAC_PI_2 / (f64::from(segments) + FRAC_PI_2);
        let hold = SHARP_HOLDING_FRACTION * step;
        profile.push(DVec2::X);
        profile.extend((0..=segments).map(|i| DVec2::splat(hold) + arc(i) * (1. - hold)));
        profile.push(DVec2::Y);
    } else {
        profile.extend((0..=segments).map(arc));
    }
    // Exact ends: the end rings must meet the flat faces exactly.
    let last = profile.len() - 1;
    profile[0].y = 0.;
    profile[last].x = 0.;
    profile[last].y = 1.;
    profile
}

/// The rounded box: centred on `position`, `size` wide, `segments` along
/// X, Y and Z, rounded about `axis` (0 X, 1 Y, 2 Z). Radius is clamped to
/// half the smallest side (*provisional*). Every size must be positive.
pub(crate) fn rounded_cube(
    position: DVec3,
    size: DVec3,
    segments: [u32; 3],
    rounding: &CubeRounding,
    axis: usize,
) -> Result<Mesh> {
    rounding.validate()?;
    if axis > 2 {
        return Err("Cube Axis must be X, Y or Z".into());
    }
    if segments.contains(&0) {
        return Err("Segments must be positive integers".into());
    }
    let half = size.abs() * 0.5;
    if half.min_element() <= 0. {
        return Err("A rounded Cube needs a positive size on every axis".into());
    }
    let layout = Layout::new(half, segments, rounding, axis);
    if layout.face_estimate() > FACE_BUDGET {
        return Err(
            "Cube would exceed the mesh size limit; reduce Segments or Radius Segments".into(),
        );
    }
    let mut builder = Builder::new(position, half.max_element() * 2.);
    let rings: Vec<Ring> = layout
        .stations()
        .into_iter()
        .map(|(scale, height)| builder.ring(&layout, scale, height))
        .collect();
    for pair in rings.windows(2) {
        builder.join(&pair[0], &pair[1]);
    }
    builder.cap(&layout, -(layout.flat[2] + layout.radius), false);
    builder.cap(&layout, layout.flat[2] + layout.radius, true);
    let mesh = builder.mesh;
    mesh.validate()?;
    Ok(mesh)
}

/// The box measured in the rounding's frame: `u` and `v` across the axis
/// (in that order they turn toward the axis, so counterclockwise rings
/// face out), then the axis itself.
struct Layout {
    /// World axis of u, v and the rounding axis.
    axes: [usize; 3],
    /// Half the flat part of each side (u, v, axis).
    flat: [f64; 3],
    /// Segments along u, v and the axis.
    segments: [u32; 3],
    radius: f64,
    profile: Vec<DVec2>,
}

impl Layout {
    fn new(half: DVec3, segments: [u32; 3], rounding: &CubeRounding, axis: usize) -> Self {
        let axes = [(axis + 1) % 3, (axis + 2) % 3, axis];
        let radius = rounding.radius.min(half.min_element());
        let bulge = rounding.bulge;
        Self {
            axes,
            flat: axes.map(|a| half[a] - radius),
            segments: axes.map(|a| segments[a]),
            radius,
            profile: corner_profile(rounding.segments, rounding.sharp, bulge),
        }
    }
    /// About how many polygons the box has: the bands between rings plus
    /// the two caps.
    fn face_estimate(&self) -> usize {
        let [su, sv, sa] = self.segments.map(|n| n as usize);
        let ring = 4 * self.profile.len() + 2 * (su + sv);
        let bands = 2 * (self.profile.len() - 1) + sa;
        ring.saturating_mul(bands)
            .saturating_add(2usize.saturating_mul(su).saturating_mul(sv))
    }
    /// Each ring's corner scale and height along the axis, bottom cap's
    /// border first, top cap's border last.
    fn stations(&self) -> Vec<(f64, f64)> {
        let (flat, r, along) = (self.flat[2], self.radius, self.segments[2]);
        let mut out: Vec<(f64, f64)> = self
            .profile
            .iter()
            .rev()
            .map(|p| (p.x, -flat - r * p.y))
            .collect();
        out.extend((1..along).map(|j| (1., -flat + 2. * flat * f64::from(j) / f64::from(along))));
        out.extend(self.profile.iter().map(|p| (p.x, flat + r * p.y)));
        out
    }
    /// One ring in (u, v), counterclockwise from the +u+v corner. Each
    /// point carries its slot in a cap-border ring (corners shrunk), so a
    /// ring can be joined to a cap border.
    fn ring(&self, scale: f64) -> Vec<(DVec2, usize)> {
        const SIGNS: [DVec2; 4] = [
            DVec2::new(1., 1.),
            DVec2::new(-1., 1.),
            DVec2::new(-1., -1.),
            DVec2::new(1., -1.),
        ];
        const OUT: [DVec2; 4] = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
        let flat = DVec2::new(self.flat[0], self.flat[1]);
        let reach = self.radius * scale;
        let mut out = Vec::new();
        let mut slot = 0;
        for corner in 0..4 {
            let (d0, d1) = (OUT[corner], OUT[(corner + 1) % 4]);
            let centre = SIGNS[corner] * flat;
            if scale == 0. {
                out.push((centre, slot));
            } else {
                out.extend(
                    self.profile
                        .iter()
                        .map(|p| (centre + (d0 * p.x + d1 * p.y) * reach, slot)),
                );
            }
            slot += 1;
            // The straight side toward the next corner runs along u when
            // this corner's outward turn ends facing v.
            let next = SIGNS[(corner + 1) % 4] * flat;
            let count = if d1.y != 0. {
                self.segments[0]
            } else {
                self.segments[1]
            };
            let (from, to) = (centre + d1 * reach, next + d1 * reach);
            for i in 1..count {
                out.push((from.lerp(to, f64::from(i) / f64::from(count)), slot));
                slot += 1;
            }
        }
        out
    }
}

/// One ring's point ids, and each point's slot in a cap border (where
/// the rounded corners have shrunk to one point each).
struct Ring {
    ids: Vec<u32>,
    slots: Vec<usize>,
}

/// Points and polygons as they're made; points that meet are welded.
struct Builder {
    mesh: Mesh,
    position: DVec3,
    lookup: crate::fxhash::FxHashMap<[i64; 3], u32>,
    quantum: f64,
}

impl Builder {
    fn new(position: DVec3, extent: f64) -> Self {
        Self {
            mesh: Mesh::default(),
            position,
            lookup: Default::default(),
            quantum: extent * WELD_TOLERANCE,
        }
    }
    fn point(&mut self, layout: &Layout, uv: DVec2, height: f64) -> u32 {
        let mut offset = DVec3::ZERO;
        offset[layout.axes[0]] = uv.x;
        offset[layout.axes[1]] = uv.y;
        offset[layout.axes[2]] = height;
        let key = (offset / self.quantum).round().as_i64vec3().to_array();
        let (mesh, p) = (&mut self.mesh, self.position + offset);
        *self.lookup.entry(key).or_insert_with(|| {
            mesh.vertices.push(p);
            mesh.vertices.len() as u32 - 1
        })
    }
    fn ring(&mut self, layout: &Layout, scale: f64, height: f64) -> Ring {
        let ring = layout.ring(scale);
        Ring {
            ids: ring
                .iter()
                .map(|&(uv, _)| self.point(layout, uv, height))
                .collect(),
            slots: ring.iter().map(|&(_, slot)| slot).collect(),
        }
    }
    /// The band between ring `low` and the ring above it. A cap border
    /// has fewer points: the full ring's slots map onto it, and a rounded
    /// corner's quads become triangles.
    fn join(&mut self, low: &Ring, high: &Ring) {
        let full = if low.ids.len() >= high.ids.len() {
            low
        } else {
            high
        };
        let n = full.ids.len();
        let at = |ring: &Ring, i: usize| {
            if ring.ids.len() == n {
                ring.ids[i % n]
            } else {
                ring.ids[full.slots[i % n]]
            }
        };
        for i in 0..n {
            self.face(vec![
                at(low, i),
                at(low, i + 1),
                at(high, i + 1),
                at(high, i),
            ]);
        }
    }
    /// The flat cap at `height`: a grid whose border welds onto the cap
    /// border ring's points.
    fn cap(&mut self, layout: &Layout, height: f64, top: bool) {
        let [su, sv, _] = layout.segments;
        let flat = DVec2::new(layout.flat[0], layout.flat[1]);
        let grid = |i: u32, j: u32| {
            DVec2::new(
                -flat.x + 2. * flat.x * f64::from(i) / f64::from(su),
                -flat.y + 2. * flat.y * f64::from(j) / f64::from(sv),
            )
        };
        for j in 0..sv {
            for i in 0..su {
                let mut corners: Vec<u32> = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                    .into_iter()
                    .map(|(a, b)| self.point(layout, grid(a, b), height))
                    .collect();
                if !top {
                    corners.reverse();
                }
                self.face(corners);
            }
        }
    }
    /// Adds a polygon unless welding left it with fewer than three
    /// different points (no keyholes: a repeated point drops it).
    fn face(&mut self, mut corners: Vec<u32>) {
        corners.dedup();
        while corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        let mut seen = corners.clone();
        seen.sort_unstable();
        seen.dedup();
        if corners.len() < 3 || seen.len() != corners.len() {
            return;
        }
        self.mesh.faces.push(Face {
            vertices: corners,
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
}
