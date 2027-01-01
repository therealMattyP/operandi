//! LXO import of the deformers that stand between Mesh Operations (LMO-20,
//! LMO-21): a Push, and a Bend, which the file saves as two items: the bend
//! itself, and the influence that is on the mesh and has the row in the
//! list. Both become deformer steps; the bend's settings and place go on
//! the step's effector item.
//!
//! Morph Influences come in through `morph_influence_import.rs`, joints
//! through `rig_import.rs`. What wasn't measured (an influence on part of
//! the mesh, two deformers on one influence, a falloff on any of them)
//! comes in switched off and is named in the report.
use super::Report;
use super::mesh_op_falloff_import::{LOST, Source, core_row, is_falloff};
use super::phase1::RawItem;
use crate::Scene;
use crate::animation::ChannelKey;
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshop_bend::BEND_ID;
use crate::meshops::meshop_effector::{adopt_effector, effector_of};
use crate::meshops::meshop_effector_settings::{CHANNEL_PREFIX, ENABLE_KEY, flush, write_setting};
use crate::meshops::meshop_push_influence::PUSH_INFLUENCE_ID;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;

/// The link from a deformer to its mesh or its influence.
const ON: &str = "deformers";
const PUSH: &str = "deform.push";
const BEND: &str = "deform.bend";
const INFLUENCE: &str = "genInfluence";
/// The bend's settings: the file's name and the effector's.
const BEND_SETTINGS: [(&str, &str); 3] = [
    ("bendAngle", "angle"),
    ("bendRadius", "radius"),
    ("length", "length"),
];

/// Whether `influence` is a bend's, not a joint's.
pub(super) fn bends(items: &BTreeMap<u32, RawItem>, influence: u32) -> bool {
    items
        .values()
        .any(|i| i.kind == BEND && i.link(ON) == Some(influence))
}

/// Takes the influences that are a bend's, not a joint's, out of `items`.
pub(super) fn take_bends(items: &mut BTreeMap<u32, RawItem>) -> Vec<(u32, RawItem)> {
    let bends = items.values().filter(|i| i.kind == BEND);
    let influences: Vec<u32> = bends.filter_map(|i| i.link(ON)).collect();
    let bent = |id: &u32| items.get(id).is_some_and(|i| i.kind == "genInfluence");
    let influences: Vec<u32> = influences.into_iter().filter(bent).collect();
    influences
        .into_iter()
        .filter_map(|id| items.remove_entry(&id))
        .collect()
}

/// The deformer steps made.
#[derive(Default)]
pub(super) struct Deformers {
    /// By the item that has the row in the list.
    pub(super) steps: BTreeMap<u32, (u64, u64)>,
    /// The bends' effector items here, and whether each stands where the
    /// file's transform puts it (it left no parent behind).
    bends: BTreeMap<u32, (u64, bool)>,
}

impl Deformers {
    /// Whether `item` is one of them, or part of one.
    pub(super) fn has(&self, item: u32) -> bool {
        self.steps.contains_key(&item) || self.bends.contains_key(&item)
    }

    /// Where a key on item `modo`'s channel `name` goes.
    pub(super) fn channel(
        &self,
        items: &BTreeMap<u32, RawItem>,
        modo: u32,
        name: &str,
    ) -> Option<ChannelKey> {
        if let Some((bend, _)) = self.bends.get(&modo) {
            let (_, here) = BEND_SETTINGS.iter().find(|(there, _)| *there == name)?;
            return Some(ChannelKey::new(*bend, &format!("{CHANNEL_PREFIX}{here}")));
        }
        if let Some((mesh, op)) = self.steps.get(&modo) {
            return (name == "distance").then(|| ChannelKey::new(*mesh, &format!("op{op}.{name}")));
        }
        let (bend, in_place) = self.bends.get(&core_row(items, modo, name)?)?;
        in_place.then(|| ChannelKey::new(*bend, name))
    }
}

/// Makes the steps, at the end of each mesh's stack: the list's order is
/// restored afterwards.
pub(super) fn create(scene: &mut Scene, source: &Source<'_>, report: &mut Report) -> Deformers {
    let mut made = Deformers::default();
    let mut found: Vec<&RawItem> = source.items.values().collect();
    found.retain(|i| i.kind == PUSH || (i.kind == INFLUENCE && bends(source.items, i.id)));
    found.sort_by_key(|i| i.order);
    for row in found {
        let mesh = row.link(ON).map(|on| u64::from(on) + 1);
        let Some(mesh) = mesh.filter(|m| scene.item(*m).is_some_and(|i| i.is_mesh())) else {
            continue;
        };
        let held = if row.kind == PUSH {
            push(scene, source, row, mesh, &mut made)
        } else {
            bend(scene, source, row, mesh, &mut made)
        };
        let shaped = |i: &RawItem| {
            is_falloff(&i.kind)
                && i.links
                    .iter()
                    .any(|(_, to, _)| made.has(*to) || *to == row.id)
        };
        let held = held.or(source
            .items
            .values()
            .any(shaped)
            .then_some("with a falloff"));
        if let Some(why) = held {
            report.omit(format!(
                "deformers {why} (their steps come in switched off)"
            ));
            if let Some(&(mesh, op)) = made.steps.get(&row.id)
                && let Some(step) = step(scene, mesh, op)
            {
                step.enabled = false;
            }
        }
    }
    if !made.steps.is_empty() {
        let count = made.steps.len();
        let note = format!("{count} Push and Bend deformers imported into Mesh Stacks");
        report.notes.push(note);
    }
    made
}

fn step(scene: &mut Scene, mesh: u64, op: u64) -> Option<&mut MeshOp> {
    let stack = scene.item_mut(mesh)?.mesh_stack.as_mut()?;
    stack.ops.iter_mut().find(|o| o.id == op)
}

/// Adds a step of type `kind` for `row`, named after `named`.
fn add(
    scene: &mut Scene,
    made: &mut Deformers,
    (row, named, mesh): (&RawItem, &RawItem, u64),
    (kind, values): (&str, &Map<String, Json>),
) -> Result<u64, &'static str> {
    let kind = OpKind::new(kind).and_then(|k| k.with_values(values));
    let kind = kind.map_err(|_| LOST)?;
    let item = scene.item_mut(mesh).ok_or(LOST)?;
    let stack = item.mesh_stack.get_or_insert_default();
    let id = stack.next_id;
    stack.next_id += 1;
    stack.ops.push(MeshOp {
        name: Some(named.label()).filter(|n| !n.is_empty()),
        id,
        enabled: true,
        kind,
        selection: vec![],
        falloffs: vec![],
        stash: None,
        unplugged: false,
        past_end: false,
    });
    made.steps.insert(row.id, (mesh, id));
    Ok(id)
}

/// A Push. Returns why it can't do what it does in the file, if so.
fn push(
    scene: &mut Scene,
    source: &Source<'_>,
    row: &RawItem,
    mesh: u64,
    made: &mut Deformers,
) -> Option<&'static str> {
    let Some(distance) = source.number(row, "distance", 0.) else {
        return Some(LOST);
    };
    let values = Map::from_iter([("distance".to_owned(), json!(distance))]);
    let op = match add(scene, made, (row, row, mesh), (PUSH_INFLUENCE_ID, &values)) {
        Ok(op) => op,
        Err(why) => return Some(why),
    };
    step(scene, mesh, op)?.enabled = source.is_on(row);
    None
}

/// The Bend on influence `row`, the same.
fn bend(
    scene: &mut Scene,
    source: &Source<'_>,
    row: &RawItem,
    mesh: u64,
    made: &mut Deformers,
) -> Option<&'static str> {
    let on_it = |i: &&RawItem| {
        !is_falloff(&i.kind) && i.links.iter().any(|(g, to, _)| g == ON && *to == row.id)
    };
    let on_it: Vec<&RawItem> = source.items.values().filter(on_it).collect();
    let bend = *on_it.iter().find(|i| i.kind == BEND)?;
    let result = bend_step(scene, source, (row, bend, mesh), made);
    if on_it.len() > 1 {
        return Some("that share an influence");
    }
    if source.text(row, "type", "all").as_deref() != Some("all") {
        return Some("that move only part of the mesh");
    }
    result.err()
}

fn bend_step(
    scene: &mut Scene,
    source: &Source<'_>,
    (row, bend, mesh): (&RawItem, &RawItem, u64),
    made: &mut Deformers,
) -> Result<(), &'static str> {
    let axis = source.number(bend, "bendAxis", 1.).ok_or(LOST)?;
    let axis = (0..3u32).find(|a| f64::from(*a) == axis).ok_or(LOST)?;
    let by_length = source.number(bend, "useLength", 1.).ok_or(LOST)? != 0.;
    let mut values = Map::from_iter([
        ("axis".to_owned(), json!(axis)),
        ("useLength".to_owned(), json!(by_length)),
    ]);
    for (there, here) in BEND_SETTINGS {
        let start = f64::from(u8::from(there != "bendAngle"));
        let value = source.number(bend, there, start).ok_or(LOST)?;
        values.insert(here.to_owned(), json!(value));
    }
    let op = add(scene, made, (row, bend, mesh), (BEND_ID, &values))?;
    adopt_effector(scene, mesh, op).map_err(|_| LOST)?;
    flush(scene, mesh, op).map_err(|_| LOST)?;
    let step = step(scene, mesh, op).ok_or(LOST)?;
    step.enabled = source.is_on(row);
    let effector = effector_of(&step.kind).ok_or(LOST)?;
    let (place, moved) = source.place(scene, bend)?;
    let item = scene.item_mut(effector).ok_or(LOST)?;
    if !bend.label().is_empty() {
        item.name = bend.label();
    }
    item.parent = None;
    item.transform = place.clone();
    if let Some(settings) = item.common.effector.as_deref_mut() {
        settings.rest = place;
    }
    made.bends.insert(bend.id, (effector, !moved));
    // Both switches count (LMO-21): the influence's is the step's.
    if !source.is_on(bend) {
        write_setting(scene, effector, ENABLE_KEY, 0.).map_err(|_| LOST)?;
    }
    Ok(())
}
