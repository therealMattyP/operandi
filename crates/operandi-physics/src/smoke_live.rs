//! Sources that follow the simulation ([`SmokeFrom`]): what a source
//! covers, and how that moves, part-way through a step. The smoke steps
//! last in a frame, so the particles, material, liquid, whitewater, cloth
//! and bodies of the frame being stepped are there to read.
//!
//! Points and cloth are only known at whole frames. Within a step they
//! are put back along their own velocity (`p - v (1 - t) frame`), which
//! keeps a fast source from stamping one blob a frame. A body is blended
//! between its two frames, like the bodies that block the air.

use rapier3d::math::Pose as RPose;
use rapier3d::parry::query::PointQuery;
use rapier3d::parry::shape::Triangle;

use crate::cloth::ClothId;
use crate::particle_world::blend_poses;
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::{BodyId, SimSetup, Vec3};
use crate::smoke::{SmokeFrom, SmokeSource};
use crate::smoke_advect::Dims;
use crate::smoke_world::{
    Moment, array, cell_range, covered, fill, for_cells, source_pose, vector,
};
use crate::values::Values;

/// What following sources read besides the frames: the triangles of each
/// cloth a source follows, where each body a source rides starts, and how
/// long a frame is.
pub(crate) struct Live {
    cloths: Vec<(ClothId, Vec<[u32; 3]>)>,
    bodies: Vec<(BodyId, RPose)>,
    /// The simulated seconds of the step being taken (`SmokeWorld::pace`).
    pub(crate) frame_seconds: f32,
}

impl Live {
    pub fn new(setup: &SimSetup, frame_seconds: f32) -> Live {
        let froms = || {
            let sources = setup.smokes.iter().flat_map(|s| &s.sources);
            sources.filter_map(|s| s.from.as_ref())
        };
        let cloths = (setup.cloths.iter())
            .filter(|c| {
                froms().any(|f| matches!(f, SmokeFrom::Cloth { cloth, .. } if *cloth == c.id))
            })
            .map(|c| (c.id, c.triangles.clone()))
            .collect();
        let bodies = (setup.bodies.iter())
            .filter(|b| froms().any(|f| matches!(f, SmokeFrom::Body { body } if *body == b.id)))
            .map(|b| (b.id, rapier_pose(b.start_pose)))
            .collect();
        Live {
            cloths,
            bodies,
            frame_seconds,
        }
    }
}

/// The voxels a source reaches at one moment of a step.
pub(crate) struct Cover {
    /// In voxel order, each with how full it is (0–1), as [`covered`]
    /// gives them.
    pub cells: Vec<(usize, f32)>,
    /// m/s of what the source follows at each of `cells`. Empty when it
    /// follows nothing, or when the air takes none of it.
    pub motion: Vec<Vec3>,
    /// The frame the source's own velocity is in.
    pub pose: RPose,
    /// It reaches more voxels than any box may hold, so `cells` is empty.
    pub too_wide: bool,
}

impl Cover {
    fn none() -> Cover {
        Cover {
            cells: Vec::new(),
            motion: Vec::new(),
            pose: RPose::IDENTITY,
            too_wide: false,
        }
    }

    fn too_wide() -> Cover {
        Cover {
            too_wide: true,
            ..Cover::none()
        }
    }
}

/// What `s` covers of grid `d` at `at`.
pub(crate) fn cover(d: &Dims, s: &SmokeSource, live: &Live, at: &Moment) -> Cover {
    // How long before the frame's end this moment is.
    let back = (1.0 - at.t) * live.frame_seconds;
    let moved = s.inherit > 0.0;
    match &s.from {
        None => {
            let pose = source_pose(s, at.frame, at.t);
            let Some(cells) = covered(d, &s.shape, &pose) else {
                return Cover::too_wide();
            };
            Cover {
                cells,
                motion: Vec::new(),
                pose,
                too_wide: false,
            }
        }
        Some(SmokeFrom::Body { body }) => body_cover(d, s, *body, live, at),
        Some(SmokeFrom::Particles { system, radius }) => {
            let Some(p) = at.now.particles.iter().find(|p| p.system == *system) else {
                return Cover::none();
            };
            let weight = weights(s, &p.values, p.positions.len());
            let sized = p.positions.iter().zip(&p.velocities).zip(&p.scales);
            balls(
                d,
                moved,
                (sized.zip(weight))
                    .map(|(((x, v), scale), w)| (put_back(*x, *v, back), radius * scale, *v, w)),
            )
        }
        Some(SmokeFrom::Material { mpm, radius }) => {
            let Some(m) = at.now.mpms.iter().find(|m| m.mpm == *mpm) else {
                return Cover::none();
            };
            let weight = weights(s, &m.values, m.positions.len());
            let points = m.positions.iter().zip(&m.velocities).zip(weight);
            balls(
                d,
                moved,
                points.map(|((x, v), w)| (put_back(*x, *v, back), *radius, *v, w)),
            )
        }
        Some(SmokeFrom::Liquid { flip, radius }) => {
            let Some(f) = at.now.flips.iter().find(|f| f.flip == *flip) else {
                return Cover::none();
            };
            let weight = weights(s, &f.values, f.positions.len());
            let points = f.positions.iter().zip(&f.velocities).zip(weight);
            balls(
                d,
                moved,
                points.map(|((x, v), w)| (put_back(*x, *v, back), *radius, *v, w)),
            )
        }
        Some(SmokeFrom::Whitewater { whitewater, radius }) => {
            let Some(w) = at
                .now
                .whitewaters
                .iter()
                .find(|w| w.whitewater == *whitewater)
            else {
                return Cover::none();
            };
            let weight = weights(s, &w.values, w.positions.len());
            let points = w.positions.iter().zip(&w.velocities).zip(weight);
            balls(
                d,
                moved,
                points.map(|((x, v), w)| (put_back(*x, *v, back), *radius, *v, w)),
            )
        }
        Some(SmokeFrom::Cloth { cloth, thickness }) => {
            cloth_cover(d, s, (*cloth, *thickness), moved, live, at)
        }
    }
}

/// Where a point at the frame's end was `back` seconds earlier.
fn put_back(x: Vec3, v: Vec3, back: f32) -> Vec3 {
    [0, 1, 2].map(|a| x[a] - v[a] * back)
}

/// How much each of `len` elements emits: 1 each without `by_value`,
/// else that value of theirs held to 0 to 1 (0 where they don't have it).
fn weights(s: &SmokeSource, values: &Values, len: usize) -> Vec<f32> {
    match &s.by_value {
        None => vec![1.0; len],
        Some(name) => (0..len)
            .map(|i| values.value(name, i).clamp(0.0, 1.0))
            .collect(),
    }
}

/// The voxels within each ball `(centre, radius, motion, weight)`, each
/// as full as the ball covers it times its weight.
fn balls(d: &Dims, moved: bool, balls: impl Iterator<Item = (Vec3, f32, Vec3, f32)>) -> Cover {
    let half = 0.5 * d.dx;
    let mut hits = Vec::new();
    let mut motions = Vec::new();
    for (at, radius, motion, weight) in balls {
        if weight <= 0.0 {
            continue;
        }
        let reach = radius + half;
        let centre = vector(at);
        if let Some(range) = cell_range(d, at.map(|v| v - reach), at.map(|v| v + reach)) {
            let n = motions.len() as u32;
            for_cells(d, range, |cell, p| {
                let w = weight * fill(d, radius - (vector(p) - centre).length());
                if w > 0.0 {
                    hits.push((cell, w, n));
                }
            });
            motions.push(motion);
        }
    }
    fullest(hits, moved, |n| motions[n as usize])
}

/// The voxels within `thickness` of a cloth's triangles as they are at
/// `at`, leaving out the triangles with a burnt point.
fn cloth_cover(
    d: &Dims,
    s: &SmokeSource,
    (cloth, thickness): (ClothId, f32),
    moved: bool,
    live: &Live,
    at: &Moment,
) -> Cover {
    let frame = at.now.cloths.iter().find(|c| c.cloth == cloth);
    let triangles = live.cloths.iter().find(|c| c.0 == cloth);
    let (Some(frame), Some((_, triangles))) = (frame, triangles) else {
        return Cover::none();
    };
    let back = (1.0 - at.t) * live.frame_seconds;
    let point = |i: u32| {
        let (x, v) = (
            frame.positions.get(i as usize)?,
            frame.velocities.get(i as usize)?,
        );
        Some((put_back(*x, *v, back), *v))
    };
    let weight = weights(s, &frame.values, frame.positions.len());
    let removed = frame.removed();
    let half = 0.5 * d.dx;
    let mut hits = Vec::new();
    let mut motions = Vec::new();
    for tri in triangles {
        let [Some(a), Some(b), Some(c)] = tri.map(point) else {
            continue;
        };
        if tri.iter().any(|&i| removed.get(i as usize) == Some(&true)) {
            continue;
        }
        let w_tri = tri.iter().map(|&i| weight[i as usize]).sum::<f32>() / 3.0;
        if w_tri <= 0.0 {
            continue;
        }
        let (pa, pb, pc) = (vector(a.0), vector(b.0), vector(c.0));
        let lo = array(pa.min(pb).min(pc)).map(|v| v - thickness - half);
        let hi = array(pa.max(pb).max(pc)).map(|v| v + thickness + half);
        if let Some(range) = cell_range(d, lo, hi) {
            let triangle = Triangle::new(pa, pb, pc);
            let n = motions.len() as u32;
            for_cells(d, range, |cell, p| {
                let w = w_tri
                    * fill(
                        d,
                        thickness - triangle.distance_to_local_point(vector(p), true),
                    );
                if w > 0.0 {
                    hits.push((cell, w, n));
                }
            });
            motions.push([0, 1, 2].map(|k| (a.1[k] + b.1[k] + c.1[k]) / 3.0));
        }
    }
    fullest(hits, moved, |n| motions[n as usize])
}

/// Where shapes overlap, the fuller wins, as in [`covered`]; of two as
/// full, the first. `hits` are `(voxel, how full, whose)`.
fn fullest(mut hits: Vec<(usize, f32, u32)>, moved: bool, motion: impl Fn(u32) -> Vec3) -> Cover {
    hits.sort_unstable_by(|a, b| {
        (a.0.cmp(&b.0))
            .then(b.1.total_cmp(&a.1))
            .then(a.2.cmp(&b.2))
    });
    hits.dedup_by_key(|h| h.0);
    let motion = if moved {
        hits.iter().map(|h| motion(h.2)).collect()
    } else {
        Vec::new()
    };
    Cover {
        cells: hits.into_iter().map(|h| (h.0, h.1)).collect(),
        motion,
        pose: RPose::IDENTITY,
        too_wide: false,
    }
}

/// A source's own shape riding body `body`, blended between the body's
/// two frames. It keeps the place on the body its frame had at the start.
fn body_cover(d: &Dims, s: &SmokeSource, body: BodyId, live: &Live, at: &Moment) -> Cover {
    let find = |state: &FrameState| state.bodies.iter().find(|b| b.id == body).map(|b| b.pose);
    let start = live.bodies.iter().find(|b| b.0 == body).map(|b| b.1);
    let (Some(before), Some(now), Some(start)) = (find(at.before), find(at.now), start) else {
        return Cover::none();
    };
    let on_body = start.inverse() * rapier_pose(s.frame);
    let pose = blend_poses(before, now, at.t) * on_body;
    let Some(cells) = covered(d, &s.shape, &pose) else {
        return Cover::too_wide();
    };
    let motion = if s.inherit > 0.0 {
        // A point of the body moves from its place in the frame before to
        // its place in this one over a frame.
        let (first, last) = (
            blend_poses(before, now, 0.0) * on_body,
            blend_poses(before, now, 1.0) * on_body,
        );
        let unplace = pose.inverse();
        (cells.iter())
            .map(|&(c, _)| {
                let [i, j, k] = d.ijk(c);
                let local = unplace * vector(d.cell_centre(i, j, k));
                array((last * local - first * local) / live.frame_seconds)
            })
            .collect()
    } else {
        Vec::new()
    };
    Cover {
        cells,
        motion,
        pose,
        too_wide: false,
    }
}
