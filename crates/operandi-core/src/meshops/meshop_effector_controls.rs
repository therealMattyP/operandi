//! Control locators of an effector (MFP-05): Lattice adds a grid of
//! plain locators, children of its Lattice Effector, each moved with the
//! ordinary item tools. The step lists them in its `controls` value; the
//! scene reads give each one's place in the effector's own space, so the
//! effector's Deformation Mode and frame apply to them too.
use crate::meshops::meshop_effector;
use crate::{Result, Scene};
use glam::DVec3;

/// The value naming a step's control locators, in their order.
pub const CONTROLS_KEY: &str = "controls";

/// The control locators step values `values` list (none when it has none).
pub fn controls_of(values: &serde_json::Value) -> Vec<u64> {
    values
        .get(CONTROLS_KEY)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(|v| v.as_u64().unwrap_or(0)).collect())
        .unwrap_or_default()
}

/// For each control locator `values` list: its place in the space of
/// `effector`, as three numbers (NaN when it or the effector is gone).
pub fn control_reads(scene: &Scene, effector: u64, values: &serde_json::Value) -> Vec<f64> {
    let controls = controls_of(values);
    let into = scene
        .world_matrix(effector)
        .ok()
        .map(|m| m.inverse())
        .filter(|m| m.is_finite());
    controls
        .iter()
        .flat_map(|&c| {
            let at = into
                .zip(scene.world_matrix(c).ok().filter(|_| c != 0))
                .map(|(into, world)| (into * world).w_axis.truncate())
                .filter(|p| p.is_finite());
            match at {
                Some(p) => [p.x, p.y, p.z],
                None => [f64::NAN; 3],
            }
        })
        .collect()
}

/// The control places [`control_reads`] measured, in the effector's space;
/// `None` for one that is gone.
pub fn controls_from_reads(r: &[f64]) -> Vec<Option<DVec3>> {
    r.as_chunks::<3>()
        .0
        .iter()
        .map(|&[x, y, z]| {
            let p = DVec3::new(x, y, z);
            p.is_finite().then_some(p)
        })
        .collect()
}

/// What follows the effector's own reads in a step's reads (its control
/// places).
pub fn after_effector(r: &[f64]) -> &[f64] {
    &r[meshop_effector::reads_len(r).min(r.len())..]
}

impl Scene {
    /// Adds a plain locator named after `base` under `effector` at each
    /// of `places` (in the effector's space), listed after it in order.
    /// Returns their ids.
    pub fn add_control_locators(
        &mut self,
        effector: u64,
        base: &str,
        places: &[DVec3],
    ) -> Result<Vec<u64>> {
        let mut ids = Vec::with_capacity(places.len());
        let mut after = effector;
        for &p in places {
            let id = self.add_locator_kind(crate::locator::LocatorKind::Plain, base)?;
            let item = self.item_mut(id).ok_or("Missing new control locator")?;
            item.parent = Some(effector);
            item.transform.translation = p;
            self.place_after(after, id);
            after = id;
            ids.push(id);
        }
        Ok(ids)
    }
}
