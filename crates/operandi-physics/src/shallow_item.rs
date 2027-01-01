//! Shallow water set up from a scene item (core's World item,
//! `solver_world::ItemDesc`): the item's box is the domain, its linked
//! items are where water comes in, and the settings are the item's own,
//! in the units its panel shows (litres a second, millimetres an hour).
//!
//! The settings' names and defaults are Operandi's own and provisional.

use serde::{Deserialize, Serialize};

use crate::setup::{BodyId, Pose, SimSetup, Vec3};
use crate::shallow::{ShallowDesc, ShallowFill, ShallowId, ShallowSides, ShallowSource};
use crate::solver_world::{ItemDesc, Link};

/// Litres in a cubic metre.
const LITRES: f32 = 1000.0;
/// Millimetres an hour in a metre a second.
const MM_PER_HOUR: f32 = 1000.0 * 3600.0;

/// A Shallow Water item's settings (camelCase in the scene file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShallowSettings {
    /// The side of a cell, metres.
    pub cell_size: f32,
    /// How high the water starts above the box's bottom, metres, where the
    /// ground is lower; 0 starts dry.
    pub fill_height: f32,
    /// Litres a second each linked item pours in (a negative rate drains),
    /// over a disc of `source_radius` metres under it.
    pub source_rate: f32,
    pub source_radius: f32,
    /// Rain over the whole box, and water soaking away from wet ground,
    /// millimetres an hour.
    pub rain: f32,
    pub soak: f32,
    /// Manning's roughness of the ground (0.01 glass, 0.03 earth).
    pub roughness: f32,
    /// Which sides of the box let water out.
    pub open_sides: ShallowSides,
    /// The static bodies that make the ground, by item; empty: all.
    pub ground: Vec<u64>,
    /// Whether bodies push the water aside, and whether it lifts and
    /// drags the dynamic ones back.
    pub displace: bool,
    pub push_bodies: bool,
    /// 1/s: how fast water and a body in it take each other's velocity.
    pub drag: f32,
    /// kg/m³.
    pub density: f32,
    /// Seconds foam takes to fade to half.
    pub foam_half_life: f32,
}

impl Default for ShallowSettings {
    fn default() -> Self {
        let solver = ShallowDesc::new(ShallowId(0), [0.0; 3], [1.0; 3], 0.05);
        ShallowSettings {
            cell_size: 0.05,
            fill_height: 0.0,
            source_rate: 1.0,
            source_radius: 0.1,
            rain: 0.0,
            soak: 0.0,
            roughness: solver.roughness,
            open_sides: ShallowSides::default(),
            ground: Vec::new(),
            displace: solver.displace,
            push_bodies: solver.push_bodies,
            drag: solver.drag,
            density: solver.density,
            foam_half_life: solver.foam.half_life,
        }
    }
}

/// The domain an item describes, with id `id`, in a setup that runs
/// from `setup.settings.frame_start`.
pub(crate) fn desc_of(id: u64, item: &ItemDesc<ShallowSettings>, setup: &SimSetup) -> ShallowDesc {
    let s = &item.settings;
    let [min, max] = item.item.bounds;
    let mut desc = ShallowDesc::new(ShallowId(id), min, max, s.cell_size);
    if s.fill_height > 0.0 {
        desc.fills.push(ShallowFill {
            min: [min[0], min[2]],
            max: [max[0], max[2]],
            level: min[1] + s.fill_height,
            velocity: [0.0; 2],
        });
    }
    for link in &item.links {
        let Some((track_first, track, position)) = whereabouts(link, setup) else {
            continue;
        };
        let body = link
            .body
            .filter(|b| setup.bodies.iter().any(|d| d.id == *b));
        let offset = match body {
            Some(_) => (link.mesh.as_ref()).and_then(|m| middle(&m.positions)),
            None => None,
        };
        desc.sources.push(ShallowSource {
            position,
            radius: s.source_radius,
            rate: s.source_rate / LITRES,
            velocity: [0.0; 2],
            frames: None,
            track,
            track_first,
            body,
            offset: offset.unwrap_or([0.0; 3]),
        });
    }
    desc.rain = s.rain / MM_PER_HOUR;
    desc.soak = s.soak / MM_PER_HOUR;
    desc.roughness = s.roughness;
    desc.open_sides = s.open_sides;
    desc.ground = s.ground.iter().map(|&i| BodyId(i)).collect();
    desc.displace = s.displace;
    desc.push_bodies = s.push_bodies;
    desc.drag = s.drag;
    desc.density = s.density;
    desc.foam.half_life = s.foam_half_life;
    desc
}

/// Where a linked item is over the run: the first frame of its track, its
/// centre per frame (empty when it stays put) and where it starts. The
/// centre is its mesh's middle, so geometry built away from the item's
/// own origin pours where it is seen; without a mesh, its origin.
fn whereabouts(link: &Link, setup: &SimSetup) -> Option<(i32, Vec<Vec3>, Vec3)> {
    let centre = link.mesh.as_ref().and_then(|m| middle(&m.positions));
    if let Some(body) = link
        .body
        .and_then(|b| setup.bodies.iter().find(|d| d.id == b))
    {
        // A body's mesh is in its own frame.
        let pose = body.start_pose;
        let at = centre.map_or(pose.position, |c| at_pose(pose, c));
        return Some((link.first_frame, Vec::new(), at));
    }
    let first = link.poses.first().copied();
    let (Some(start), centre) = (first, centre) else {
        return centre.map(|c| (link.first_frame, Vec::new(), c));
    };
    // The mesh is world space at the start: carry its middle along.
    let local = centre.map_or([0.0; 3], |c| to_local(start, c));
    let track: Vec<Vec3> = link.poses.iter().map(|&p| at_pose(p, local)).collect();
    let at = track[0];
    let track = if track.len() > 1 { track } else { Vec::new() };
    Some((link.first_frame, track, at))
}

/// The middle of `points`' bounds; `None` without points.
fn middle(points: &[Vec3]) -> Option<Vec3> {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in points {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (!points.is_empty()).then(|| [0, 1, 2].map(|a| 0.5 * (lo[a] + hi[a])))
}

fn at_pose(pose: Pose, local: Vec3) -> Vec3 {
    let p = crate::forces::rotate(pose.rotation, local);
    [0, 1, 2].map(|a| p[a] + pose.position[a])
}

fn to_local(pose: Pose, world: Vec3) -> Vec3 {
    let [x, y, z, w] = pose.rotation;
    let d = [0, 1, 2].map(|a| world[a] - pose.position[a]);
    crate::forces::rotate([-x, -y, -z, w], d)
}
