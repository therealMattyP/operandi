//! Morph Influence as a Mesh Stack deformer
//! (`deform.morphInfluence.item`, Operandi's own id): moves each point by
//! its offset in a morph map, times Strength, so a morph target can be
//! dialled in partway (or past 100%) in the stack.
//!
//! SPEC-MORPH-INFLUENCE (MIF-01..32, MRF-50..55): Enable (on), Morph Map,
//! Strength (100 %, any value) and Use Local Transforms (off). Relative:
//! point + Strength × offset; absolute: a blend from the base toward the
//! map's positions; points the map doesn't list don't move. Enable off or
//! a map the mesh doesn't have: no effect and no error (MIF-03). Use Local
//! Transforms is kept but evaluates as off until measured (MIF-Q02).
//! Strength and Enable are channels (`op<id>.strength`), so they key like
//! any other (MIF-10).
use crate::meshop_deformer_common::FOLDER;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::time_tick::Tick;
use crate::{Mesh, Result, Scene};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MORPH_INFLUENCE_ID: &str = "deform.morphInfluence.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MorphInfluenceOp {
    /// Off: no effect (MIF-03). Older files have no value: on.
    #[serde(default = "on")]
    pub enable: bool,
    pub map_name: String,
    /// Can go past 1 or below 0, unlike the other deformers' Strength.
    pub strength: f64,
    /// Kept, saved and imported; evaluates as off until measured (MIF-Q02).
    #[serde(default)]
    pub use_local: bool,
}
fn on() -> bool {
    true
}
impl Default for MorphInfluenceOp {
    fn default() -> Self {
        Self {
            enable: true,
            // Provisional (MIF-Q01): the starting map when none is picked.
            map_name: "Morph".into(),
            strength: 1.,
            use_local: false,
        }
    }
}
impl TypedOp for MorphInfluenceOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        // The same sums as a run of them (morph_run.rs): only the points
        // the map lists are visited, and a missing map or Enable off is no
        // effect (MIF-03).
        crate::meshops::morph_run::add_one(ctx.input, self)
    }
}

impl crate::mesh_stack::MeshStack {
    /// Create a strength channel on a new row, before or after existing deformers.
    pub(crate) fn insert_morph_influence(
        &mut self,
        map_name: &str,
        strength: f64,
        label: String,
        before: bool,
    ) -> Result<u64> {
        let op = MorphInfluenceOp {
            map_name: map_name.into(),
            strength,
            ..Default::default()
        };
        self.insert_morph_influence_op(&op, label, before)
    }

    /// A new Morph Influence row with `op`'s settings, first or last.
    pub fn insert_morph_influence_op(
        &mut self,
        op: &MorphInfluenceOp,
        label: String,
        before: bool,
    ) -> Result<u64> {
        let serde_json::Value::Object(values) =
            serde_json::to_value(op).map_err(|e| e.to_string())?
        else {
            return Err("Morph Influence settings".into());
        };
        let kind = crate::mesh_stack::OpKind::new(MORPH_INFLUENCE_ID)?.with_values(&values)?;
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("Mesh Stack ID limit reached")?;
        let row = if before { 0 } else { self.ops.len() };
        self.ops.insert(
            row,
            crate::mesh_stack::MeshOp {
                name: Some(label),
                id,
                enabled: true,
                kind,
                selection: vec![],
                falloffs: vec![],
                stash: None,
                unplugged: false,
            },
        );
        Ok(id)
    }
}

impl crate::mesh_stack::OpKind {
    pub(crate) fn is_morph_influence(&self) -> bool {
        self.type_id() == MORPH_INFLUENCE_ID
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<MorphInfluenceOp>::new(
            MORPH_INFLUENCE_ID,
            "Morph Influence",
            FOLDER,
            true,
            vec![
                Field::new("enable", "Enable", FieldKind::Check),
                Field::new("mapName", "Morph Map", FieldKind::Text),
                crate::meshop_deformer_common::strength(),
                Field::new("useLocal", "Use Local Transforms", FieldKind::Check),
            ],
        ),
    )])
}

/// A new Morph Influence's Morph Map: the first picked morph (MIF-01).
/// With none picked it keeps its default (provisional, MIF-Q01).
pub(crate) fn use_picked(type_id: &str, values: &mut serde_json::Value, picked: &[String]) {
    if type_id == MORPH_INFLUENCE_ID
        && let Some(map) = picked.first()
        && let Some(v) = values.as_object_mut()
    {
        v.insert("mapName".into(), map.as_str().into());
    }
}

/// One Morph Influence on a mesh, read at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct MorphInfluence {
    /// Its Mesh Stack op id (channels are `op<id>.strength`, `op<id>.enable`).
    pub op: u64,
    pub label: Option<String>,
    pub settings: MorphInfluenceOp,
}

/// The Morph Influences in mesh item `item`'s Mesh Stack, in stack order,
/// with Strength and Enable read from their keys at `time` when keyed.
/// `map` keeps only those driving that morph map.
pub fn morph_influences(
    scene: &Scene,
    item: u64,
    map: Option<&str>,
    time: Tick,
) -> Vec<MorphInfluence> {
    let Some(stack) = scene.item(item).and_then(|i| i.mesh_stack.as_ref()) else {
        return Vec::new();
    };
    let keyed = |op: u64, name: &str| {
        let key = crate::animation::ChannelKey::new(item, &format!("op{op}.{name}"));
        (scene.animation.channels.get(&key)).map(|c| c.curve.value_at(time))
    };
    (stack.ops.iter())
        .filter(|op| op.kind.is_morph_influence())
        .filter_map(|op| {
            let mut settings = settings_of(&op.kind.values());
            if map.is_some_and(|m| m != settings.map_name) {
                return None;
            }
            if let Some(v) = keyed(op.id, "strength") {
                settings.strength = v;
            }
            if let Some(v) = keyed(op.id, "enable") {
                settings.enable = v >= 0.5;
            }
            Some(MorphInfluence {
                op: op.id,
                label: op.name.clone(),
                settings,
            })
        })
        .collect()
}

/// An op's stored values as settings (the deformer's own Influence keys
/// sit beside them, so this reads only its four).
fn settings_of(values: &serde_json::Value) -> MorphInfluenceOp {
    let d = MorphInfluenceOp::default();
    let flag = |k: &str, or: bool| {
        values
            .get(k)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(or)
    };
    MorphInfluenceOp {
        enable: flag("enable", d.enable),
        map_name: (values.get("mapName").and_then(serde_json::Value::as_str))
            .map_or(d.map_name, str::to_owned),
        strength: (values.get("strength").and_then(serde_json::Value::as_f64))
            .unwrap_or(d.strength),
        use_local: flag("useLocal", d.use_local),
    }
}

/// Adds a Morph Influence to the end of mesh item `item`'s Mesh Stack,
/// named `label` (default: its map's name, MIF-01), with keys on Strength
/// and Enable (`(time, value)`, Enable 1 = on). Returns its op id. Not an
/// undo step: importers call it while building a scene.
pub fn add_morph_influence(
    scene: &mut Scene,
    item: u64,
    settings: &MorphInfluenceOp,
    label: Option<String>,
    strength_keys: &[(Tick, f64)],
    enable_keys: &[(Tick, f64)],
) -> Result<u64> {
    let mesh = scene
        .item_mut(item)
        .ok_or("No mesh item for the Morph Influence")?;
    let label = label.unwrap_or_else(|| settings.map_name.clone());
    let op = (mesh.mesh_stack.get_or_insert_with(Default::default))
        .insert_morph_influence_op(settings, label, false)?;
    for (name, keys, rest) in [
        ("strength", strength_keys, settings.strength),
        ("enable", enable_keys, f64::from(u8::from(settings.enable))),
    ] {
        if keys.is_empty() {
            continue;
        }
        let mut curve = crate::anim_curve::Curve::default();
        for &(t, v) in keys {
            curve.set(t, v);
        }
        let key = crate::animation::ChannelKey::new(item, &format!("op{op}.{name}"));
        (scene.animation.channels).insert(key, crate::animation::AnimChannel { curve, rest });
    }
    Ok(op)
}
