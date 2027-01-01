//! LXO import of the falloffs on Mesh Operations (LMO-60 to 63, 90 to 101):
//! the falloff item linked (`tool`) to a step becomes a falloff item in the
//! step's Falloffs. One item can shape several steps, as in the file.
//!
//! The file reads a falloff's world place in the mesh's own coordinates
//! (LMO-90); here it is the falloff's own place that is read there. So one
//! whose parent isn't at the origin comes in without that parent, at its
//! world place. Strength is a second row that multiplies, in a falloff group.
//! What isn't measured or has no match here is named in the report and its
//! step comes in switched off: without the falloff it would change the whole
//! mesh.
use super::Report;
use super::mesh_stack_import::Setting;
use super::phase1::{Extras, RawItem, Value, item_transform, transform_stacks};
use crate::animation::ChannelKey;
use crate::item_transform_ops::decompose;
use crate::mesh_stack::MeshOp;
use crate::meshop_tool_chain::{
    ChainLink, FALLOFF_GROUP_LABEL, FalloffBlend, FalloffItem, is_shaped, takes_falloff,
};
use crate::meshop_weight_map_falloff::{WeightMapFalloff, takes_weight_map_falloff};
use crate::{
    Falloff, FalloffShape, FalloffSymmetric, LinearFalloff, RadialFalloff, Scene, ShapeWeights,
};
use glam::{DMat4, DVec3};
use std::collections::BTreeMap;

/// Why a falloff can't come in: a value nothing here expects.
pub(super) const LOST: &str = "with settings Operandi can't read";
const AXES: [&str; 3] = ["X", "Y", "Z"];
/// The keys of the gradient a falloff starts with.
const START_GRADIENT: [(f64, f64); 2] = [(0., 0.), (1., 1.)];
/// How far a parent's place may be from the origin's to count as there.
const SAME: f64 = 1e-9;

/// Whether an item of type `kind` is a falloff, known here or not (LMO-101).
pub(super) fn is_falloff(kind: &str) -> bool {
    kind.starts_with("falloff.") || matches!(kind, "blend.falloff" | "curveParam" | "probeFalloff")
}

/// The falloffs made so far, by the file's items.
#[derive(Default)]
pub(super) struct Falloffs(BTreeMap<u32, Result<Made, &'static str>>);

/// One of the file's falloffs here.
#[derive(Clone)]
struct Made {
    /// The falloff item.
    item: u64,
    /// What a step links: the item, or the group that adds its Strength.
    link: u64,
    invert: bool,
    /// Off, so it weighs 1 everywhere (LMO-98).
    off: bool,
    /// It, or its group, reads points by number.
    by_number: bool,
    /// The axis its range runs along, for a Linear one.
    axis: Option<usize>,
    /// It left its parent, so its place is no longer the file's.
    moved: bool,
}

/// What the falloffs are made from.
pub(super) struct Source<'a> {
    pub(super) items: &'a BTreeMap<u32, RawItem>,
    pub(super) extras: &'a Extras,
}

impl Source<'_> {
    fn value(&self, item: &RawItem, key: &str) -> Option<Value> {
        Setting::read(&[item], self.extras, key).map(|s| s.value.clone())
    }
    pub(super) fn number(&self, item: &RawItem, key: &str, start: f64) -> Option<f64> {
        match self.value(item, key) {
            Some(Value::Number(n)) => Some(n).filter(|n| n.is_finite()),
            Some(Value::Text(_)) => None,
            None => Some(start),
        }
    }
    pub(super) fn text(&self, item: &RawItem, key: &str, start: &str) -> Option<String> {
        match self.value(item, key) {
            Some(Value::Text(t)) => Some(t),
            Some(Value::Number(_)) => None,
            None => Some(start.to_owned()),
        }
    }

    /// Whether `item`'s own switch is on.
    pub(super) fn is_on(&self, item: &RawItem) -> bool {
        self.number(item, "enable", 1.) != Some(0.)
    }

    /// LMO-92 to 94.
    fn linear(&self, item: &RawItem) -> Result<(Falloff, usize), &'static str> {
        let axis = self.number(item, "linearAxis", 2.).ok_or(LOST)?;
        let axis = (0..3).find(|a| *a as f64 == axis).ok_or(LOST)?;
        let mut end = DVec3::ZERO;
        end[axis] = self.number(item, "range", 1.).ok_or(LOST)?;
        // Ours are named after the other end of the curve.
        let shape = match &*self.text(item, "decayMode", "linear").ok_or(LOST)? {
            "linear" => FalloffShape::Linear,
            "easeIn" => FalloffShape::EaseOut,
            "easeOut" => FalloffShape::EaseIn,
            "smooth" => FalloffShape::Smooth,
            _ => return Err(LOST),
        };
        let mirror = self.number(item, "mirror", 0.).ok_or(LOST)? != 0.;
        let falloff = Falloff::Linear(LinearFalloff {
            end,
            shape,
            symmetric: if mirror {
                FalloffSymmetric::End
            } else {
                FalloffSymmetric::None
            },
            ..Default::default()
        });
        Ok((falloff, axis))
    }

    /// LMO-95. Power and Gaussian never reach 0, which none of ours does.
    fn radial(&self, item: &RawItem) -> Result<Falloff, &'static str> {
        match &*self.text(item, "decayMode", "smooth").ok_or(LOST)? {
            "smooth" => {}
            "power" | "gaussian" => return Err("of the Radial type with Power or Gaussian decay"),
            _ => return Err(LOST),
        }
        let mut size = DVec3::ONE;
        for (axis, name) in AXES.iter().enumerate() {
            let radius = self.number(item, &format!("radius.{name}"), 1.);
            // A radius of 0 isn't measured.
            size[axis] = radius.filter(|r| *r > 0.).ok_or(LOST)?;
        }
        let core = self.number(item, "core", 0.);
        Ok(Falloff::Radial(RadialFalloff {
            size,
            shape: FalloffShape::Smooth,
            solid_core: core.filter(|c| (0. ..1.).contains(c)).ok_or(LOST)?,
            ..Default::default()
        }))
    }

    /// Whether `item` has a gradient that isn't the one it starts with, which
    /// changes nothing (LMO-94).
    pub(super) fn has_gradient(&self, item: &RawItem) -> bool {
        let actions = &self.extras.actions;
        [&actions.edit, &actions.scene, &actions.setup]
            .into_iter()
            .filter_map(|layer| layer.grads.get(&item.id))
            .flat_map(BTreeMap::values)
            .any(|number| {
                let curve = self.extras.envelopes.get(number);
                let keys = curve.map_or(&[][..], |c| &c.keys);
                let same = keys.len() == START_GRADIENT.len()
                    && keys.iter().zip(START_GRADIENT).all(|(key, start)| {
                        let sides = [key.incoming, key.outgoing];
                        (key.time, key.value) == start
                            && key.broken == 0
                            && sides.iter().all(|side| side.slope == 0.)
                    });
                !same
            })
    }

    /// Makes `item`'s falloff.
    fn make(
        &self,
        scene: &mut Scene,
        item: &RawItem,
        report: &mut Report,
    ) -> Result<Made, &'static str> {
        const FULL: &str = "past the most items a scene holds";
        let mut map = None;
        let mut axis = None;
        let falloff = match &*item.kind {
            "falloff.linear" => {
                let (falloff, along) = self.linear(item)?;
                axis = Some(along);
                falloff
            }
            "falloff.radial" => self.radial(item)?,
            "falloff.weight" => {
                let name = self.text(item, "map", "").unwrap_or_default();
                map = Some(WeightMapFalloff {
                    map: Some(name).filter(|n| !n.trim().is_empty()),
                    ..Default::default()
                });
                Falloff::Linear(LinearFalloff::default())
            }
            _ => return Err("of a type Operandi doesn't have"),
        };
        if !matches!(
            self.text(item, "deformMode", "world").as_deref(),
            Some("world" | "local")
        ) {
            return Err("that work about one axis (their Mode)");
        }
        if self.has_gradient(item) {
            return Err("with a changed gradient");
        }
        let strength = self.number(item, "strength", 1.).ok_or(LOST)?;
        let invert = self.number(item, "invert", 0.).ok_or(LOST)? != 0.;
        let off = self.number(item, "enableFalloff", 1.).ok_or(LOST)? == 0.;
        let (transform, moved) = self.place(scene, item)?;
        let layers = ShapeWeights::new(falloff, Vec::new()).map_err(|_| LOST)?;
        let id = scene.add_falloff_item(None, layers).map_err(|_| FULL)?;
        let by_number = map.is_some() || strength != 1.;
        let made = scene.item_mut(id).expect("just added");
        let name = item.label();
        if !name.is_empty() {
            made.name = name;
        } else if let Some(map) = &map {
            made.name = map.item_name();
        }
        made.transform = transform;
        let eye = super::import_extras::eye(item.id, self.items, self.extras);
        made.visible = !matches!(eye, Some("off" | "allOff"));
        made.falloff.as_mut().expect("a falloff").weight_map = map;
        if moved {
            report.omit("parents of mesh operation falloffs (they come in where they stand now)");
        }
        let link = if strength == 1. {
            id
        } else {
            strengthened(scene, id, strength).ok_or(FULL)?
        };
        Ok(Made {
            item: id,
            link,
            invert,
            off,
            by_number,
            axis,
            moved,
        })
    }

    /// Where `item` stands (LMO-90), and whether that isn't its own place.
    pub(super) fn place(
        &self,
        scene: &Scene,
        item: &RawItem,
    ) -> Result<(crate::Transform, bool), &'static str> {
        let stacks = transform_stacks(self.items);
        let rows = stacks.get(&item.id).map_or(&[][..], |s| s);
        let (own, stack) = item_transform(rows, &mut Report::default());
        let world = super::dynamics_import::world(scene, self.items, item.id);
        if stack.is_none() && near(world, own.matrix()) {
            return Ok((own, false));
        }
        match decompose(world, &own) {
            Some(placed) => Ok((placed, true)),
            None => Err("a scaled parent skews"),
        }
    }
}

/// The item that row `modo` places, when `name` is one of the row's own
/// numbers and it isn't a pivot.
pub(super) fn core_row(items: &BTreeMap<u32, RawItem>, modo: u32, name: &str) -> Option<u32> {
    let row = items.get(&modo)?;
    let core = matches!(&*row.kind, "translation" | "rotation" | "scale")
        && super::phase1::text(row, "type").is_none_or(|t| t == "core")
        && super::transform_stack_import::pivot_row(row).is_none();
    crate::animation::transform_part(name)?;
    row.link("xfrmCore").filter(|_| core)
}

fn near(a: DMat4, b: DMat4) -> bool {
    let (a, b) = (a.to_cols_array(), b.to_cols_array());
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= SAME)
}

/// A group that multiplies falloff `falloff` by `strength` (LMO-96): a
/// Weight Map Falloff without a map weighs its Strength everywhere.
fn strengthened(scene: &mut Scene, falloff: u64, strength: f64) -> Option<u64> {
    let mut add = |name: &str, change: &dyn Fn(&mut FalloffItem)| {
        let layers = ShapeWeights::new(Falloff::Linear(LinearFalloff::default()), Vec::new());
        let id = scene.add_falloff_item(None, layers.ok()?).ok()?;
        let name = scene.free_name(name);
        let item = scene.item_mut(id)?;
        item.name = name;
        change(item.falloff.as_mut()?);
        Some(id)
    };
    let amount = add("Strength", &|f| {
        f.weight_map = Some(WeightMapFalloff {
            map: None,
            strength,
        });
    })?;
    let rows = vec![
        ChainLink::new(falloff),
        ChainLink::with_blend(amount, FalloffBlend::Multiply),
    ];
    add(FALLOFF_GROUP_LABEL, &|f| f.group = Some(rows.clone()))
}

impl Falloffs {
    /// Links the falloffs among `linked`, the lowest `tool` number first, to
    /// `op`. Returns why the step can't have the one that counts.
    pub(super) fn link(
        &mut self,
        source: &Source<'_>,
        scene: &mut Scene,
        op: &mut MeshOp,
        linked: &[&RawItem],
        report: &mut Report,
    ) -> Result<(), &'static str> {
        let Some((first, others)) = linked.split_first() else {
            return Ok(());
        };
        // Only the first counts (LMO-61).
        for _ in others {
            report.omit("mesh operation falloffs behind another one (they have no effect)");
        }
        let kind = op.kind.type_id();
        if !takes_falloff(kind) {
            return Err("on a step without Falloffs here");
        }
        let made = self
            .0
            .entry(first.id)
            .or_insert_with(|| source.make(scene, first, report))
            .clone()?;
        if made.by_number && !takes_weight_map_falloff(kind) {
            return Err("with a Strength or a weight map on a step that makes a shape");
        }
        if !made.off && !is_shaped(kind) {
            return Err("on steps that falloffs don't shape here yet");
        }
        op.falloffs.push(ChainLink {
            enable: !made.off,
            invert: made.invert,
            ..ChainLink::new(made.link)
        });
        Ok(())
    }

    /// Where a key on Modo item `modo`'s channel `name` goes, when that item
    /// is an imported falloff or places one (LMO-100).
    pub(super) fn channel(
        &self,
        items: &BTreeMap<u32, RawItem>,
        modo: u32,
        name: &str,
    ) -> Option<ChannelKey> {
        let made = |id: &u32| self.0.get(id)?.as_ref().ok();
        if let Some(falloff) = made(&modo) {
            let channel = match (name, name.strip_prefix("radius."), falloff.axis) {
                ("range", _, Some(axis)) => format!("end{}", AXES[axis]),
                (_, Some(axis), None) => format!("size{axis}"),
                ("core", _, None) => "solidCore".to_owned(),
                _ => return None,
            };
            return Some(ChannelKey::new(falloff.item, &channel));
        }
        let falloff = made(&core_row(items, modo, name)?)?;
        (!falloff.moved).then(|| ChannelKey::new(falloff.item, name))
    }
}
