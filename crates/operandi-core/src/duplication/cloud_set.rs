//! Set Point Cloud (`operandi.cloud.set`, Python `operandi.cloud_set`): a
//! script writes a Replicator's point cloud in one step, each point with
//! its own rotation and scale, so copies can follow a curved path or a
//! roof slope without one item per copy.
//!
//! The cloud is the same points-only mesh the Replica tools make
//! ([`replicator::cloud`]): the points place the copies' pivots, and the
//! [`replicator::ROTATION_MAP`] and [`replicator::SCALE_MAP`] vector maps
//! hold each point's rotation (XYZ angles in radians, as item rotations)
//! and scale. Every point gets the instance id of its index
//! ([`replicator::ID_MAP`]), so a script that rewrites the cloud with the
//! same number of points keeps each copy's random values.
use super::replicator;
use crate::script_mesh::{mesh_item, points_arg};
use crate::{Editor, MeshSlot, Result, Transform};
use glam::DVec3;
use serde_json::{Map, Value};

impl Editor {
    /// Replaces mesh `item` (default the active item) with a points-only
    /// cloud of `points`, with per-point `rotations` (radians) and
    /// `scales` when given (one per point), as one undo step "Set Point
    /// Cloud". The item's locked and hidden sets go with its old mesh.
    /// Refused, leaving the scene as it was, when a list has the
    /// wrong length or a value isn't finite.
    pub fn set_cloud(
        &mut self,
        item: Option<u64>,
        points: Vec<[f64; 3]>,
        rotations: Option<Vec<[f64; 3]>>,
        scales: Option<Vec<[f64; 3]>>,
    ) -> Result<()> {
        let id = mesh_item(self, item)?;
        for (name, list) in [("rotations", &rotations), ("scales", &scales)] {
            if let Some(list) = list
                && list.len() != points.len()
            {
                return Err(format!(
                    "{} {name} for {} points: give one per point",
                    list.len(),
                    points.len()
                ));
            }
        }
        let places: Vec<Transform> = points
            .iter()
            .enumerate()
            .map(|(i, p)| Transform {
                translation: DVec3::from_array(*p),
                rotation: rotations
                    .as_ref()
                    .map_or(DVec3::ZERO, |r| DVec3::from_array(r[i])),
                scale: scales
                    .as_ref()
                    .map_or(DVec3::ONE, |s| DVec3::from_array(s[i])),
                ..Default::default()
            })
            .collect();
        let mesh = replicator::cloud(&places);
        mesh.validate()?;
        self.anim_step("Set Point Cloud", move |e| {
            let i = e.scene.item_mut(id).expect("checked");
            i.mesh = MeshSlot::from(mesh);
            // A new mesh: lock and hide numbered the old elements, and
            // kept they made the scene unsaveable (#1517).
            i.elements = Default::default();
            if e.scene.selection.item == Some(id) {
                let s = &mut e.scene.selection;
                s.vertices.clear();
                s.edges.clear();
                s.faces.clear();
            }
            Ok(true)
        })
    }
}

/// Per-point [x, y, z] values, or a single number per point (a uniform
/// scale), for `key`.
fn vectors_arg(a: &Map<String, Value>, key: &str) -> Result<Option<Vec<[f64; 3]>>> {
    let Some(v) = a.get(key).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let list = v
        .as_array()
        .ok_or_else(|| format!("{key} is a list, one [x, y, z] per point"))?;
    let uniform = key == "scales";
    list.iter()
        .map(|x| {
            let bad = || format!("{key}: {x} isn't [x, y, z] (finite numbers)");
            let v = match (x.as_f64(), x.as_array()) {
                (Some(n), _) if uniform => [n; 3],
                (_, Some(c)) if c.len() == 3 => {
                    let n = |i: usize| c[i].as_f64().ok_or_else(bad);
                    [n(0)?, n(1)?, n(2)?]
                }
                _ => return Err(bad()),
            };
            if v.iter().all(|c| c.is_finite()) {
                Ok(v)
            } else {
                Err(bad())
            }
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// `operandi.cloud.set item? points rotations? scales?` (registry handler).
pub fn run(e: &mut Editor, _name: &str, a: &Map<String, Value>) -> Result<Option<crate::Command>> {
    let item = match a.get("item") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().ok_or("item is an item id")?),
    };
    let points = points_arg(a.get("points").ok_or("points is required")?)?;
    let rotations = vectors_arg(a, "rotations")?;
    let scales = vectors_arg(a, "scales")?;
    e.set_cloud(item, points, rotations, scales)?;
    Ok(None)
}
