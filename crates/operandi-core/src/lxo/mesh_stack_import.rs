//! LXO import of Mesh Operations (spec lxo-mesh-operations, LMO-xx): each
//! operation item linked (`deformers`) to an imported mesh becomes a step
//! of that mesh's Mesh Stack, in the order of the file's list (LMO-02), with
//! its name, its eye, its settings and the meshes it reads. The file's mesh
//! is the Base Mesh (LMO-04), so the stack runs once the scene is open.
//!
//! Most operations have the same type id and setting names here as in the
//! file; the tables below hold what differs, `mesh_op_words.rs` the
//! choices. Some are saved as several items (an Array is a grid generator
//! and a clone effector): [`RECIPES`]. What can't come in is counted by
//! name in the report, never dropped silently. A step that loses the
//! selection or falloff that held it back comes in switched off, so it
//! doesn't change the whole mesh.
use super::actions::PLACEHOLDER;
use super::mesh_op_deformer_import::{self, Deformers};
use super::mesh_op_falloff_import::{self, Falloffs};
use super::mesh_op_list_import::{self, PLACES, Places};
use super::mesh_op_selection_import::{self, File, Selection};
use super::mesh_op_words::{from_number, from_word};
use super::morph_influence_import::{self, MorphOps};
use super::phase1::{Extras, RawItem, Value};
use super::{Control, Report, Result};
use crate::Scene;
use crate::animation::ChannelKey;
use crate::curve_ops::{KEEP, REMOVE};
use crate::merge_sources::{BASE_MESH, FINISHED, MESH_LAYER_KEY, MeshLayer};
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshop_types::{Field, FieldKind, OpDef, op_def};
use crate::meshops::meshop_bevel_profile::{POLYGON_BEVEL, PROFILE_CURVE};
use crate::meshops::meshop_loop_slice::LOOP_SLICE;
use serde_json::{Map, Value as Json, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The link from an operation to the mesh it works on (LMO-01).
const ON_MESH: &str = "deformers";
/// The link from an operation, deformer or folder to what lists it, with
/// its row there: row 0 is the top and runs last (LMO-02).
const IN_LIST: &str = "deformTree";
/// A folder in the list (LMO-30).
const FOLDER: &str = "deformFolder";
/// A Normalizing Folder: it averages the deformers in it, and only those
/// follow its switch (LMO-37).
const NORMALIZING: &str = "deformGroup";
/// The link from a generator (or a falloff) to the step it feeds.
const TOOL: &str = "tool";
/// The link from a selection operation to the step it is for.
const SELECTION: &str = "selops";
/// The link from a Select by Previous Operation to the step it reads.
pub(super) const PREVIOUS: &str = "previous.selop.graph";
const MERGE_MESHES: &str = "pmodel.meshmerge";
/// The link from a mesh or a group to the Merge Meshes that reads it.
const MERGE_GRAPH: &str = "pmodel.meshmerge.graph";
/// The links from an item group to its members, in their order.
const MEMBERS: &str = "itemGroups";
const CLONE: &str = "effector.clone.item";
/// The link from a mesh to the clone that copies it (LMO-119).
const COPIED: &str = "clone.graph";
const WORLD: &str = "useWorldXfrm";
/// How far from no move, turn or scale still counts as none.
const STILL: f64 = 1e-6;
const BRIDGE: &str = "edge.bridge.item";
const SLICE: &str = "poly.knife.item";
const RADIAL_SWEEP: &str = "radial.sweep.item";
const CURVE_EXTRUDE: &str = "curve.extrude.item";
/// Path Type's place for a path of straight lines.
const PEN_PATH: u32 = 3;
/// The item that gives a bevel a profile. It does nothing on any other
/// step, an Edge Bevel included (LMO-111).
const PROFILE: &str = "pmodel.profileGenCurve";
/// Merge Hierarchy is an item tag, not a setting (MMS-60).
const HIERARCHY_TAG: &str = "mmHY";
/// `selectionType`'s number is a four-letter code (LMO-08).
const POLYGONS: f64 = 0x504f_4c59 as f64;

/// The operations saved as several items: Operandi's step, the effector
/// that is on the mesh, and the generators linked to it by [`TOOL`].
#[rustfmt::skip]
const RECIPES: &[(&str, &str, &[&str])] = &[
    ("array.clone.item", CLONE, &["pmodel.array"]),
    ("mirror.clone.item", CLONE, &["pmodel.mirror"]),
    ("linear.clone.item", CLONE, &["pmodel.linear"]),
    ("radial.array.item", CLONE, &["pmodel.helix"]),
    ("scatter.clone.item", CLONE, &["pmodel.scatter"]),
    ("curve.clone.item", CLONE, &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    ("pen.clone.item", CLONE, &["pmodel.penGen"]),
    (RADIAL_SWEEP, "effector.sweep.item", &["pmodel.helix"]),
    (CURVE_EXTRUDE, "effector.sweep.item", &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    (CURVE_EXTRUDE, "effector.sweep.item", &["pmodel.penGen"]),
    ("curve.slice.item", "effector.cutter.item", &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    ("pen.slice.item", "effector.cutter.item", &["pmodel.penGen"]),
    (POLYGON_BEVEL, POLYGON_BEVEL, &[PROFILE]),
    ("prim.slice.item", "effector.cutter.item", &["content.preset.item", "gen.primitive.item"]),
];

/// The links that name the meshes a step reads, stored on those meshes:
/// the step (or the generator in it), the link's name, and the setting it
/// fills here.
#[rustfmt::skip]
const SOURCES: &[(&str, &str, &str)] = &[
    ("boolean.meshop.item", "boolean.graph", "driver"),
    ("solidDrill.meshop.item", "solidDrill.graph", "driver"),
    ("axisDrill.meshop.item", "axisDrill.graph", "driver"),
    (MERGE_MESHES, MERGE_GRAPH, "sources"),
    (CLONE, COPIED, "sources"),
    ("surfaceConstraint.meshop.item", "surfaceConstraint.graph", "surface"),
    ("uvtransform", "uvtransform.graph", "target"),
    ("laceGeom", "laceGeom.graph", "guide"),
    ("curve.rebuildSpan", "curve.rebuildSpan.graph", "alignmentMesh"),
    (PROFILE, "pmodel.profileGenCurve.curvegraph", PROFILE_CURVE),
    ("pmodel.pathGenCurve", "pmodel.pathGenCurve.curvegraph", "curveItem"),
    ("pmodel.penGen", "pmodel.penGen.graph", "curveItem"),
];

/// Settings that only say how the reference draws an operation's handles
/// or which one it edits next.
#[rustfmt::skip]
const DISPLAY_ONLY: &[&str] = &[
    "handleMode", "showCorner", "showPart", "showShape", "showRotate", "showHandle",
    "sx", "sy", "sw", "edit", "curr", "newSel", "drawSliced", "preview",
    "handleId", "handleLineWidth", "alpha1", "alpha2", "alphaN",
];

/// Settings that work without a row of their own here.
#[rustfmt::skip]
const UNSEEN: &[(&str, &str)] = &[
    ("array.clone.item", "jitX"), ("array.clone.item", "jitY"), ("array.clone.item", "jitZ"),
    ("array.clone.item", "angH"), ("array.clone.item", "angB"),
    ("array.clone.item", "sclX"), ("array.clone.item", "sclY"), ("array.clone.item", "sclZ"),
];

/// A setting that changes nothing in the reference: how a Push reads its
/// falloff (LMO-90).
const NO_EFFECT: (&str, &str) = ("xfrm.push.item", WORLD);

/// The steps made, by the Modo items' reference IDs.
#[derive(Default)]
pub(super) struct Steps {
    pub(super) morphs: MorphOps,
    /// (mesh item, Mesh Stack op id); every item of a step saved as
    /// several has an entry.
    ops: BTreeMap<u32, (u64, u64)>,
    falloffs: Falloffs,
    deformers: Deformers,
}

impl Steps {
    /// Every deformer step, by the item that has its row in the list.
    fn deformed(&self) -> impl Iterator<Item = (&u32, &(u64, u64))> {
        self.morphs.iter().chain(&self.deformers.steps)
    }

    /// Where a key on Modo item `modo`'s channel `name` goes, when that
    /// item is (part of) an imported step or a falloff on one.
    pub(super) fn channel(
        &self,
        items: &BTreeMap<u32, RawItem>,
        modo: u32,
        name: &str,
    ) -> Option<ChannelKey> {
        let step = self.ops.get(&modo).filter(|_| name != "level");
        step.map(|(mesh, op)| ChannelKey::new(*mesh, &format!("op{op}.{}", here(name))))
            .or_else(|| morph_influence_import::channel(&self.morphs, modo, name))
            .or_else(|| self.falloffs.channel(items, modo, name))
            .or_else(|| self.deformers.channel(items, modo, name))
    }
}

/// A link into an item: its name, the item it comes from and its number.
type Incoming<'a> = BTreeMap<u32, Vec<(&'a str, u32, u32)>>;

/// Whether items of type `kind` are Mesh Operations or part of one, which
/// this module brings in or reports.
pub(super) fn handled(kind: &str) -> bool {
    is_step(kind) || kind == FOLDER || mesh_op_list_import::makes_list(kind)
}

/// Whether items of type `kind` become a step, alone or with others.
fn is_step(kind: &str) -> bool {
    let part = |(_, effector, generators): &(&str, &str, &[&str])| {
        *effector == kind || generators.contains(&kind)
    };
    op_def(kind).is_some() || RECIPES.iter().any(part)
}

/// Whether an item of type `kind` on a mesh deforms it instead of being a
/// Mesh Operation.
fn deforms(kind: &str) -> bool {
    super::rig_import::handled(kind)
        || kind.starts_with("deform")
        || matches!(kind, "locator" | "locdeform" | "softLag" | "itemInfluence")
}

/// Whether `item` runs as a step of its mesh's stack.
fn runs(items: &BTreeMap<u32, RawItem>, item: &RawItem) -> bool {
    match &*item.kind {
        "deform.push" | morph_influence_import::KIND => true,
        "genInfluence" => mesh_op_deformer_import::bends(items, item.id),
        kind => !deforms(kind),
    }
}

/// Whether an item of type `kind` is a deformer nothing here reads yet
/// (docs/questions/lxo-mesh-operations.md).
fn lost_deformer(kind: &str) -> bool {
    deforms(kind) && !super::rig_import::handled(kind) && !matches!(kind, "locator" | FOLDER)
}

/// Operandi's name for setting `name`.
fn here(name: &str) -> &str {
    match name {
        "segs" | "level" => "segments",
        "curveCage" => "cage",
        _ => name,
    }
}

fn oid(id: u32) -> u64 {
    u64::from(id) + 1
}

/// Working memory charged for one step: the operations with the most
/// settings hold about this much, however short their record is.
const STEP_COST: usize = 8 * 1024;

/// Charges for the steps [`create`] will make, before it makes them.
pub(super) fn charge(items: &BTreeMap<u32, RawItem>, c: &mut Control<'_>) -> Result<()> {
    let on_a_mesh = |i: &&RawItem| !deforms(&i.kind) && i.link(ON_MESH).is_some();
    let steps = items.values().filter(on_a_mesh).count();
    c.charge(steps.saturating_mul(STEP_COST))
}

/// Makes the Mesh Stacks of the imported meshes, Morph Influences last.
pub(super) fn create(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    report: &mut Report,
) -> Steps {
    let mut incoming = Incoming::new();
    for item in items.values() {
        for (graph, target, number) in &item.links {
            let to = incoming.entry(*target).or_default();
            to.push((graph, item.id, *number));
        }
    }
    let list = List::new(items, extras);
    let mut found: Vec<(u32, usize, &RawItem)> = Vec::new();
    for item in items.values().filter(|i| !deforms(&i.kind)) {
        if let Some(mesh) = item.link(ON_MESH) {
            found.push((mesh, list.turn(item), item));
        }
    }
    found.sort_by(|a, b| (a.0, &a.1, a.2.order).cmp(&(b.0, &b.1, b.2.order)));
    let mut steps = Steps::default();
    let mut numbered = Vec::new();
    // On in the file, but without the effect here.
    let mut lost = BTreeSet::new();
    let mut made = 0usize;
    for (on, _, item) in found {
        let mesh = oid(on);
        if !scene.item(mesh).is_some_and(|i| i.is_mesh()) {
            continue;
        }
        let step = Step::read(item, items, &incoming);
        let mut op = step.build(scene, (mesh, items), extras, report);
        let file = File {
            extras,
            made: &steps.ops,
            mesh,
            gaps: extras.gaps.contains(&on),
        };
        let picks = step.select(&mut op, scene, &file, report);
        let source = mesh_op_falloff_import::Source { items, extras };
        step.shape(&mut op, scene, &source, &mut steps.falloffs, report);
        let spot = list.spot(item);
        op.enabled &= !spot.off;
        if spot.unmeasured {
            op.enabled = false;
            report.omit(
                "mesh operations in a container Operandi doesn't read (switched off: check \
                 their place in the Mesh Stack)",
            );
        }
        let Some(target) = scene.item_mut(mesh) else {
            continue;
        };
        let stack = target.mesh_stack.get_or_insert_default();
        let id = stack.next_id;
        stack.next_id += 1;
        let on = !spot.off && !step.parts.iter().any(|part| is_off(part, extras));
        if on && (!op.enabled || op.kind.def().is_none()) {
            lost.insert((mesh, id));
        }
        stack.ops.push(MeshOp { id, ..op });
        numbered.extend(picks.numbered((mesh, id)));
        for part in &step.parts {
            steps.ops.insert(part.id, (mesh, id));
        }
        made += 1;
    }
    if made > 0 {
        let note = format!("{made} Mesh Operations imported into Mesh Stacks");
        report.notes.push(note);
        report.notes.extend(crate::mesh_stack::break_loops(scene));
    }
    let parts = items.values().filter(|i| is_step(&i.kind));
    // Where a profile does nothing, its step says so.
    let told = |i: &RawItem| i.kind == PROFILE && i.link(TOOL).is_some();
    for loose in parts.filter(|i| !steps.ops.contains_key(&i.id) && !told(i)) {
        report.omit(format!(
            "“{}” items that aren't on an imported mesh",
            loose.kind
        ));
    }
    steps.morphs = morph_influence_import::create(scene, items, report);
    let source = mesh_op_falloff_import::Source { items, extras };
    steps.deformers = mesh_op_deformer_import::create(scene, &source, report);
    let lost_too = |i: &&RawItem| lost_deformer(&i.kind) && !steps.deformers.has(i.id);
    for item in items.values().filter(lost_too) {
        report.omit(format!("“{}” deformers", item.kind));
    }
    list.report(&steps, extras, report);
    mesh_op_list_import::report(items, extras, report);
    list.merge(scene, &steps);
    mesh_layers(scene, items, &steps);
    mesh_op_selection_import::settle_numbers(scene, numbered, lost, report);
    steps
}

/// The file's list of operations, deformers and folders, in the order it
/// runs: the highest row first, going into each folder where it stands
/// (LMO-34). All meshes share it, so a mesh's own rows can have gaps
/// (LMO-03) and a folder can hold steps of several meshes (LMO-36).
struct List<'a> {
    items: &'a BTreeMap<u32, RawItem>,
    spots: BTreeMap<u32, Spot>,
    /// The meshes with several steps of which one isn't in the list.
    unordered: BTreeSet<u32>,
}

/// Where an item stands in the list.
#[derive(Clone, Copy)]
struct Spot {
    /// Its turn among everything in the list.
    place: usize,
    /// A folder above it is off, and so is it (LMO-35).
    off: bool,
    /// The same for a deformer, which a Normalizing Folder switches off too.
    deformer_off: bool,
    /// It is in a container nobody measured (LMO-Q09).
    unmeasured: bool,
}

/// A row while the list is sorted: its number, the item's place in the file
/// and the item.
type Row<'a> = (Reverse<u32>, usize, &'a RawItem);

/// What isn't in the list runs last.
const NOT_LISTED: Spot = Spot {
    place: usize::MAX,
    off: false,
    deformer_off: false,
    unmeasured: false,
};

impl<'a> List<'a> {
    fn new(items: &'a BTreeMap<u32, RawItem>, extras: &Extras) -> Self {
        let mut top = Vec::new();
        let mut inside: BTreeMap<u32, Vec<Row>> = BTreeMap::new();
        for item in items.values() {
            let Some((_, at, row)) = item.links.iter().find(|(graph, ..)| graph == IN_LIST) else {
                continue;
            };
            let entry = (Reverse(*row), item.order, item);
            let listed = |i: &&RawItem| i.kind != "scene" && i.link(IN_LIST).is_some();
            match items.get(at).filter(listed) {
                Some(_) => inside.entry(*at).or_default().push(entry),
                None => top.push(entry),
            }
        }
        for rows in inside.values_mut().chain([&mut top]) {
            // Last to run first: they are taken from the end.
            rows.sort_by_key(|(row, order, _)| Reverse((*row, *order)));
        }
        let mut spots = BTreeMap::new();
        let mut next: Vec<(&RawItem, Spot)> = Vec::new();
        next.extend(top.into_iter().map(|(.., item)| (item, NOT_LISTED)));
        while let Some((item, above)) = next.pop() {
            let place = spots.len();
            spots.insert(item.id, Spot { place, ..above });
            let Some(rows) = inside.remove(&item.id) else {
                continue;
            };
            let off = is_off(item, extras);
            let within = Spot {
                place,
                off: above.off || (off && item.kind == FOLDER),
                deformer_off: above.deformer_off || off,
                unmeasured: above.unmeasured || !matches!(&*item.kind, FOLDER | NORMALIZING),
            };
            next.extend(rows.into_iter().map(|(.., item)| (item, within)));
        }
        // Left over: folders that hold each other.
        for (.., item) in inside.into_values().flatten() {
            let unmeasured = true;
            let spot = Spot {
                unmeasured,
                ..NOT_LISTED
            };
            spots.insert(item.id, spot);
        }
        let mut on_mesh: BTreeMap<u32, (usize, bool)> = BTreeMap::new();
        for item in items.values().filter(|i| runs(items, i)) {
            let Some(mesh) = item.link(ON_MESH) else {
                continue;
            };
            let (steps, loose) = on_mesh.entry(mesh).or_default();
            *steps += 1;
            *loose |= item.link(IN_LIST).is_none();
        }
        on_mesh.retain(|_, (steps, loose)| *steps > 1 && *loose);
        Self {
            items,
            spots,
            unordered: on_mesh.into_keys().collect(),
        }
    }

    /// When `item` runs among its mesh's steps. Without the list's order
    /// the reference takes any (LMO-02b); here it is the order in which the
    /// steps were put on the mesh.
    fn turn(&self, item: &RawItem) -> usize {
        let on = item.links.iter().find(|(graph, ..)| graph == ON_MESH);
        match on {
            Some((_, mesh, number)) if self.unordered.contains(mesh) => *number as usize,
            _ => self.spot(item).place,
        }
    }

    fn spot(&self, item: &RawItem) -> Spot {
        self.spots.get(&item.id).copied().unwrap_or(NOT_LISTED)
    }

    /// Lists what of the list the Mesh Stack doesn't have.
    fn report(&self, steps: &Steps, extras: &Extras, report: &mut Report) {
        for _ in &self.unordered {
            report.omit(
                "the order of a mesh's operations, which this file doesn't hold (they run in \
                 the order they were made)",
            );
        }
        for folder in self.items.values().filter(|i| i.kind == FOLDER) {
            report.omit("Deform Folders (their steps come in without the folder)");
            let keyed = |l: &&super::actions::Layer| {
                let record = l.records.get(&folder.id).and_then(|r| r.get("enable"));
                record.is_some_and(|r| r.envelope.is_some())
            };
            if layers(extras).iter().any(keyed) {
                report.omit("keys on the switch of a Deform Folder");
            }
        }
        let normalizing = |id: &u32| {
            let at = self.items[id].link(IN_LIST)?;
            (self.items.get(&at)?.kind == NORMALIZING).then_some(at)
        };
        let around: BTreeSet<u32> = steps.ops.keys().filter_map(normalizing).collect();
        for _ in around {
            report.omit("Normalizing Folders (their mesh operations come in without the folder)");
        }
        let mut morphs: BTreeMap<u32, usize> = BTreeMap::new();
        for at in steps.deformed().map(|(id, _)| id).filter_map(normalizing) {
            *morphs.entry(at).or_default() += 1;
        }
        for _ in morphs.values().filter(|n| **n > 1) {
            report.omit("Normalizing Folders (their deformers add up instead of averaging)");
        }
    }

    /// Puts the deformers between the other steps (LMO-20). One whose
    /// place isn't measured stays at the end.
    fn merge(&self, scene: &mut Scene, steps: &Steps) {
        let mut places = BTreeMap::new();
        for (id, step) in steps.ops.iter().chain(steps.deformed()) {
            let item = &self.items[id];
            let spot = self.spot(item);
            // A generator has no row: its effector's counts.
            let deformer = !steps.ops.contains_key(id);
            if item.link(ON_MESH).is_some() && !(deformer && spot.unmeasured) {
                places.insert(*step, self.turn(item));
            }
        }
        let place = |step| places.get(&step).copied().unwrap_or(usize::MAX);
        let meshes: BTreeSet<u64> = steps.deformed().map(|(_, (mesh, _))| *mesh).collect();
        for mesh in meshes {
            if let Some(stack) = scene.item_mut(mesh).and_then(|i| i.mesh_stack.as_mut()) {
                stack.ops.sort_by_key(|op| place((mesh, op.id)));
            }
        }
        for (id, (mesh, op)) in steps.deformed() {
            if !self.spot(&self.items[id]).deformer_off {
                continue;
            }
            let stack = scene.item_mut(*mesh).and_then(|i| i.mesh_stack.as_mut());
            let step = stack.and_then(|s| s.ops.iter_mut().find(|o| o.id == *op));
            if let Some(step) = step {
                step.enabled = false;
            }
        }
    }
}

/// Merge Meshes' Mesh Layer names an operation by the file's identifier
/// (MMS-42): makes it the step that came from it. A name nothing here has
/// is the finished mesh, as in the reference (MMS-43).
fn mesh_layers(scene: &mut Scene, items: &BTreeMap<u32, RawItem>, steps: &Steps) {
    let all = || steps.ops.iter().chain(steps.deformed());
    let named = |text: &str| {
        let step = all().find(|(id, _)| items[id].ident.as_deref() == Some(text));
        step.map_or(MeshLayer::Finished, |(_, &(item, op))| MeshLayer::Step {
            item,
            op,
        })
    };
    for (_, &(mesh, op)) in all() {
        let stack = scene.item_mut(mesh).and_then(|i| i.mesh_stack.as_mut());
        let step = stack.and_then(|s| s.ops.iter_mut().find(|o| o.id == op));
        let Some(step) = step.filter(|s| s.kind.type_id() == MERGE_MESHES) else {
            continue;
        };
        let values = step.kind.values();
        let layer = values[MESH_LAYER_KEY].as_str().unwrap_or(FINISHED);
        if matches!(layer, FINISHED | BASE_MESH) {
            continue;
        }
        let new = Map::from_iter([(MESH_LAYER_KEY.to_owned(), json!(named(layer).text()))]);
        if let Ok(kind) = step.kind.with_values(&new) {
            step.kind = kind;
        }
    }
}

/// Whether an item's own switch is off (LMO-10).
fn is_off(item: &RawItem, extras: &Extras) -> bool {
    let enable = Setting::read(&[item], extras, "enable");
    matches!(enable, Some(Setting { value: Value::Number(n), .. }) if *n == 0.)
}

/// An angle in radians. The file rounds it to 32 bits, which makes a full
/// turn a little more than one, and a Radial Array then no longer closes:
/// what a whole number of degrees rounds to is that number of degrees.
fn whole_degrees(radians: f64) -> f64 {
    let whole = radians.to_degrees().round().to_radians();
    if whole as f32 == radians as f32 {
        whole
    } else {
        radians
    }
}

/// One Mesh Operation of the file.
struct Step<'a> {
    /// Operandi's type for it; the file's when there is none.
    kind: &'a str,
    /// Its item on the mesh, then the generators that feed it.
    parts: Vec<&'a RawItem>,
    /// The links into those items, with the item type each goes to.
    links: Vec<(&'a str, &'a str, &'a RawItem, u32)>,
}

impl<'a> Step<'a> {
    fn read(item: &'a RawItem, items: &'a BTreeMap<u32, RawItem>, incoming: &Incoming<'a>) -> Self {
        let into = |to: &'a RawItem| {
            let links = incoming.get(&to.id).into_iter().flatten();
            links.filter_map(move |(graph, from, number)| {
                Some((to.kind.as_str(), *graph, items.get(from)?, *number))
            })
        };
        let generator = |kind: &str| RECIPES.iter().any(|(.., g)| g.contains(&kind));
        let mut generators: Vec<&RawItem> = into(item)
            .filter(|(_, graph, from, _)| *graph == TOOL && generator(&from.kind))
            .filter(|(.., from, _)| from.kind != PROFILE || item.kind == POLYGON_BEVEL)
            .map(|(_, _, from, _)| from)
            .collect();
        generators.sort_by_key(|i| &i.kind);
        let fits = |(_, effector, parts): &&(&str, &str, &[&str])| {
            *effector == item.kind
                && generators
                    .iter()
                    .map(|g| g.kind.as_str())
                    .eq(parts.iter().copied())
        };
        let recipe = RECIPES.iter().find(fits);
        let mut parts = vec![item];
        parts.extend(generators);
        let mut links: Vec<_> = parts
            .iter()
            .flat_map(|p| into(p))
            .filter(|(_, _, from, _)| !parts.iter().any(|p| p.id == from.id))
            .collect();
        links.sort_by_key(|(.., number)| *number);
        Self {
            kind: recipe.map_or(item.kind.as_str(), |(kind, ..)| kind),
            parts,
            links,
        }
    }

    /// The step on mesh `mesh`, with id 0 until it is on the stack.
    fn build(
        &self,
        scene: &Scene,
        on: (u64, &BTreeMap<u32, RawItem>),
        extras: &Extras,
        report: &mut Report,
    ) -> MeshOp {
        let name = Some(self.parts[0].label()).filter(|n| !n.is_empty());
        let read = |key: &str| Setting::read(&self.parts, extras, key);
        let enabled = !self.parts.iter().any(|part| is_off(part, extras));
        let kind = match op_def(self.kind) {
            Some(def) => {
                let mut values = Values::new(&*def, self.kind);
                values.settings(read);
                if self.kind == SLICE {
                    values.slice_axis(read("axis"));
                }
                if matches!(self.kind, RADIAL_SWEEP | CURVE_EXTRUDE) {
                    // A sweep of edges keeps its source (LMO-147).
                    let source = if self.on_polygons() { REMOVE } else { KEEP };
                    values.set("source", json!(source));
                }
                let pen = self.parts.iter().any(|part| part.kind == "pmodel.penGen");
                if self.kind == CURVE_EXTRUDE && pen {
                    values.set("type", json!(PEN_PATH));
                }
                if self.kind == LOOP_SLICE {
                    match mesh_op_list_import::places(self.parts[0], on.1, extras) {
                        Places::Empty => {}
                        Places::Own(places) => _ = values.set(PLACES, json!(places)),
                        Places::Unknown => values.lose(PLACES),
                    }
                }
                values.leftovers(&self.parts, extras);
                let selected = self.links.iter().any(|(_, g, ..)| *g == SELECTION);
                let polygons = scene.item(on.0).map_or(0, |i| i.mesh.faces.len());
                if self.kind == CURVE_EXTRUDE && !self.on_polygons() && !selected && polygons > 1 {
                    // The reference sweeps their edges, inner ones too.
                    let what = "sweep of the edges of several polygons (the polygons are swept)";
                    values.lost.insert(what.to_owned());
                }
                self.sources(&mut values, scene, on, extras);
                let source = mesh_op_falloff_import::Source {
                    items: on.1,
                    extras,
                };
                if self.parts.iter().any(|part| source.has_gradient(part)) {
                    values.lost.insert("changed gradient".to_owned());
                }
                values.finish(report)
            }
            None => {
                report.omit(format!(
                    "“{}” mesh operations (kept as steps that do nothing)",
                    self.kind
                ));
                OpKind::from_raw(self.kind, 1, self.kept(extras))
            }
        };
        MeshOp {
            name,
            id: 0,
            enabled,
            kind,
            selection: vec![],
            falloffs: vec![],
            stash: None,
            unplugged: false,
            past_end: false,
        }
    }

    /// Fills in `op`'s Falloffs.
    fn shape(
        &self,
        op: &mut MeshOp,
        scene: &mut Scene,
        source: &mesh_op_falloff_import::Source<'_>,
        falloffs: &mut Falloffs,
        report: &mut Report,
    ) {
        let tools = self.links.iter().filter(|(_, g, ..)| *g == TOOL);
        let (linked, others): (Vec<&RawItem>, Vec<_>) = tools
            .map(|(_, _, from, _)| *from)
            .partition(|from| mesh_op_falloff_import::is_falloff(&from.kind));
        for other in others {
            if other.kind == PROFILE {
                report.omit("bevel profiles on steps they don't change");
                continue;
            }
            op.enabled = false;
            report.omit(format!(
                "“{}” items on mesh operations (their steps come in switched off)",
                other.kind
            ));
        }
        if let Err(what) = falloffs.link(source, scene, op, &linked, report) {
            op.enabled = false;
            report.omit(format!(
                "mesh operation falloffs {what} (their steps come in switched off)"
            ));
        }
    }

    /// Fills in `op`'s Selection input. Returns what its rows still need.
    fn select(
        &self,
        op: &mut MeshOp,
        scene: &mut Scene,
        file: &File<'_>,
        report: &mut Report,
    ) -> Selection {
        let linked = self.links.iter().filter(|(_, g, ..)| *g == SELECTION);
        let rows: Vec<&RawItem> = linked.map(|(_, _, from, _)| *from).collect();
        if rows.is_empty() {
            return Selection::default();
        }
        let mut held = |what: &str| {
            op.enabled = false;
            report.omit(format!(
                "mesh operation selections {what} (their steps come in switched off)"
            ));
        };
        if op.kind.def().is_some() && !op.kind.takes_selection() {
            held("on a step without a Selection here");
            return Selection::default();
        }
        let here = op.kind.selection_element();
        let mut made = mesh_op_selection_import::selection(scene, file, self.parts[0], &rows, here);
        for what in &made.held {
            held(what);
        }
        op.selection = std::mem::take(&mut made.rows);
        made
    }

    /// Fills the settings that name other meshes from the links they are
    /// stored as.
    fn sources(
        &self,
        values: &mut Values<'_>,
        scene: &Scene,
        (mesh, items): (u64, &BTreeMap<u32, RawItem>),
        extras: &Extras,
    ) {
        let hierarchy = self.parts[0].tags.get(HIERARCHY_TAG);
        let hierarchy = hierarchy.is_some_and(|on| on == "1");
        for (to, graph, from, _) in &self.links {
            let known = SOURCES.iter().find(|(t, g, _)| t == to && g == graph);
            let Some((.., key)) = known else {
                // The selection that reads the step has it (LMO-66).
                if graph.ends_with(".graph") && *graph != PREVIOUS {
                    values.lost.insert(format!("link “{graph}”"));
                }
                continue;
            };
            let mut link = |id: u64| {
                let there = id != mesh && scene.item(id).is_some_and(|i| i.is_mesh());
                there && values.link(key, id)
            };
            if self.kind == MERGE_MESHES && from.kind == "group" {
                // A group adds its meshes, in its order, while Merge
                // Hierarchy is on (MMS-11, MMS-20, MMS-22).
                let members = from.links.iter().filter(|(g, ..)| g == MEMBERS);
                for (_, member, _) in members.filter(|_| hierarchy) {
                    link(oid(*member));
                }
                let parents = |i: &RawItem| {
                    let held = |(g, to, _): &(String, u32, u32)| {
                        g == MEMBERS && items.get(to).is_some_and(|m| m.kind != "mesh")
                    };
                    i.links.iter().any(held)
                };
                values.lost.insert(
                    if parents(from) {
                        "link to its source group (its meshes are linked one by one, without its other items)"
                    } else {
                        "link to its source group (its meshes are linked one by one)"
                    }
                    .to_owned(),
                );
            } else if !link(oid(from.id)) {
                values.lost.insert(format!("source ({})", from.kind));
            }
        }
        if self.kind == MERGE_MESHES {
            values.set("hierarchy", json!(hierarchy));
        }
        if self.links.iter().any(|(_, graph, ..)| *graph == COPIED) {
            self.copied(values, scene, mesh, extras);
        } else if self.parts[0].kind == CLONE {
            // It only matters to a clone of other meshes.
            values.map.remove(WORLD);
        }
        if self.kind == BRIDGE {
            values.set("selectionType", json!(u32::from(self.on_polygons())));
        }
    }

    /// Whether the operation works on polygons, not on edges or points
    /// (LMO-08).
    fn on_polygons(&self) -> bool {
        let kind = self.parts[0].channels.get("selectionType");
        matches!(kind, Some(Value::Number(n)) if *n == POLYGONS)
    }

    /// Names what isn't measured about a clone of other meshes, on mesh
    /// `mesh` (LMO-120, 125, 132 to 134).
    fn copied(&self, values: &mut Values<'_>, scene: &Scene, mesh: u64, extras: &Extras) {
        let world = |id: u64| scene.world_matrix(id).unwrap_or_default();
        let still = |m: glam::DMat4| m.abs_diff_eq(glam::DMat4::IDENTITY, STILL);
        let own = world(mesh);
        let (scale, turn, _) = own.to_scale_rotation_translation();
        let turned = turn.angle_between(glam::DQuat::IDENTITY) > STILL;
        let along_curve = self.kind == "curve.clone.item" || self.kind == "pen.clone.item";
        let mut sources = values.map.get("sources").and_then(Json::as_array);
        let moved = (sources.iter_mut().flat_map(|list| list.iter()))
            .filter_map(Json::as_u64)
            .any(|id| !still(world(id)));
        let generator_off = self.parts[1..].iter().any(|part| {
            let world = Setting::read(&[part], extras, WORLD);
            world.is_some_and(|w| matches!(w.value, Value::Number(n) if *n == 0.))
        });
        let unlike = [
            (
                self.kind == "scatter.clone.item",
                "scattered another way here",
            ),
            (
                !scale.abs_diff_eq(glam::DVec3::ONE, STILL),
                "on a scaled mesh",
            ),
            (
                turned && self.kind != "linear.clone.item",
                "on a turned mesh",
            ),
            (along_curve && moved, "of a moved mesh along a curve"),
            (
                generator_off,
                "with Use World Transform off on its generator",
            ),
        ];
        for (_, what) in unlike.iter().filter(|(is, _)| *is) {
            values.lost.insert(format!("places of the copies ({what})"));
        }
        // "..." is all of them; what others mean isn't known.
        let index = Setting::read(&self.parts, extras, "sourceIndex");
        if index.is_some_and(|i| !matches!(i.value, Value::Text(all) if all == "...")) {
            values.lose("sourceIndex");
        }
    }

    /// Every setting as the file has it, for a step Operandi doesn't know.
    fn kept(&self, extras: &Extras) -> Json {
        let names = self.parts.iter().flat_map(|p| p.channels.keys());
        let value = |name: &String| {
            let found = Setting::read(&self.parts, extras, name)?;
            Some((
                name.clone(),
                match found.value {
                    Value::Number(n) => json!(n),
                    Value::Text(t) => json!(t),
                },
            ))
        };
        Json::Object(names.filter_map(value).collect())
    }
}

/// The action layers, the one that counts first (LMO-05).
fn layers(extras: &Extras) -> [&super::actions::Layer; 3] {
    let a = &extras.actions;
    [&a.edit, &a.scene, &a.setup]
}

/// A setting's value in the file.
pub(super) struct Setting<'a> {
    pub(super) value: &'a Value,
    /// An action list has it: it was changed from its start value.
    changed: bool,
}

impl<'a> Setting<'a> {
    /// Setting `key` of the first of `parts` that has it: the action
    /// lists' value (edit, scene, setup), else the one its record repeats
    /// (LMO-05, LMO-06).
    pub(super) fn read(parts: &[&'a RawItem], extras: &'a Extras, key: &str) -> Option<Self> {
        let has = |p: &&&'a RawItem| {
            let listed = |l: &&super::actions::Layer| {
                l.records.get(&p.id).is_some_and(|r| r.contains_key(key))
                    || l.texts.get(&p.id).is_some_and(|t| t.contains_key(key))
            };
            p.channels.contains_key(key) || layers(extras).iter().any(listed)
        };
        let part = *parts.iter().find(has)?;
        let listed = layers(extras).into_iter().find_map(|layer| {
            let record = layer.records.get(&part.id).and_then(|r| r.get(key));
            let value = record
                .filter(|r| r.ty & PLACEHOLDER == 0)
                .and_then(|r| r.value.as_ref());
            value.or_else(|| layer.texts.get(&part.id)?.get(key))
        });
        match listed {
            Some(value) => Some(Self {
                value,
                changed: true,
            }),
            None => Some(Self {
                value: part.channels.get(key)?,
                changed: false,
            }),
        }
    }
}

/// A step's values while they are filled in.
struct Values<'a> {
    def: &'a dyn OpDef,
    /// The type id.
    kind: &'a str,
    map: Map<String, Json>,
    /// What had to be left out.
    lost: BTreeSet<String>,
}

impl<'a> Values<'a> {
    fn new(def: &'a dyn OpDef, kind: &'a str) -> Self {
        let mut map = match def.shown(def.defaults()) {
            Json::Object(map) => map,
            _ => Map::new(),
        };
        // What the step leaves out while it is unchanged.
        for field in def.fields() {
            let empty = match field.kind {
                FieldKind::Check => json!(false),
                FieldKind::Item => json!(0),
                _ => continue,
            };
            map.entry(field.key.to_string()).or_insert(empty);
        }
        Self {
            def,
            kind,
            map,
            lost: BTreeSet::new(),
        }
    }

    /// Sets `key`, keeping what was there when the operation doesn't take
    /// the value.
    fn set(&mut self, key: &str, value: Json) -> bool {
        let before = self.map.insert(key.into(), value);
        if self
            .def
            .read(self.def.version(), &Json::Object(self.map.clone()))
            .is_ok()
        {
            return true;
        }
        match before {
            Some(v) => self.map.insert(key.into(), v),
            None => self.map.remove(key),
        };
        false
    }

    /// Fills in every setting the file has under the same name, or the one
    /// [`here`] and [`Self::rounding`] know.
    fn settings(&mut self, read: impl Fn(&str) -> Option<Setting<'a>>) {
        let def = self.def;
        for field in def.fields() {
            let key: &str = &field.key;
            // What a Bridge works on is set later.
            if is_link(field) || key == "selectionType" {
                continue;
            }
            let found = match (key, read(key)) {
                ("segments", None) => read("segs"),
                ("cage", None) => read("curveCage"),
                (_, found) => found,
            };
            let Some(found) = found else {
                continue;
            };
            // No segments is one (LMO-138).
            let none = matches!(found.value, Value::Number(n) if *n == 0.);
            let value = if self.kind == POLYGON_BEVEL && key == "segments" && none {
                Some(json!(1))
            } else {
                self.convert(field, found.value)
            };
            let Some(value) = value else {
                if found.changed {
                    self.lose(key);
                }
                continue;
            };
            let same = self.map.get(key) == Some(&value);
            let unused =
                matches!(field.kind, FieldKind::Hidden) && !UNSEEN.contains(&(self.kind, key));
            let unused = unused || def.unsupported_fields().contains(&key);
            if !(same || self.set(key, value)) || (unused && !same) {
                self.lose(key);
            }
        }
        // Round Level L is 2 L segments, 0 is one (EBC-B3-02).
        if let Some(Setting {
            value: Value::Number(level),
            ..
        }) = read("level")
        {
            self.set("segments", json!((2. * level).max(1.) as u32));
        }
    }

    /// Slice cuts along its Axis; here that is its Vector.
    fn slice_axis(&mut self, axis: Option<Setting<'a>>) {
        let Some(Value::Text(word)) = axis.map(|a| a.value) else {
            return;
        };
        if let Some(axis) = ["x", "y", "z"].iter().position(|a| a == word) {
            for (n, key) in ["vectorX", "vectorY", "vectorZ"].into_iter().enumerate() {
                self.set(key, json!(f64::from(u8::from(n == axis))));
            }
        }
        if matches!(word.as_str(), "x" | "y" | "z" | "custom") {
            self.lost.remove("setting “axis”");
        }
    }

    fn lose(&mut self, key: &str) {
        if !DISPLAY_ONLY.contains(&key) {
            self.lost.insert(format!("setting “{key}”"));
        }
    }

    /// Lists the settings changed in the file that Operandi's step doesn't
    /// have.
    fn leftovers(&mut self, parts: &[&RawItem], extras: &Extras) {
        for part in parts {
            for layer in layers(extras) {
                for (key, record) in layer.records.get(&part.id).into_iter().flatten() {
                    let known = matches!(key.as_str(), "enable" | "selectionType")
                        || (self.kind, key.as_str()) == NO_EFFECT
                        || self.def.fields().iter().any(|f| f.key == here(key));
                    if !known && record.ty & PLACEHOLDER == 0 {
                        self.lose(key);
                    }
                }
            }
        }
    }

    /// Links mesh `id` to setting `key`.
    fn link(&mut self, key: &str, id: u64) -> bool {
        let empty = json!([]);
        let field = self.def.fields().iter().find(|f| f.key == key);
        let list = field.filter(|f| matches!(f.kind, FieldKind::Items));
        // A list is saved only once it holds something.
        match self.map.get(key).or(list.map(|_| &empty)) {
            Some(Json::Array(list)) => {
                let mut list = list.clone();
                list.push(json!(id));
                self.set(key, Json::Array(list))
            }
            Some(Json::Number(n)) if n.as_u64() == Some(0) => self.set(key, json!(id)),
            _ => false,
        }
    }

    /// The file's `value` as `field` stores it here.
    fn convert(&self, field: &Field, value: &Value) -> Option<Json> {
        let key: &str = &field.key;
        if let FieldKind::Choice(names) = &field.kind {
            let index = match value {
                Value::Text(word) => from_word(self.kind, key, word),
                Value::Number(n) => from_number(self.kind, key, *n),
            };
            return index
                .filter(|i| (*i as usize) < names.len())
                .map(|i| json!(i));
        }
        match (self.map.get(key)?, value) {
            (Json::Bool(_), Value::Number(n)) => Some(json!(*n != 0.)),
            (Json::Number(old), Value::Number(n)) if old.is_f64() => {
                let angle = matches!(field.kind, FieldKind::Angle);
                Some(json!(if angle { whole_degrees(*n) } else { *n }))
            }
            (Json::Number(_), Value::Number(n)) if n.fract() == 0. => Some(json!(*n as i64)),
            (Json::String(_) | Json::Null, Value::Text(t)) => Some(json!(t)),
            _ => None,
        }
    }

    fn finish(self, report: &mut Report) -> OpKind {
        for what in self.lost {
            report.omit(format!("{} {what} not imported", self.def.label()));
        }
        let version = self.def.version();
        let map = Json::Object(self.map);
        // As the step saves it, without what is unchanged.
        let values = self.def.read(version, &map).unwrap_or(map);
        OpKind::from_raw(self.kind, version, values)
    }
}

/// Whether `field` names other items, which the file stores as links.
fn is_link(field: &Field) -> bool {
    matches!(
        field.kind,
        FieldKind::Item | FieldKind::Items | FieldKind::Locators | FieldKind::AnyItem
    )
}
