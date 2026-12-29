//! Bake to Keys (physics handoff spec, stage 1): a body's simulated world
//! placement, frame by frame, written as its own position and rotation
//! keys. The thinning is the physics crate's (`bake::thin_keys`); this
//! turns world matrices into the item's channels and writes the keys.
//!
//! Keys are linear, so the curve between two kept keys is the straight
//! line the thinning measured against. Scale and shear stay as they are.
use glam::{DMat4, DVec3};
use operandi_physics as op;

use crate::anim_curve::{Curve, Key, Slope};
use crate::animation::{AnimChannel, ChannelKey};
use crate::{Result, Scene};

/// Keys may stray this far from the simulation between two kept keys,
/// metres.
pub const POSITION_TOLERANCE: f64 = 1.0e-4;
/// And this far in rotation, degrees.
pub const ROTATION_TOLERANCE_DEGREES: f64 = 0.01;

const POSITION_CHANNELS: [&str; 3] = ["pos.X", "pos.Y", "pos.Z"];
const ROTATION_CHANNELS: [&str; 3] = ["rot.X", "rot.Y", "rot.Z"];

/// Writes `track` (frame, world matrix) as item `id`'s position and
/// rotation keys, replacing its keys inside the track's frames.
pub(crate) fn bake_track(scene: &mut Scene, id: u64, track: &[(i64, DMat4)]) -> Result<()> {
    let item = scene.item(id).ok_or("A baked body is gone")?;
    let order = item.transform.rotation_order();
    let parent = item.parent;
    let rate = scene.time.rate;
    let mut positions: [Vec<f32>; 3] = Default::default();
    let mut angles: Vec<op::Vec3> = Vec::with_capacity(track.len());
    for &(frame, world) in track {
        let parent_world = match parent {
            Some(p) => crate::animation::evaluate_at(scene, rate.tick_of(frame)).world_matrix(p)?,
            None => DMat4::IDENTITY,
        };
        let local = parent_world.inverse() * world;
        let (_, rotation, translation) = local.to_scale_rotation_translation();
        for axis in 0..3 {
            positions[axis].push(translation[axis] as f32);
        }
        let a: DVec3 = order.angles(rotation.normalize());
        angles.push(a.as_vec3().to_array());
    }
    op::bake::unwrap_euler(&mut angles, order.axes()[1]);
    let frames: Vec<i32> = track
        .iter()
        .map(|&(f, _)| i32::try_from(f).map_err(|_| "Frame out of range".to_string()))
        .collect::<Result<_>>()?;
    let rotations: [Vec<f32>; 3] =
        std::array::from_fn(|axis| angles.iter().map(|a| a[axis]).collect());
    let channels: Vec<Vec<f32>> = positions.into_iter().chain(rotations).collect();
    let rotation_tolerance = ROTATION_TOLERANCE_DEGREES.to_radians() as f32;
    let tolerances = [
        POSITION_TOLERANCE as f32,
        POSITION_TOLERANCE as f32,
        POSITION_TOLERANCE as f32,
        rotation_tolerance,
        rotation_tolerance,
        rotation_tolerance,
    ];
    let kept = op::bake::thin_keys(&frames, &channels, &tolerances);
    let names = POSITION_CHANNELS.iter().chain(&ROTATION_CHANNELS);
    let (first, last) = (track[0].0, track[track.len() - 1].0);
    for (values, name) in channels.iter().zip(names) {
        let key = ChannelKey::new(id, name);
        let rest = crate::animation::read(scene, &key).unwrap_or(0.0);
        let channel = scene
            .animation
            .channels
            .entry(key)
            .or_insert_with(|| AnimChannel {
                curve: Curve::default(),
                rest,
            });
        let (from, to) = (rate.tick_of(first), rate.tick_of(last));
        channel.curve.keys.retain(|k| k.time < from || k.time > to);
        for &i in &kept {
            let t = rate.tick_of(frames[i].into());
            let mut k = Key::new(t, channel.curve.own_value(t, f64::from(values[i])));
            k.slope_in = Slope::Linear;
            k.slope_out = Slope::Linear;
            channel.curve.put(k);
        }
    }
    Ok(())
}
