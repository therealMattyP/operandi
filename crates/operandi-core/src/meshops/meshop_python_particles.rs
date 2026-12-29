//! The particles a Python Mesh Op's Inputs carry (`input.particles`, and
//! `particles` for the inputs that are point sources): every point of a
//! linked item with what it has, in the reading item's space.
//!
//! - A Particles item (physics): its simulated points now, with velocity,
//!   id, size, orientation and every simulation value (age, ... when the
//!   system keeps them).
//! - Any other mesh (a point cloud for a Replicator, or a whole mesh): its
//!   points, with the Replicator's maps when it has them (Replica
//!   Rotation, Replica Scale, Replica Id) and its weight maps as values.
//!   It doesn't move, so its velocity is 0.
//!
//! Columns, one entry per particle: `position`, `velocity`, `id`, `size`,
//! `scale` (x, y, z), `orientation` (a quaternion x, y, z, w) and
//! `rotation` (XYZ angles in radians, as the Replica Rotation map holds
//! them), plus `values` by name. The idea follows pyMop's `particle_list`
//! (MIT, see docs/DEPENDENCIES.md); the data is Operandi's.
use crate::duplication::replicator::{ID_MAP, ROTATION_MAP, SCALE_MAP};
use crate::meshop_types::Source;
use crate::scene_items::scene::RotationOrder;
use glam::{DMat4, DQuat, DVec3};
use serde_json::{Map, Value, json};

/// The part of `m` that turns: its rotation, scale and shear dropped.
fn turn_of(m: DMat4) -> DQuat {
    let (_, q, _) = m.to_scale_rotation_translation();
    if q.is_finite() && q.length() > 0.5 {
        q.normalize()
    } else {
        DQuat::IDENTITY
    }
}

fn three(v: DVec3) -> Value {
    json!([v.x, v.y, v.z])
}

/// The particles of `s` in the reading item's space, as columns.
pub fn particles_json(s: &Source) -> Value {
    let order = RotationOrder::Xyz;
    let mut out = Map::new();
    let mut put = |k: &str, v: Vec<Value>| {
        out.insert(k.into(), Value::Array(v));
    };
    let mut values = Map::new();
    if let Some(d) = &s.points {
        // World space → the reader's: through the source's own place.
        let into = s.to_local * s.world.inverse();
        let turn = turn_of(into);
        let n = d.len();
        let q = |i: usize| turn * d.orientations.get(i).copied().unwrap_or(DQuat::IDENTITY);
        put(
            "position",
            d.positions
                .iter()
                .map(|&p| three(into.transform_point3(p)))
                .collect(),
        );
        put(
            "velocity",
            (0..n)
                .map(|i| {
                    three(into.transform_vector3(d.velocities.get(i).copied().unwrap_or_default()))
                })
                .collect(),
        );
        put(
            "id",
            (0..n)
                .map(|i| json!(d.ids.get(i).copied().unwrap_or(i as u64)))
                .collect(),
        );
        let size = |i: usize| d.sizes.get(i).copied().unwrap_or(1.0);
        put("size", (0..n).map(|i| json!(size(i))).collect());
        put("scale", (0..n).map(|i| json!(vec![size(i); 3])).collect());
        put(
            "orientation",
            (0..n).map(|i| json!(q(i).to_array())).collect(),
        );
        put(
            "rotation",
            (0..n).map(|i| three(order.angles(q(i)))).collect(),
        );
        for (name, v) in &d.values {
            values.insert(name.clone(), json!(v));
        }
    } else {
        let m = &s.mesh;
        let turn = turn_of(s.to_local);
        let maps = &m.attributes.typed_maps;
        let per_point =
            |name: &str, i: usize| maps.get(name).and_then(|t| t.points.get(&(i as u32)));
        let n = m.vertices.len();
        let q = |i: usize| {
            let a = per_point(ROTATION_MAP, i)
                .filter(|v| v.len() == 3)
                .map_or(DVec3::ZERO, |v| DVec3::new(v[0], v[1], v[2]));
            turn * order.quat(a)
        };
        let scale = |i: usize| {
            per_point(SCALE_MAP, i)
                .filter(|v| v.len() == 3)
                .map_or(DVec3::ONE, |v| DVec3::new(v[0], v[1], v[2]))
        };
        put(
            "position",
            m.vertices
                .iter()
                .map(|&p| three(s.to_local.transform_point3(p)))
                .collect(),
        );
        put("velocity", (0..n).map(|_| json!([0.0, 0.0, 0.0])).collect());
        put(
            "id",
            (0..n)
                .map(|i| {
                    let id = per_point(ID_MAP, i).and_then(|v| v.first().copied());
                    json!(id.map_or(i as u64, |x| x.max(0.0) as u64))
                })
                .collect(),
        );
        put(
            "size",
            (0..n).map(|i| json!(scale(i).max_element())).collect(),
        );
        put("scale", (0..n).map(|i| three(scale(i))).collect());
        put(
            "orientation",
            (0..n).map(|i| json!(q(i).to_array())).collect(),
        );
        put(
            "rotation",
            (0..n).map(|i| three(order.angles(q(i)))).collect(),
        );
        for (name, w) in &m.attributes.point_weights {
            values.insert(
                name.clone(),
                json!(
                    (0..n)
                        .map(|i| w.get(&(i as u32)).copied().unwrap_or(0.0))
                        .collect::<Vec<_>>()
                ),
            );
        }
    }
    out.insert("values".into(), Value::Object(values));
    out.insert("simulated".into(), json!(s.points.is_some()));
    Value::Object(out)
}
