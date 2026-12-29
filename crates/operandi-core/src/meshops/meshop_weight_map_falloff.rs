//! Weight Map Falloff on Mesh Stack operations (spec
//! weight-map-falloff-meshops-2026-12-14, WMF-01..31; GitHub #1376).
//!
//! A falloff item whose [`FalloffItem::weight_map`] is set weighs each
//! point of the op's input by its value in the weight map the falloff
//! names (WMF-03), not the map selected in the vertex map list. The value
//! is raw: signed and unclamped (WMF-04). A point with no value weighs 0
//! (WMF-05), None chosen weighs every point 1 (WMF-06), and a map the
//! mesh doesn't have weighs every point 0 (WMF-07). Strength multiplies
//! (WMF-08). The row's Invert is `1 − w`, unclamped, applied before
//! Strength (WMF-09, WMF-Q1 provisional). Enable, Invert and Blend stay on
//! the op's row, as for every falloff (F-2).
//!
//! It reads points by number, so only ops that weigh their input points
//! use it ([`ToolChain::point_weights`]): Polygon Bevel, Smooth Shift and
//! ops that move points. Primitives and the type ops weigh positions; it
//! isn't offered there and does nothing there (WMF-Q6, Jason 2026-12-14).
//! A list with a Weight Map row keeps its blended weight unclamped, so
//! negative and above-1 weights still work (WMF-31/Q7, Jason 2026-12-14);
//! lists without one clamp as before (F-3, F-4).
//!
//! Not built yet: the Gradient curve (WMF-11, left out of v1 per WMF-Q2),
//! Polygon Bevel's Falloff Weight modes and zero-corner skip (WMF-20/21),
//! Polygon Extrude (WMF-24) and Set Weight (WMF-25).
use crate::mesh_stack_editor::OpRef;
use crate::meshop_tool_chain::{ChainFalloff, FalloffItem, ToolChain, Weight, new_row};
use crate::{Editor, Mesh, Result, Scene};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The kind's name, as the Add list and new items show it (WMF-01).
pub const WEIGHT_MAP_FALLOFF_LABEL: &str = "Weight Map Falloff";
/// The item name's map part when no map is chosen (WMF-01).
const NO_MAP: &str = "None";
/// Strength's starting value, 100 % (WMF-02).
const FULL_STRENGTH: f64 = 1.;

/// Op types that weigh positions, not points by number: primitives,
/// curve primitives and the type ops. A Weight Map Falloff isn't offered
/// on them (WMF-Q6, Jason 2026-12-14).
const POSITION_ONLY_PREFIXES: [&str; 3] = ["curve.", "prim.", "typeop."];

/// Whether an op of type `type_id` can take a Weight Map Falloff
/// (WMF-Q6, Jason 2026-12-14): every Falloffs-slot op but the primitives.
pub fn takes_weight_map_falloff(type_id: &str) -> bool {
    crate::meshop_tool_chain::takes_falloff(type_id)
        && !POSITION_ONLY_PREFIXES
            .iter()
            .any(|p| type_id.starts_with(p))
}

/// A Weight Map Falloff's own settings (WMF-02). Enable and Invert are
/// the op row's (F-2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeightMapFalloff {
    /// The weight map it reads, by name; `None` weighs every point 1
    /// (WMF-06).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// Multiplies every weight; 1 = 100 % (WMF-08).
    #[serde(default = "full_strength")]
    pub strength: f64,
}
fn full_strength() -> f64 {
    FULL_STRENGTH
}
impl Default for WeightMapFalloff {
    fn default() -> Self {
        Self {
            map: None,
            strength: FULL_STRENGTH,
        }
    }
}
impl WeightMapFalloff {
    pub fn validate(&self) -> Result<()> {
        if !self.strength.is_finite() {
            return Err("Strength must be a number".into());
        }
        if self.map.as_deref().is_some_and(|m| m.trim().is_empty()) {
            return Err("The weight map name can't be empty".into());
        }
        Ok(())
    }
    /// The item name for this map: "Weight Map Falloff (W1)", or
    /// "(None)" with no map (WMF-01).
    pub fn item_name(&self) -> String {
        format!(
            "{WEIGHT_MAP_FALLOFF_LABEL} ({})",
            self.map.as_deref().unwrap_or(NO_MAP)
        )
    }
    /// The map this falloff reads on `mesh`: `Ok(None)` when no map is
    /// chosen, `Err(())` when the mesh hasn't got it.
    fn values<'m>(
        &self,
        mesh: &'m Mesh,
    ) -> std::result::Result<Option<&'m BTreeMap<u32, f64>>, ()> {
        match &self.map {
            None => Ok(None),
            Some(name) => mesh.attributes.point_weights.get(name).map(Some).ok_or(()),
        }
    }
}

/// One row, ready to weigh points.
enum Row<'a> {
    /// A falloff that weighs positions.
    Place(Weight<'a>),
    /// WMF-04..07: a raw value per point, or one value for every point; a
    /// kit's falloff reads its weights the same way.
    Map(MapRead<'a>, f64),
    /// A group's rows (MSS-80).
    Group(Vec<(&'a ChainFalloff, Row<'a>)>),
}
enum MapRead<'a> {
    Values(&'a BTreeMap<u32, f64>),
    Every(f64),
    /// By point number.
    Points(&'a [f64]),
}

impl ChainFalloff {
    /// Whether this row's weights aren't kept to 0..1: it is, or a group
    /// row holds, a Weight Map Falloff or a kit's that goes below 0.
    pub fn reads_map(&self) -> bool {
        self.map.is_some()
            || self.kit.as_ref().is_some_and(|kit| kit.signed())
            || self.group.iter().any(ChainFalloff::reads_map)
    }
    fn row<'a>(&'a self, mesh: &'a Mesh) -> Row<'a> {
        if let Some(map) = &self.map {
            let read = match map.values(mesh) {
                Ok(Some(values)) => MapRead::Values(values),
                Ok(None) => MapRead::Every(1.),
                Err(()) => MapRead::Every(0.),
            };
            return Row::Map(read, map.strength);
        }
        if let Some(kit) = &self.kit {
            return Row::Map(MapRead::Points(kit.weights()), FULL_STRENGTH);
        }
        if self.group.is_empty() {
            return Row::Place(self.weight());
        }
        Row::Group(rows(&self.group, mesh))
    }
}

fn rows<'a>(list: &'a [ChainFalloff], mesh: &'a Mesh) -> Vec<(&'a ChainFalloff, Row<'a>)> {
    list.iter().map(|f| (f, f.row(mesh))).collect()
}

/// Point `i` at `p`: the rows blended bottom first (F-3, F-4). A Weight
/// Map row's weight is inverted, then scaled by Strength, never clamped
/// (WMF-09, WMF-Q1); other rows clamp to 0..1 and then invert, as before.
/// A list with a Weight Map row in it isn't clamped as it blends
/// (WMF-Q7). `None` with no rows.
fn blend(list: &[(&ChainFalloff, Row)], i: u32, p: DVec3) -> Option<f64> {
    let unclamped = list.iter().any(|(f, _)| f.reads_map());
    let mut so_far = None;
    for (f, row) in list {
        let w = match row {
            Row::Map(read, strength) => {
                let raw = match read {
                    MapRead::Values(values) => values.get(&i).copied().unwrap_or(0.),
                    MapRead::Every(w) => *w,
                    MapRead::Points(weights) => weights.get(i as usize).copied().unwrap_or(0.),
                };
                (if f.invert { 1. - raw } else { raw }) * strength
            }
            Row::Place(weight) => clamped(weight(p), f.invert),
            Row::Group(inner) => {
                let w = blend(inner, i, p).unwrap_or(1.);
                if f.reads_map() {
                    if f.invert { 1. - w } else { w }
                } else {
                    clamped(w, f.invert)
                }
            }
        };
        so_far = Some(match so_far {
            None => w,
            Some(s) if unclamped => f.blend.combine(s, w),
            Some(s) => f.blend.apply(s, w),
        });
    }
    so_far
}

fn clamped(w: f64, invert: bool) -> f64 {
    let w = w.clamp(0., 1.);
    if invert { 1. - w } else { w }
}

impl ToolChain {
    /// The chain's weight at each point of `mesh` (in its own space): the
    /// rows blended as [`crate::meshop_tool_chain::blend_rows`] does, with
    /// Weight Map rows reading the points' values (WMF-03..09). 0 for
    /// every point with no falloff.
    pub fn point_weights(&self, mesh: &Mesh) -> Vec<f64> {
        let list = rows(&self.falloffs, mesh);
        mesh.vertices
            .iter()
            .enumerate()
            .map(|(i, &p)| blend(&list, i as u32, p).unwrap_or(0.))
            .collect()
    }
    /// Whether any row reads a weight map.
    pub fn reads_map(&self) -> bool {
        self.falloffs.iter().any(ChainFalloff::reads_map)
    }
}

impl Scene {
    /// Whether any falloff item is a Weight Map Falloff (native
    /// version 132).
    pub fn has_weight_map_falloffs(&self) -> bool {
        self.items
            .iter()
            .any(|i| i.falloff.as_ref().is_some_and(|f| f.weight_map.is_some()))
    }
}

impl Editor {
    /// FalloffEdit::AddWeightMap: a new Weight Map Falloff as a new row
    /// on top of `op`'s Falloffs, reading no map yet (WMF-01/02). One
    /// undo step. Returns its id.
    pub(crate) fn meshop_add_weight_map_falloff(&mut self, op: OpRef) -> Result<u64> {
        self.require_idle()?;
        self.chain_mut(op)?;
        let type_id = self
            .scene
            .item(op.item)
            .and_then(|i| i.mesh_stack.as_ref())
            .and_then(|s| s.ops.iter().find(|o| o.id == op.op))
            .map(|o| o.kind.type_id().to_owned())
            .unwrap_or_default();
        if !takes_weight_map_falloff(&type_id) {
            return Err(format!(
                "A {WEIGHT_MAP_FALLOFF_LABEL} weighs points by number; this operation \
                 weighs positions"
            ));
        }
        let before = self.scene.clone();
        let layers = crate::ShapeWeights::new(
            crate::meshop_tool_chain::FalloffKind::Linear.fitted(&Default::default()),
            Vec::new(),
        )?;
        let id = self.scene.add_falloff_item(Some(op.item), layers)?;
        let settings = WeightMapFalloff::default();
        let name = self.scene.free_name(&settings.item_name());
        if let Some(item) = self.scene.item_mut(id) {
            item.name = name;
            item.falloff = Some(Box::new(FalloffItem {
                weight_map: Some(settings),
                ..*item.falloff.take().expect("a new falloff item")
            }));
        }
        let chain = self.chain_mut(op)?;
        chain.push(new_row(chain, id));
        self.record(format!("Add {WEIGHT_MAP_FALLOFF_LABEL}"), before);
        Ok(id)
    }

    /// FalloffEdit::SetWeightMap: a Weight Map Falloff's map (`Some(None)`
    /// = None) and Strength; `None` keeps that setting. The item's name
    /// follows the map while it still has the name it was given
    /// (WMF-01). One undo step; nothing when nothing changes.
    pub(crate) fn meshop_set_weight_map_falloff(
        &mut self,
        falloff: u64,
        map: Option<Option<String>>,
        strength: Option<f64>,
    ) -> Result<()> {
        self.require_idle()?;
        let item = self.scene.item(falloff).ok_or("That item doesn't exist")?;
        let was = item
            .falloff
            .as_ref()
            .and_then(|f| f.weight_map.clone())
            .ok_or("That item isn't a Weight Map Falloff")?;
        let next = WeightMapFalloff {
            map: map.unwrap_or_else(|| was.map.clone()),
            strength: strength.unwrap_or(was.strength),
        };
        next.validate()?;
        if next == was {
            return Ok(());
        }
        let renamed = (item.name == was.item_name()).then(|| next.item_name());
        let before = self.scene.clone();
        let renamed = renamed.map(|n| self.scene.free_name(&n));
        let item = self.scene.item_mut(falloff).expect("checked");
        if let Some(name) = renamed {
            item.name = name;
        }
        let label = format!("{} Values", item.name);
        item.falloff.as_mut().expect("checked").weight_map = Some(next);
        self.record(label, before);
        Ok(())
    }
}
