//! LXO import, phase 1 (spec `lxo-import-phase1-2026-11-05`): the modelling
//! content of a Modo scene file. Mesh items and names, points, polygons and
//! polygon types, material and part tags, UV maps, subdivision edge
//! weights, item transforms, parenting and visibility; locators, group
//! locators and mesh instances with them (LXO-AN-Q01..Q03). The scene also
//! carries cameras, lights, animation, rigging and static surface materials.
//!
//! Points are stored left-handed: Modo's coordinates negate Z. Polygon
//! corners are stored the other way round: Modo's order keeps the first
//! corner and reverses the rest. Item transform values are stored as Modo
//! shows them.
//!
//! Provisional readings (spec open questions): rotation and scale are used
//! as stored (Q-LX-01); polygon types other than FACE, SUBD and PSUB are
//! skipped and counted (Q-LX-02); several POLS chunks append, with PTAG and
//! VMAD indices relative to the latest (Q-LX-03); points are absolute, so
//! the layer's pivot is kept as a note only (Q-LX-04, answered 2026-11-15);
//! PART tags become polygon parts
//! (Q-LX-05); `visible` values other than `default` and `off` import as
//! visible and are reported (Q-LX-06).
use super::transform_stack_import::{is_extra_type, pivot_row};
use super::vmap_read::{self, Domain};
use super::wire::{Chunk, Reader};
use super::{Candidate, Control, Error, MAX_LAYER_SETTINGS_BYTES, Report, Result};
use crate::scene_items::transform_stack::{StackKind, TransformStack};
use crate::statistics::MapKind;
use crate::{
    Face,
    Mesh,
    PolygonRepresentation,
    Scene,
    // Items are built here as their data and pushed as that
    // (`StampedItems::push` takes either).
    scene::{ItemData as Item, Transform},
};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

fn err(category: &'static str, detail: &str) -> Error {
    Error::new(category, 0, detail)
}

#[derive(Clone, Debug)]
pub(super) enum Value {
    Number(f64),
    Text(String),
}

#[derive(Clone, Default)]
pub(super) struct RawItem {
    pub(super) id: u32,
    /// Its place among the file's ITEM chunks (channel sets keep file
    /// order, LCS-02).
    pub(super) order: usize,
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) visible_name: Option<String>,
    /// Its own identifier in the file (`UNIQ`), which a Mesh Layer names
    /// (LMO-09).
    pub(super) ident: Option<String>,
    pub(super) channels: BTreeMap<String, Value>,
    /// Of an environment and its material: the channels whose value here is
    /// marked as not the one that counts (LEV-31).
    pub(super) unset: std::collections::BTreeSet<String>,
    /// (graph, target reference, ordinal)
    pub(super) links: Vec<(String, u32, u32)>,
    /// Time markers (`TMRK`): start and end in seconds.
    pub(super) markers: Vec<[f64; 2]>,
    /// User channels (`UCHN`, LXA-100), in file order.
    pub(super) user: Vec<super::user_channels::UserDef>,
    /// Gradient channels (`GRAD`): channel name → envelope (LXA-33/110).
    pub(super) grads: BTreeMap<String, u32>,
    /// The form of each curve in `grads`, under the same name.
    pub(super) grad_forms: BTreeMap<String, super::actions::GradForm>,
    /// Item tags (`ITAG`): tag id → text (schematic places, SC-90).
    pub(super) tags: BTreeMap<String, String>,
    /// Channels kept in a data block (`BCHN`): name → block number (LMO-50).
    pub(super) blocks: BTreeMap<String, u32>,
    /// Its lists (`ACHN`): the setting, and the number of the `ARRY` that
    /// holds the values (LMO-112).
    pub(super) lists: BTreeMap<String, u32>,
}

impl RawItem {
    /// Whether this is an environment or its material.
    pub(super) fn is_sky(&self) -> bool {
        matches!(self.kind.as_str(), "environment" | "envMaterial")
    }

    /// Remembers a sky channel stored with type `kind` that only holds a
    /// place for the value (LEV-31).
    fn note_unset(&mut self, name: &str, kind: u16) {
        if self.is_sky() && kind & super::actions::PLACEHOLDER != 0 {
            self.unset.insert(name.to_owned());
        }
    }

    /// The name shown for the item: its own, else its display name.
    pub(super) fn label(&self) -> String {
        if self.name.is_empty() {
            self.visible_name.clone().unwrap_or_default()
        } else {
            self.name.clone()
        }
    }
    /// The first item its `graph` link points at.
    pub(super) fn link(&self, graph: &str) -> Option<u32> {
        self.links
            .iter()
            .find(|(g, _, _)| g == graph)
            .map(|(_, t, _)| *t)
    }
}

/// A channel link (`CLNK`, LXA-70), stored on the driving item: the
/// driving item and channel, the driven item and channel, and the two
/// order indices.
#[derive(Clone, Debug)]
pub(super) struct ChannelLink {
    pub(super) graph: String,
    pub(super) from: u32,
    pub(super) from_channel: String,
    pub(super) to: u32,
    pub(super) to_channel: String,
    /// The first order index when the record has one: a channel set
    /// member's position in its set (LCS-05).
    pub(super) order: Option<u32>,
}

/// Everything besides geometry that the animation and rig import read.
#[derive(Default)]
pub(super) struct Extras {
    pub(super) envelopes: BTreeMap<u32, super::envelope::Envelope>,
    pub(super) actions: super::actions::Actions,
    pub(super) clinks: Vec<ChannelLink>,
    /// The files the scene refers to (`IASS`, LSS-09).
    pub(super) files: Vec<super::texture_import::FileReference>,
    /// Text records that weren't UTF-8 (read as Windows-1252).
    pub(super) not_utf8: usize,
    /// A dynamics simulation Modo cached with the scene (`BAKE` chunks).
    pub(super) sim_cache: super::sim_cache_import::SimCache,
    /// The picks of selections on Mesh Operations (`DATA`), by number.
    pub(super) blocks: BTreeMap<u32, super::mesh_op_selection_import::Picks>,
    /// The values of the items' lists of numbers (`ARRY`), by number.
    pub(super) lists: BTreeMap<u32, Vec<f64>>,
    /// The mesh items some polygons of which were skipped, so the file's
    /// polygon and edge numbers aren't ours.
    pub(super) gaps: BTreeSet<u32>,
}

#[derive(Default)]
struct Layer {
    item: Option<u32>,
    name: String,
    pivot: DVec3,
    points: Vec<DVec3>,
    faces: Vec<Face>,
    representations: Vec<PolygonRepresentation>,
    /// Global polygon index of each polygon of the latest POLS chunk
    /// (`None` for a skipped polygon type).
    latest: Vec<Option<usize>>,
    /// Polygons were skipped, so the ones after them have other numbers.
    gaps: bool,
    /// Per map name: point values (VMAP) and (point, polygon) values (VMAD).
    point_uvs: BTreeMap<String, BTreeMap<u32, DVec2>>,
    corner_uvs: BTreeMap<String, BTreeMap<(u32, usize), DVec2>>,
    /// Weight (LXA-62), morph (LXA-90), colour and normal maps, selection
    /// sets and subdivision weights (LXV-03), for `vmap_read::apply`.
    gathered: vmap_read::Gathered,
    /// Every read map in file order, which the mesh keeps (VMO-02).
    map_order: Vec<(MapKind, String)>,
}

/// A channel value: the type's low 4 bits give the kind (1 integer, 2
/// float, 3 string); the high bits are ignored.
pub(super) fn value(r: &mut Reader<'_>, kind: u16, c: &mut Control<'_>) -> Result<Option<Value>> {
    Ok(match kind & 0xf {
        1 => Some(Value::Number(r.u32()? as i32 as f64)),
        2 => Some(Value::Number(r.f32()?)),
        3 => Some(Value::Text(r.text(c)?.0)),
        _ => None,
    })
}

/// Reads one Modo scene file (any `VRSN` but the Modo 8–10 formats, which
/// `decode`/`convert` read).
/// `preset`: the file is a mesh preset (`LXPM`), whose layers may have no
/// mesh item; each such layer then imports as a mesh of its own.
pub(super) fn read(
    chunks: &[Chunk<'_>],
    c: &mut Control<'_>,
    preset: bool,
    bytes: &[u8],
) -> Result<Candidate> {
    let (layers, mut items, mut extras, mut report) = gather(chunks, c)?;
    // ACS3 rigs are rebuilt as Auto Rigs, not copied (spec lxo-acs3-rigs).
    let acs3 = super::acs3_import::plan(bytes, &mut items, &mut report, false, c);
    let shaders = if preset {
        None
    } else {
        super::shading_import::build(&items, &extras, &mut report, c)?
    };
    // Render passes are planned while the file's items are at hand (the
    // scene conversion consumes them) and added once the scene exists.
    let passes = super::render_pass_import::plan(&items, &mut extras, shaders.as_ref(), c)?;
    let frame = super::render_settings_import::frame(&items);
    // The Render item, kept for its Settings and GI rows (the scene
    // conversion consumes `items`).
    let render_items: BTreeMap<u32, RawItem> = items
        .iter()
        .filter(|(_, i)| i.kind == "polyRender")
        .map(|(k, i)| (*k, i.clone()))
        .collect();
    let mut candidate = scene(layers, items, extras, report, c, preset)?;
    if !preset {
        // RI-05: a scene made from a file starts from the new-scene
        // render settings; the file's own rows then go on top.
        candidate.scene.use_new_scene_render_settings();
        let render = &mut candidate.scene.render;
        if let Some(frame) = frame {
            render.frame = frame;
        }
        let notes = super::render_settings_import::settings(&render_items, render);
        candidate.report.notes.extend(notes);
    }
    if let Some(shaders) = shaders {
        // The tree was validated separately. Item masks name the same
        // mesh IDs as the scene conversion above.
        if let Some(tree) = shaders.tree {
            candidate.scene.shader_tree = tree.into();
        }
        let Candidate { scene, report } = &mut candidate;
        super::environment_import::add(scene, shaders.environments, report);
        super::texture_import::place(&mut candidate, shaders.source, shaders.made)?;
    }
    super::render_pass_import::apply(&mut candidate.scene, passes, &mut candidate.report);
    super::acs3_import::rebuild(&mut candidate, acs3);
    Ok(candidate)
}

/// Every keyed channel's curve as the file holds it, by item label and
/// Modo channel name (transform keys under the item they move), whether
/// or not Operandi has the channel. For tests and diagnostics.
pub(super) fn keyed_curves(
    chunks: &[Chunk<'_>],
    c: &mut Control<'_>,
) -> Result<Vec<(String, String, crate::anim_curve::Curve)>> {
    let (_, items, extras, _) = gather(chunks, c)?;
    let fps = items
        .values()
        .find(|i| i.kind == "scene")
        .and_then(|s| {
            number(s, "fps").or_else(|| {
                extras
                    .actions
                    .setup
                    .records
                    .get(&s.id)
                    .and_then(|m| m.get("fps"))
                    .and_then(|r| match r.value {
                        Some(Value::Number(n)) => Some(n),
                        _ => None,
                    })
            })
        })
        .unwrap_or(24.);
    let rate = crate::time_tick::FrameRate::from_f64(fps);
    let mut out = Vec::new();
    for (id, records) in &extras.actions.scene.records {
        for (channel, r) in records {
            let Some(env) = r.envelope.and_then(|e| extras.envelopes.get(&e)) else {
                continue;
            };
            let Some(item) = items.get(id) else {
                continue;
            };
            let owner = match item.kind.as_str() {
                "translation" | "rotation" | "scale" => item
                    .link("xfrmCore")
                    .and_then(|o| items.get(&o))
                    .unwrap_or(item),
                _ => item,
            };
            let interpolation = super::envelope::Interpolation::of_type(r.ty);
            let (curve, _) = super::envelope::to_curve(env, interpolation, rate);
            out.push((owner.label(), channel.clone(), curve));
        }
    }
    Ok(out)
}

type Gathered = (Vec<Layer>, BTreeMap<u32, RawItem>, Extras, Report);

/// Working memory charged for one channel an item keeps, besides its name.
const CHANNEL_COST: usize = 96;

/// One `ITEM` chunk, header (type, name, reference ID) and sub-chunks,
/// as a [`RawItem`]; channel links go to `extras.clinks`.
/// Split out of [`gather`] with no change in behaviour (split when
/// touched, 2026-12-05).
fn read_item(
    r: &mut Reader<'_>,
    names: &[String],
    extras: &mut Extras,
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<RawItem> {
    let kind = r.string(c)?;
    let name = r.string(c)?;
    let id = r.u32()?;
    let mut item = RawItem {
        id,
        kind,
        name,
        ..Default::default()
    };
    for sub in r.chunks(true, c)? {
        let mut s = Reader::new(sub.data, sub.offset);
        match &sub.id {
            b"VNAM" => item.visible_name = Some(s.string(c)?),
            b"UNIQ" => item.ident = Some(s.string(c)?),
            // AF-13: what follows the two times isn't worked out. Only an
            // actor's and its actions' are used; the others stay counted.
            b"TMRK" if matches!(item.kind.as_str(), "group" | "actionclip") => {
                if let (Ok(start), Ok(end)) = (s.f32(), s.f32()) {
                    item.markers.push([start, end]);
                }
            }
            b"BCHN" => {
                let name = s.string(c)?;
                item.blocks.insert(name, s.u32()?);
            }
            b"ACHN" => {
                let name = s.string(c)?;
                item.lists.insert(name, s.u32()?);
            }
            b"UCHN" => item.user.push(super::user_channels::read(&mut s, c)?),
            b"GRAD" => {
                let (name, _) = s.text(c)?;
                let envelope = s.vx()?;
                let (interpolation, types) = super::preset_items::gradient_tail(&mut s, c);
                let form = super::actions::GradForm {
                    interpolation,
                    types,
                };
                item.grad_forms.insert(name.clone(), form);
                item.grads.insert(name, envelope);
            }
            b"ITAG" => {
                let tag = s.id()?;
                let (value, odd) = s.text(c)?;
                extras.not_utf8 += usize::from(odd);
                item.tags
                    .insert(String::from_utf8_lossy(&tag).into_owned(), value);
            }
            b"LINK" => {
                let graph = s.string(c)?;
                let target = s.u32()?;
                let ordinal = s.u32()?;
                item.links.push((graph, target, ordinal));
            }
            b"CLNK" => {
                let (graph, a) = s.text(c)?;
                let (from_channel, b) = s.text(c)?;
                let to = s.u32()?;
                let (to_channel, d) = s.text(c)?;
                let order = if s.done() { None } else { s.u32().ok() };
                extras.not_utf8 += usize::from(a || b || d);
                extras.clinks.push(ChannelLink {
                    graph,
                    from: id,
                    from_channel,
                    to,
                    to_channel,
                    order,
                });
            }
            b"CHAN" => {
                let index = s.vx()? as usize;
                let kind = s.u16()?;
                if let (Some(name), Some(v)) = (names.get(index), value(&mut s, kind, c)?) {
                    c.charge(name.len() + CHANNEL_COST)?;
                    item.note_unset(name, kind);
                    item.channels.insert(name.clone(), v);
                }
            }
            // A string channel (an expression, a weight
            // map's name): its name, then its text.
            b"CHNS" => {
                let (name, a) = s.text(c)?;
                let (text, b) = s.text(c)?;
                extras.not_utf8 += usize::from(a || b);
                item.channels.insert(name, Value::Text(text));
            }
            b"CHNV" => {
                let base = s.string(c)?;
                let kind = s.u16()?;
                let n = s.u16()?;
                for _ in 0..n {
                    let component = s.string(c)?;
                    let Some(v) = value(&mut s, kind, c)? else {
                        break;
                    };
                    let name = format!("{base}.{component}");
                    item.note_unset(&name, kind);
                    item.channels.insert(name, v);
                }
            }
            // Display, rig and package records don't change
            // geometry or placement.
            other => {
                *skipped_records
                    .entry(format!("ITEM.{}", String::from_utf8_lossy(other)))
                    .or_default() += 1;
            }
        }
    }
    Ok(item)
}

/// Reads the chunks into layers, items and the animation and rig records.
fn gather(chunks: &[Chunk<'_>], c: &mut Control<'_>) -> Result<Gathered> {
    let mut report = Report::default();
    let mut names: Vec<String> = Vec::new();
    let mut tags: Vec<String> = Vec::new();
    let mut layers: Vec<Layer> = Vec::new();
    let mut items: BTreeMap<u32, RawItem> = BTreeMap::new();
    let mut extras = Extras::default();
    let mut skipped_chunks: BTreeMap<String, usize> = BTreeMap::new();
    let mut skipped_types = 0usize;
    // Records inside chunks that are read but not used (item records,
    // polygon tag and map types), by name.
    let mut skipped_records: BTreeMap<String, usize> = BTreeMap::new();
    for ch in chunks {
        c.check("reading chunks")?;
        let mut r = Reader::new(ch.data, ch.offset);
        match &ch.id {
            b"VRSN" => {
                let (a, b) = (r.u32()?, r.u32()?);
                let text = r.string(c).unwrap_or_default();
                if report.producer.is_empty() {
                    report.producer = format!("{text} (LXO format {a}.{b})");
                }
            }
            b"APPV" => {
                // Information only: the saving application's version.
                for _ in 0..4 {
                    r.u32()?;
                }
                if let Ok(text) = r.string(c) {
                    report.producer = text;
                }
            }
            b"ENCO" => {
                if r.u32()? != 2 {
                    return Err(r.error("unsupported_encoding", "Only UTF-8 (ENCO 2) is read"));
                }
            }
            b"TAGS" => {
                while !r.done() {
                    tags.push(r.string(c)?);
                }
            }
            b"CHNM" => {
                let n = r.u32()? as usize;
                if n > r.data.len() / 2 {
                    return Err(r.error("truncated_payload", "CHNM count exceeds its payload"));
                }
                for _ in 0..n {
                    names.push(r.string(c)?);
                }
            }
            b"LAYR" => {
                if layers.len() >= crate::MAX_SCENE_ITEMS {
                    return Err(r.error("scene_size_limit", "Too many meshes"));
                }
                c.charge(size_of::<Layer>() * 2)?;
                let _index = r.u16()?;
                let _flags = r.u16()?;
                let pivot = DVec3::new(r.f32()?, r.f32()?, r.f32()?);
                let name = r.string(c)?;
                let _legacy_parent = r.u16()?;
                let _subdivision_level = r.f32()?;
                let _curve_angle = r.f32()?;
                // Scale pivot and six unused values.
                r.take(9 * 4)?;
                let item = r.u32()?;
                if r.data.len() - r.pos > MAX_LAYER_SETTINGS_BYTES {
                    report.note_sculpt_layer(&name);
                }
                layers.push(Layer {
                    item: Some(item),
                    name,
                    pivot,
                    ..Default::default()
                });
            }
            b"PNTS" | b"POLS" | b"PTAG" | b"VMAP" | b"VMAD" | b"VMED" => {
                let layer = layers
                    .last_mut()
                    .ok_or_else(|| r.error("missing_geometry_scope", "Geometry before any LAYR"))?;
                note_map_order(ch, layer, c);
                geometry(
                    layer,
                    ch,
                    &tags,
                    &mut skipped_types,
                    &mut skipped_records,
                    c,
                )?;
            }
            b"ITEM" => {
                if items.len() >= 4 * crate::MAX_SCENE_ITEMS {
                    return Err(r.error("scene_size_limit", "Too many items"));
                }
                c.charge(size_of::<RawItem>() * 2)?;
                let mut item = read_item(&mut r, &names, &mut extras, &mut skipped_records, c)?;
                item.order = items.len();
                let id = item.id;
                if items.insert(id, item).is_some() {
                    return Err(
                        r.error("duplicate_item_reference", "Two ITEMs share a reference ID")
                    );
                }
            }
            b"IASS" => {
                extras.files = super::texture_import::file_references(ch, c)?;
            }
            b"ENVL" => {
                let env = super::envelope::read(ch, c)?;
                extras.envelopes.insert(env.index, env);
            }
            b"ACTN" => {
                extras.not_utf8 += super::actions::read(ch, &names, &mut extras.actions, c)?;
            }
            b"DATA" => match super::mesh_op_selection_import::read_block(&mut r, c)? {
                Some((number, picks)) => _ = extras.blocks.insert(number, picks),
                None => *skipped_chunks.entry("DATA".into()).or_default() += 1,
            },
            b"ARRY" => match super::mesh_op_list_import::read(&mut r, c)? {
                Some((number, list)) => _ = extras.lists.insert(number, list),
                None => *skipped_chunks.entry("ARRY".into()).or_default() += 1,
            },
            b"BAKE" => super::sim_cache_import::read(&mut r, &mut extras.sim_cache, c)?,
            b"3GRP" | b"3SRF" | b"VRTS" if extras.sim_cache.reading_points() => {
                super::sim_cache_import::read_points(&mut r, &ch.id, &mut extras.sim_cache, c)?;
            }
            other => {
                *skipped_chunks
                    .entry(String::from_utf8_lossy(other).into_owned())
                    .or_default() += 1;
            }
        }
    }
    let gaps = layers.iter().filter(|l| l.gaps).filter_map(|l| l.item);
    extras.gaps = gaps.collect();
    note_skipped(
        &mut report,
        extras.not_utf8,
        (skipped_types, &skipped_chunks, &skipped_records),
    );
    Ok((layers, items, extras, report))
}

/// Lists what was read but not used: polygons, chunks and records, by name.
fn note_skipped(
    report: &mut Report,
    not_utf8: usize,
    (skipped_types, skipped_chunks, skipped_records): (
        usize,
        &BTreeMap<String, usize>,
        &BTreeMap<String, usize>,
    ),
) {
    if report.producer.is_empty() {
        report.producer = "Unknown producer".into();
    }
    for (id, n) in skipped_chunks {
        report
            .omissions
            .insert(format!("{id} chunks (not modelling)"), *n);
    }
    for (id, n) in skipped_records {
        report
            .omissions
            .insert(format!("{id} records not imported"), *n);
    }
    if not_utf8 > 0 {
        report.notes.push(format!(
            "{} text records weren't UTF-8 and were read as Windows-1252",
            not_utf8
        ));
    }
    if skipped_types > 0 {
        report.omissions.insert(
            "polygons of types other than Face, Subdivs and Catmull-Clark".into(),
            skipped_types,
        );
    }
}

fn geometry(
    layer: &mut Layer,
    ch: &Chunk<'_>,
    tags: &[String],
    skipped_types: &mut usize,
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<()> {
    let mut r = Reader::new(ch.data, ch.offset);
    match &ch.id {
        b"PNTS" => points_chunk(layer, ch, &mut r, c),
        b"POLS" => polygons_chunk(layer, &mut r, skipped_types, skipped_records, c),
        b"PTAG" => tag_chunk(layer, &mut r, tags, skipped_records),
        b"VMAP" | b"VMAD" => map_chunk(layer, ch, &mut r, skipped_records, c),
        b"VMED" => edge_map_chunk(layer, ch, &mut r, skipped_records, c),
        _ => Ok(()),
    }
}

/// A point index read from `r`, checked against the layer's points.
fn point(r: &Reader<'_>, layer: &Layer, v: u32) -> Result<u32> {
    if (v as usize) < layer.points.len() {
        Ok(v)
    } else {
        Err(r.error("invalid_point_index", "A point index is out of range"))
    }
}

/// Counts a record that isn't imported, for the report.
fn skip(skipped_records: &mut BTreeMap<String, usize>, record: String) {
    *skipped_records.entry(record).or_default() += 1;
}

/// `PNTS`: the layer's points, Z negated.
fn points_chunk(
    layer: &mut Layer,
    ch: &Chunk<'_>,
    r: &mut Reader<'_>,
    c: &mut Control<'_>,
) -> Result<()> {
    if !ch.data.len().is_multiple_of(12) {
        return Err(r.error("invalid_points", "PNTS size is not a multiple of 12"));
    }
    c.charge(ch.data.len() / 12 * 48)?;
    while !r.done() {
        // Q-LX-04: stored points are absolute; the pivot doesn't
        // move them.
        let p = DVec3::new(r.f32()?, r.f32()?, r.f32()?);
        layer.points.push(DVec3::new(p.x, p.y, -p.z));
    }

    Ok(())
}

/// `POLS`: Face, Subdivs and Catmull-Clark polygons; other types skipped.
fn polygons_chunk(
    layer: &mut Layer,
    r: &mut Reader<'_>,
    skipped_types: &mut usize,
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<()> {
    let kind = r.id()?;
    let representation = match &kind {
        b"FACE" => Some(PolygonRepresentation::Face),
        b"SUBD" => Some(PolygonRepresentation::Subdivs),
        b"PSUB" => Some(PolygonRepresentation::CatmullClark),
        _ => None,
    };
    layer.latest.clear();
    let curve = match &kind {
        b"HCRV" => Some(crate::curves::CurveKind::Curve {
            start_control: false,
            end_control: false,
        }),
        b"LINE" => Some(crate::curves::CurveKind::Line),
        b"BCRV" => Some(crate::curves::CurveKind::Bezier),
        _ => None,
    };
    if let Some(curve) = curve
        && curves(r, layer, curve, c)?
    {
        return Ok(());
    }
    if representation.is_none() {
        layer.gaps = true;
        // Curves (CURV, BEZR), closed lines, text, bones and other types
        // don't share the face record layout (a B-spline curve
        // stores more after its count), so their records aren't
        // parsed: the whole chunk is skipped and named in the
        // report, and its PTAGs find no polygons.
        skip(
            skipped_records,
            format!("POLS.{}", String::from_utf8_lossy(&kind)),
        );
        return Ok(());
    }
    while !r.done() {
        c.check("polygons")?;
        // The whole word is the corner count (LXI-Q01): CAD polygons can
        // have thousands of corners.
        let n = r.u16()? as usize;
        let mut corners = Vec::with_capacity(n);
        for _ in 0..n {
            let v = r.vx()?;
            corners.push(point(r, layer, v)?);
        }
        c.charge(256 + n * 64)?;
        let Some(representation) = representation else {
            *skipped_types += 1;
            layer.latest.push(None);
            continue;
        };
        // Modo's corner order: the first corner, then the rest reversed.
        if corners.len() > 1 {
            corners[1..].reverse();
        }
        layer.latest.push(Some(layer.faces.len()));
        layer.faces.push(Face {
            vertices: corners,
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        layer.representations.push(representation);
    }

    Ok(())
}

/// `PTAG`: material and part tags of the latest `POLS` chunk's polygons.
fn tag_chunk(
    layer: &mut Layer,
    r: &mut Reader<'_>,
    tags: &[String],
    skipped_records: &mut BTreeMap<String, usize>,
) -> Result<()> {
    let kind = r.id()?;
    if !matches!(&kind, b"MATR" | b"PART" | b"PICK") {
        // Text and smoothing tags etc. aren't imported yet.
        skip(
            skipped_records,
            format!("PTAG.{}", String::from_utf8_lossy(&kind)),
        );
        return Ok(());
    }
    while !r.done() {
        let polygon = r.vx()? as usize;
        // An index like the polygon's: four bytes from 0xFF00 on.
        let tag = r.vx()? as usize;
        let name = tags
            .get(tag)
            .ok_or_else(|| r.error("invalid_tag_index", "A tag index is out of range"))?;
        let Some(Some(f)) = layer.latest.get(polygon).copied() else {
            continue;
        };
        match &kind {
            b"MATR" => {
                layer.faces[f].material = name.as_str().into();
                layer.faces[f].material_label = Some(name.as_str().into());
            }
            b"PART" => layer.faces[f].part = Some(name.as_str().into()),
            // Polygon selection sets (LXV-12).
            _ => layer.gathered.picks.push((f as u32, name.clone())),
        }
    }

    Ok(())
}

/// `VMAP` and `VMAD`: UV maps here, the other kinds in `gather_map`.
fn map_chunk(
    layer: &mut Layer,
    ch: &Chunk<'_>,
    r: &mut Reader<'_>,
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<()> {
    let kind = r.id()?;
    let dimension = r.u16()?;
    let name = r.string(c)?;
    if &kind != b"TXUV" || dimension != 2 {
        return gather_map(layer, ch, r, (kind, dimension, name), skipped_records, c);
    }
    layer.point_uvs.entry(name.clone()).or_default();
    while !r.done() {
        let v = r.vx()?;
        let v = point(r, layer, v)?;
        let polygon = if &ch.id == b"VMAD" {
            Some(r.vx()? as usize)
        } else {
            None
        };
        let value = DVec2::new(r.f32()?, r.f32()?);
        match polygon {
            None => {
                layer.point_uvs.get_mut(&name).unwrap().insert(v, value);
            }
            Some(p) => {
                if let Some(Some(f)) = layer.latest.get(p).copied() {
                    layer
                        .corner_uvs
                        .entry(name.clone())
                        .or_default()
                        .insert((v, f), value);
                }
            }
        }
    }
    Ok(())
}

/// `VMED`: subdivision weights and edge selection sets (`gather_map`).
fn edge_map_chunk(
    layer: &mut Layer,
    ch: &Chunk<'_>,
    r: &mut Reader<'_>,
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<()> {
    let head = (r.id()?, r.u16()?, r.string(c)?);
    gather_map(layer, ch, r, head, skipped_records, c)
}

/// Weight, colour, normal and morph maps, selection sets and subdivision
/// weights (LXV-03): gathered for `vmap_read::apply`. Other kinds are
/// skipped and counted, their records still checked.
fn gather_map(
    layer: &mut Layer,
    ch: &Chunk<'_>,
    r: &mut Reader<'_>,
    head: ([u8; 4], u16, String),
    skipped_records: &mut BTreeMap<String, usize>,
    c: &mut Control<'_>,
) -> Result<()> {
    let domain = Domain::of(&ch.id).expect("a map chunk");
    if !vmap_read::supported(&head.0, head.1, domain) {
        skip(
            skipped_records,
            format!(
                "{}.{}",
                String::from_utf8_lossy(&ch.id),
                String::from_utf8_lossy(&head.0)
            ),
        );
        return skip_map_records(layer, r, domain, head.1);
    }
    let latest = &layer.latest;
    let face =
        |_: &Reader<'_>, p: u32| Ok(latest.get(p as usize).copied().flatten().map(|f| f as u32));
    let map = vmap_read::MapRecords::read(head, domain, r, layer.points.len(), &face, c)?;
    layer.gathered.maps.push(map);
    Ok(())
}

/// Reads past a skipped map's records, checking their points.
fn skip_map_records(
    layer: &Layer,
    r: &mut Reader<'_>,
    domain: Domain,
    dimension: u16,
) -> Result<()> {
    while !r.done() {
        let v = r.vx()?;
        point(r, layer, v)?;
        match domain {
            Domain::Point => {}
            Domain::Corner => {
                r.vx()?;
            }
            Domain::Edge => {
                let b = r.vx()?;
                point(r, layer, b)?;
            }
        }
        for _ in 0..dimension {
            r.f32()?;
        }
    }
    Ok(())
}

/// `HCRV` curves (spec lxo-import-anim-rig LXA-140 fixture), `LINE`
/// polylines and `BCRV` Beziers (lxo-mesh-operations LMO-117 and 138
/// scenes; a Bezier's points are anchor, handle, handle, anchor): per curve a count, a
/// flags word and that many point indices (provisional reading,
/// LXO-AR-Q06). Imported as open curves; returns false (and reads
/// nothing) when the chunk doesn't fit that layout.
fn curves(
    r: &mut Reader<'_>,
    layer: &mut Layer,
    curve: crate::curves::CurveKind,
    c: &mut Control<'_>,
) -> Result<bool> {
    /// The flags of every open line and Bezier seen; what others mean isn't known.
    const OPEN: u32 = 0x1a00;
    let start = r.pos;
    let mut curves: Vec<Vec<u32>> = Vec::new();
    let fits = (|| -> Result<bool> {
        while !r.done() {
            let n = (r.u16()? & 0x3ff) as usize;
            let flags = r.u32()?;
            let hermite = matches!(curve, crate::curves::CurveKind::Curve { .. });
            // A Bezier span takes three points more.
            let whole = curve != crate::curves::CurveKind::Bezier || n % 3 == 1;
            if !(whole && (hermite || flags == OPEN)) {
                return Ok(false);
            }
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let i = r.vx()?;
                if i as usize >= layer.points.len() {
                    return Ok(false);
                }
                v.push(i);
            }
            if n >= 2 {
                curves.push(v);
            } else {
                layer.gaps = true;
            }
        }
        Ok(true)
    })()
    .unwrap_or(false);
    if !fits {
        r.pos = start;
        return Ok(false);
    }
    for v in curves {
        c.charge(256 + v.len() * 64)?;
        layer.latest.push(Some(layer.faces.len()));
        layer.faces.push(Face {
            vertices: v,
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        layer.representations.push(PolygonRepresentation::Polyline {
            closed: false,
            curve,
        });
    }
    Ok(true)
}

pub(super) fn number(item: &RawItem, key: &str) -> Option<f64> {
    match item.channels.get(key) {
        Some(Value::Number(n)) => Some(*n),
        // LXA-101: integer and boolean user channels store their value as
        // text.
        Some(Value::Text(t)) if item.user.iter().any(|u| u.name == key) => t.trim().parse().ok(),
        _ => None,
    }
}

pub(super) fn text<'a>(item: &'a RawItem, key: &str) -> Option<&'a str> {
    match item.channels.get(key) {
        Some(Value::Text(t)) => Some(t),
        _ => None,
    }
}

/// Q-LX-04: the note for a nonzero layer pivot (`convert::layer_pivot_note`).
fn pivot_note(mesh: &str, pivot: DVec3) -> Option<String> {
    super::convert::layer_pivot_note(mesh, pivot.to_array())
}

/// Item kinds imported as scene items. Modo's locators and group
/// locators become Group Locators, Operandi's one transform-only item
/// (provisional, LXO-AN-Q01); a mesh instance becomes a Mesh Instance.
pub(super) fn scene_kind(kind: &str) -> bool {
    matches!(
        kind,
        "mesh" | "locator" | "groupLocator" | "meshInst" | "replicator"
    ) || kind == "camera"
        || super::cameras_lights::light_kind(kind).is_some()
}

/// Resolve particle links against the items actually imported. The point
/// source links to the Replicator, while the Replicator links to its prototype.
fn resolve_replicators(scene: &mut Scene, items: &BTreeMap<u32, RawItem>, report: &mut Report) {
    if !scene.items.iter().any(|i| i.replicator.is_some()) {
        return;
    }
    let mut meshes = BTreeSet::new();
    let mut mesh_parents = BTreeSet::new();
    for item in &scene.items {
        let Some(raw) = item.source_id else { continue };
        if items[&raw].kind == "mesh" || item.instance_of.is_some() {
            meshes.insert(raw);
            mesh_parents.extend(item.parent);
        }
    }
    let mut prototypes = meshes.clone();
    prototypes.extend(scene.items.iter().filter_map(|item| {
        (item.locator == Some(crate::locator::LocatorKind::Group)
            && mesh_parents.contains(&item.id))
        .then_some(item.source_id)
        .flatten()
    }));
    let mut incoming = BTreeMap::<u32, Vec<u32>>::new();
    for (&source, raw) in items {
        for (graph, target, _) in &raw.links {
            if graph == "particle" && items.get(target).is_some_and(|i| i.kind == "replicator") {
                incoming.entry(*target).or_default().push(source);
            }
        }
    }
    for item in &mut scene.items {
        let Some(raw) = item.source_id else { continue };
        let Some(rep) = item.replicator.as_mut() else {
            continue;
        };
        rep.point_source = replicator_endpoint(
            incoming.get(&raw).into_iter().flatten().copied(),
            &meshes,
            "point source",
            report,
        );
        let targets = items[&raw]
            .links
            .iter()
            .filter(|(graph, _, _)| graph == "particle" || graph == "source")
            .map(|(_, target, _)| *target);
        rep.prototype = replicator_endpoint(targets, &prototypes, "prototype", report);
    }
}

/// Multiple distinct usable endpoints are ambiguous. Zero is the native
/// Instancer's unset link, so the user can reconnect an incomplete import.
fn replicator_endpoint(
    links: impl Iterator<Item = u32>,
    eligible: &BTreeSet<u32>,
    role: &str,
    report: &mut Report,
) -> u64 {
    let mut found = None;
    let mut ambiguous = false;
    for id in links {
        if !eligible.contains(&id) {
            report.omit(format!("unsupported Replicator {role} links"));
        } else if found.replace(id).is_some_and(|previous| previous != id) {
            ambiguous = true;
        }
    }
    if ambiguous {
        report.omit(format!("ambiguous Replicator {role}"));
    } else if let Some(id) = found {
        return u64::from(id) + 1;
    } else {
        report.omit(format!("Replicators without a usable {role}"));
    }
    0
}

/// The imported id of the mesh a Mesh Instance shows (its `source` link).
fn instance_source(item: &RawItem, items: &BTreeMap<u32, RawItem>) -> Option<u64> {
    if item.kind != "meshInst" {
        return None;
    }
    item.links
        .iter()
        .find(|(graph, target, _)| {
            graph == "source" && items.get(target).is_some_and(|i| i.kind == "mesh")
        })
        .map(|(_, target, _)| u64::from(*target) + 1)
}

/// An item's transform from its stack of transform items. Each of
/// position, rotation and scale is read from the stack's main ("core")
/// item of that kind; the added and zeroed ones and the pivot make its
/// `TransformStack`. Others are left out, with a note when they aren't
/// identity.
pub(super) fn item_transform(
    stack: &[(u32, &RawItem)],
    report: &mut Report,
) -> (Transform, Option<TransformStack>) {
    let mut transform = Transform {
        zxy: true,
        order: None,
        ..Default::default()
    };
    // Which transform item stands for each primary (ITS-03), by pointer.
    let mut mains: Vec<*const RawItem> = Vec::new();
    for kind in ["translation", "rotation", "scale"] {
        let all: Vec<&RawItem> = stack
            .iter()
            .map(|(_, t)| *t)
            .filter(|t| t.kind == kind && pivot_row(t).is_none())
            .collect();
        let Some(main) = all
            .iter()
            .find(|t| text(t, "type") == Some("core"))
            .or(all.first())
            .copied()
        else {
            continue;
        };
        let (base, default) = match kind {
            "translation" => ("pos", 0.),
            "rotation" => ("rot", 0.),
            _ => ("scl", 1.),
        };
        let read = |t: &RawItem| {
            DVec3::new(
                number(t, &format!("{base}.X")).unwrap_or(default),
                number(t, &format!("{base}.Y")).unwrap_or(default),
                number(t, &format!("{base}.Z")).unwrap_or(default),
            )
        };
        mains.push(main as *const RawItem);
        for other in all.iter().filter(|t| !std::ptr::eq(**t, main)) {
            // Added and zeroed ones become stack entries (ITS-61).
            if is_extra_type(text(other, "type")) {
                continue;
            }
            if (read(other) - DVec3::splat(default)).abs().max_element() > 1e-9 {
                report.omit(format!("extra {kind} transforms not combined"));
            }
        }
        let v = read(main);
        match base {
            "pos" => transform.translation = v,
            "rot" => {
                transform.rotation = v;
                match text(main, "order").and_then(rotation_order) {
                    Some(order) => transform.set_rotation_order(order),
                    None if text(main, "order").is_some() => {
                        report.omit("unknown rotation orders (read as ZXY)")
                    }
                    None => {}
                }
            }
            _ => transform.scale = v,
        }
    }
    let sheared = stack.iter().any(|(_, t)| {
        t.kind == "shear"
            && ["shearXY", "shearXZ", "shearYZ"]
                .iter()
                .any(|k| number(t, k).is_some_and(|v| v.abs() > 1e-6))
    });
    if sheared {
        report.omit("shear transforms not imported");
    }
    let stack = item_stack(stack, &mains);
    (transform, stack)
}

/// The item's `TransformStack` when the file adds entries (ITS-61).
fn item_stack(stack: &[(u32, &RawItem)], mains: &[*const RawItem]) -> Option<TransformStack> {
    use super::transform_stack_import::{FileEntry, FileSlot, build, inverse_row};
    use crate::scene_items::item_pivot::PivotRow;
    let entries: Vec<(FileEntry, bool)> = stack
        .iter()
        .filter_map(|(_, t)| {
            let (kind, base, default) = match t.kind.as_str() {
                "translation" => (StackKind::Position, "pos", 0.),
                "rotation" => (StackKind::Rotation, "rot", 0.),
                "scale" => (StackKind::Scale, "scl", 1.),
                "transform" => {
                    let entry = FileEntry {
                        slot: FileSlot::Pivot(inverse_row(t, stack)?),
                        name: String::new(),
                        type_word: None,
                        value: DVec3::ZERO,
                    };
                    return Some((entry, false));
                }
                _ => return None,
            };
            let at = |axis: &str| number(t, &format!("{base}.{axis}")).unwrap_or(default);
            let entry = FileEntry {
                slot: pivot_row(t).map_or(FileSlot::Entry(kind), FileSlot::Pivot),
                // Added entries keep their visible name (VNAM), not the empty header name.
                name: t.visible_name.clone().unwrap_or_else(|| t.name.clone()),
                type_word: text(t, "type").map(str::to_string),
                value: DVec3::new(at("X"), at("Y"), at("Z")),
            };
            Some((entry, mains.contains(&(*t as *const RawItem))))
        })
        .collect();
    let order = stack
        .iter()
        .find(|(_, t)| pivot_row(t) == Some(PivotRow::Rotation))
        .and_then(|(_, t)| text(t, "order").and_then(rotation_order))
        .unwrap_or(crate::scene::RotationOrder::Zxy);
    build(&entries, order)
}

/// A Modo rotation order word (`zxy`).
fn rotation_order(word: &str) -> Option<crate::scene::RotationOrder> {
    use crate::scene::RotationOrder as R;
    Some(match word {
        "xyz" => R::Xyz,
        "xzy" => R::Xzy,
        "yxz" => R::Yxz,
        "yzx" => R::Yzx,
        "zxy" => R::Zxy,
        "zyx" => R::Zyx,
        _ => return None,
    })
}

/// A plain mesh item `id` named `name`, as a layer without an item
/// imports (the converted items start from it too).
pub(super) fn layer_item(id: u64, name: String, mesh: Mesh) -> Item {
    Item {
        id,
        name,
        visible: true,
        transform: Transform {
            zxy: true,
            order: None,
            ..Default::default()
        },
        mesh: mesh.into(),
        ..Default::default()
    }
}

type SplitLayers = (BTreeMap<u32, Layer>, Vec<Layer>);

/// Sort layers by their mesh item, keeping unowned layers from presets.
fn split_layers(
    layers: Vec<Layer>,
    items: &BTreeMap<u32, RawItem>,
    report: &mut Report,
    preset: bool,
) -> Result<SplitLayers> {
    let mut loose = Vec::new();
    // Layers by the mesh ITEM that owns them (resolved after the whole file).
    let mut by_item: BTreeMap<u32, Layer> = BTreeMap::new();
    for layer in layers {
        match layer.item {
            Some(id) if items.get(&id).is_some_and(|i| i.kind == "mesh") => {
                if by_item.insert(id, layer).is_some() {
                    return Err(err(
                        "ambiguous_layer_owner",
                        "Two layers name the same mesh ITEM",
                    ));
                }
            }
            _ if preset => loose.push(layer),
            _ => report.omit("mesh layers without a mesh item"),
        }
    }
    Ok((by_item, loose))
}

/// Transform items grouped by the item they move (LINK graph xfrmCore), in stack order.
pub(super) fn transform_stacks(
    items: &BTreeMap<u32, RawItem>,
) -> BTreeMap<u32, Vec<(u32, &RawItem)>> {
    let mut stacks: BTreeMap<u32, Vec<(u32, &RawItem)>> = BTreeMap::new();
    for item in items.values() {
        if !matches!(
            item.kind.as_str(),
            "translation" | "rotation" | "scale" | "shear" | "transform"
        ) {
            continue;
        }
        for (graph, target, ordinal) in &item.links {
            if graph == "xfrmCore" {
                stacks.entry(*target).or_default().push((*ordinal, item));
            }
        }
    }
    for stack in stacks.values_mut() {
        stack.sort_by_key(|(ordinal, _)| *ordinal);
    }
    stacks
}

/// Add geometry counts and labels for the imported source meshes.
fn report_meshes(scene: &Scene, report: &mut Report) {
    let mut uv = Vec::new();
    let mut materials = BTreeSet::new();
    let mut parts = BTreeSet::new();
    for item in scene
        .items
        .iter()
        .filter(|i| i.is_mesh() && i.instance_of.is_none())
    {
        report.meshes += 1;
        report.points += item.mesh.vertices.len();
        report.polygons += item.mesh.faces.len();
        if !item.visible {
            report.hidden += 1;
        }
        for name in item.mesh.uv_maps.keys() {
            uv.push(format!("{}: {name}", item.name));
        }
        for face in &item.mesh.faces {
            report.corners += face.vertices.len();
            if let Some(m) = &face.material_label {
                materials.insert(*m);
            }
            if let Some(p) = &face.part {
                parts.insert(*p);
            }
        }
    }
    report.uv_maps = uv;
    report.materials = materials.into_iter().map(String::from).collect();
    report.parts = parts.into_iter().map(String::from).collect();
}

fn scene(
    layers: Vec<Layer>,
    mut items: BTreeMap<u32, RawItem>,
    extras: Extras,
    mut report: Report,
    c: &mut Control<'_>,
    preset: bool,
) -> Result<Candidate> {
    let (mut by_item, loose) = split_layers(layers, &items, &mut report, preset)?;
    // Joints, IK goals and the skins' weight-map names (LXA-60/61/80).
    // A bend's influence isn't a joint's.
    let bends = super::mesh_op_deformer_import::take_bends(&mut items);
    let rig_plan = super::rig_import::plan(&items, &extras);
    items.extend(bends);
    let stacks = transform_stacks(&items);
    super::import_extras::report_skipped(&items, &mut report);
    let mut scene = Scene::default();
    let imported: Vec<u32> = items
        .iter()
        .filter(|(_, i)| scene_kind(&i.kind))
        .map(|(&id, _)| id)
        .collect();
    let mut locators = 0usize;
    for &id in &imported {
        c.check("scene conversion")?;
        let item = &items[&id];
        let (transform, transform_stack) =
            item_transform(stacks.get(&id).map_or(&[][..], |s| s), &mut report);
        // `allOff` hides the item and everything under it (GV-01).
        let eye = super::import_extras::eye(id, &items, &extras);
        let (visible, hides_children) = match eye {
            None | Some("default") => (true, false),
            Some("off") => (false, false),
            Some("allOff") => (false, true),
            Some(_) => {
                report.omit("visibility values other than default and off (imported visible)");
                (true, false)
            }
        };
        let parent = item
            .links
            .iter()
            .find(|(graph, target, _)| {
                graph == "parent" && items.get(target).is_some_and(|i| scene_kind(&i.kind))
            })
            .map(|(_, target, _)| u64::from(*target) + 1);
        let instance_of = instance_source(item, &items);
        let locator = matches!(item.kind.as_str(), "locator" | "groupLocator").then(|| {
            if rig_plan.joints.contains(&id) {
                crate::locator::LocatorKind::Joint
            } else if rig_plan.goals.contains(&id) {
                crate::locator::LocatorKind::IkGoal
            } else {
                crate::locator::LocatorKind::Group
            }
        });
        locators += usize::from(locator.is_some());
        let layer = by_item.remove(&id).unwrap_or_default();
        let name = if item.name.is_empty() {
            item.visible_name
                .clone()
                .unwrap_or_else(|| layer.name.clone())
        } else {
            item.name.clone()
        };
        let mesh = if item.kind == "mesh" {
            report.notes.extend(pivot_note(&name, layer.pivot));
            let renames = rig_plan.map_names.get(&id);
            let (mesh, notes) = build_mesh(layer, &name, renames)?;
            report.notes.extend(notes);
            mesh
        } else {
            if item.kind == "meshInst" && instance_of.is_none() {
                report.omit("mesh instances without a source mesh (imported empty)");
            }
            Mesh::default()
        };
        let mut out = layer_item(u64::from(id) + 1, name, mesh);
        out.source_id = Some(id);
        out.source_display_name = item.visible_name.clone();
        out.camera = (item.kind == "camera").then(|| super::cameras_lights::camera(item));
        out.light = super::cameras_lights::light(item, &items);
        out.locator = locator;
        out.hides_children = hides_children;
        out.instance_of = instance_of;
        out.replicator = (item.kind == "replicator").then(Default::default);
        out.visible = visible;
        out.parent = parent;
        out.transform = transform;
        out.transform_stack = transform_stack.map(Box::new);
        scene.items.push(out);
    }
    // A mesh preset's layers without an item: meshes in place, named after
    // the layer.
    let first = items.keys().max().map_or(1, |m| u64::from(*m) + 2);
    for (next, layer) in (first..).zip(loose) {
        c.check("scene conversion")?;
        let name = if layer.name.is_empty() {
            "Mesh".to_string()
        } else {
            layer.name.clone()
        };
        report.notes.extend(pivot_note(&name, layer.pivot));
        let (mesh, note) = build_mesh(layer, &name, None)?;
        report.notes.extend(note);
        scene.items.push(layer_item(next, name, mesh));
    }
    let joints = rig_plan.joints.len() + rig_plan.goals.len();
    if locators > joints {
        report.notes.push(format!(
            "{} locators and group locators imported as Group Locators",
            locators - joints
        ));
    }
    scene.sync_instances(None);
    drop_bad_parents(&mut scene, &mut report);
    scene.next_id = scene.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
    resolve_replicators(&mut scene, &items, &mut report);
    scene.render_camera = super::render_camera_import::base(&items, &extras);
    // Rig pieces, then keys and the scene's time (they key piece channels
    // too), then what needs the setup pose (spec lxo-import-anim-rig).
    super::user_channels::create(&mut scene, &items, &mut report);
    let pieces = super::rig_import::pieces(&mut scene, &items, &extras, &rig_plan, &mut report)?;
    super::mesh_stack_import::charge(&items, c)?;
    super::anim_import::apply(&mut scene, &items, &extras, &pieces, &mut report)?;
    super::rig_import::finish(&mut scene, &rig_plan, &mut report);
    super::schematic_import::apply(&mut scene, &items, &pieces, &mut report);
    super::import_extras::keep(&mut scene, &items, &extras);
    let first = scene
        .items
        .iter()
        .find(|i| i.visible)
        .or(scene.items.first())
        .map(|i| i.id);
    scene.select_item(first);
    c.check("candidate validation")?;
    scene.validate_for_import().map_err(|e| match e {
        crate::scene::SceneValidationError::FiniteTransformRange(detail) => {
            err("numeric_range_or_composition_error", &detail)
        }
        crate::scene::SceneValidationError::Other(detail) => err("invalid_candidate", &detail),
    })?;
    report_meshes(&scene, &mut report);
    c.check("native persistence preflight")?;
    crate::persistence::encode(&scene).map_err(|e| err("native_persistence_limit", &e))?;
    c.check("ready to commit")?;
    Ok(Candidate { scene, report })
}

/// Drops parent links to items that aren't imported, and links that loop.
fn drop_bad_parents(scene: &mut Scene, report: &mut Report) {
    let ids: BTreeSet<u64> = scene.items.iter().map(|i| i.id).collect();
    for i in 0..scene.items.len() {
        let mut seen = BTreeSet::new();
        let mut at = scene.items[i].parent;
        while let Some(p) = at {
            if !ids.contains(&p) || !seen.insert(p) || p == scene.items[i].id {
                report.omit("parent links that loop or point outside the import");
                scene.items[i].parent = None;
                break;
            }
            at = scene.item(p).and_then(|x| x.parent);
        }
    }
}

/// Turns polygons of one or two points into open lines (#1145). The file
/// may store them as ordinary polygons, but a polygon needs three points;
/// as lines they keep their points, tags and place in the list (a copied
/// edge pastes the same way, CLP-04). Provisional: no spec covers them.
/// Returns how many were turned.
fn short_polygons_as_lines(faces: &[Face], representations: &mut [PolygonRepresentation]) -> usize {
    /// A polygon needs this many points; fewer make a line.
    const POLYGON_POINTS: usize = 3;
    let mut turned = 0;
    for (face, representation) in faces.iter().zip(representations.iter_mut()) {
        let n = face.vertices.len();
        if (1..POLYGON_POINTS).contains(&n) {
            *representation = PolygonRepresentation::Polyline {
                closed: false,
                curve: crate::CurveKind::Line,
            };
            turned += 1;
        }
    }
    turned
}

/// A UV, weight or morph map chunk's name joins the layer's file order
/// (VMO-02), with the kinds `geometry` reads. `geometry` reads and checks
/// the chunk itself.
fn note_map_order(ch: &Chunk<'_>, layer: &mut Layer, c: &mut Control<'_>) {
    if ch.id != *b"VMAP" && ch.id != *b"VMAD" {
        return;
    }
    let mut r = Reader::new(ch.data, ch.offset);
    let (Ok(kind), Ok(dimension), Ok(name)) = (r.id(), r.u16(), r.string(c)) else {
        return;
    };
    let Some(kind) = vmap_read::order_kind(&kind).filter(|_| dimension > 0) else {
        return;
    };
    if !layer.map_order.contains(&(kind, name.clone())) {
        layer.map_order.push((kind, name));
    }
}

/// A skin's weight maps under its joints' names (LXA-61).
fn rename_weight_maps(mesh: &mut Mesh, renames: &BTreeMap<String, String>) {
    let a = &mut mesh.attributes;
    for (from, to) in renames {
        if let Some(values) = a.point_weights.remove(from) {
            a.point_weights.insert(to.clone(), values);
        }
        if let Some(rows) = a.corner_weights.remove(from) {
            a.corner_weights.insert(to.clone(), rows);
        }
    }
}

/// Builds one layer's mesh, with notes on what was dropped or marked.
fn build_mesh(
    mut layer: Layer,
    name: &str,
    renames: Option<&BTreeMap<String, String>>,
) -> Result<(Mesh, Vec<String>)> {
    let lines = short_polygons_as_lines(&layer.faces, &mut layer.representations);
    let mut mesh = Mesh {
        vertices: layer.points,
        faces: layer.faces.into(),
        ..Default::default()
    };
    // Weight, morph (LXA-90), colour and normal maps, selection sets and
    // subdivision weights (LXV-30); a skin's weight maps then take its
    // joints' names (LXA-61).
    let mut notes = Vec::new();
    vmap_read::apply(
        &mut mesh,
        std::mem::take(&mut layer.gathered),
        name,
        &mut notes,
    );
    if let Some(renames) = renames {
        rename_weight_maps(&mut mesh, renames);
    }
    let file_order: Vec<(MapKind, String)> = (layer.map_order.into_iter())
        .map(|(k, n)| match (k, renames.and_then(|r| r.get(&n))) {
            (MapKind::Weight, Some(to)) => (k, to.clone()),
            _ => (k, n),
        })
        .collect();
    // Every mesh carries a "Texture" UV map, empty when the file has none.
    let mut maps: BTreeSet<String> = layer.point_uvs.keys().cloned().collect();
    maps.extend(layer.corner_uvs.keys().cloned());
    maps.insert("Texture".into());
    let uvs = file_order.iter().filter(|(kind, _)| *kind == MapKind::Uv);
    let extra = super::vmap_storage::uv_maps_past_the_limit(uvs.map(|(_, name)| name.as_str()));
    if !extra.is_empty() {
        notes.push(super::vmap_storage::extra_uv_maps_note(name, extra.len()));
    }
    for name in maps.difference(&extra).cloned() {
        let points = layer.point_uvs.get(&name);
        let corners = layer.corner_uvs.get(&name);
        let rows = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(f, face)| {
                face.vertices
                    .iter()
                    .map(|&v| {
                        corners
                            .and_then(|m| m.get(&(v, f)))
                            .or_else(|| points.and_then(|m| m.get(&v)))
                            .copied()
                    })
                    .collect()
            })
            .collect();
        mesh.uv_maps.insert(name, rows);
    }
    crate::scene_items::vertex_map_order::record_file_orders(&mut mesh, &file_order);
    if mesh
        .faces
        .iter()
        .zip(&layer.representations)
        .any(|(_, r)| *r != PolygonRepresentation::Face)
    {
        mesh.attributes.representations = layer.representations;
    }
    // Modo keeps zero-area polygons and non-manifold edges; so does
    // Operandi, marked the way every other importer marks them.
    if lines > 0 {
        notes.push(format!(
            "{name}: {lines} polygon(s) with only one or two points imported as lines"
        ));
    }
    crate::interchange::finish_mesh(&mut mesh, name, &mut notes).map_err(|e| {
        err(
            "invalid_mesh",
            &format!("A mesh could not be imported: {e}"),
        )
    })?;
    Ok((mesh, notes))
}
