//! The Instance Set (Particles & Replicator concept step 1):
//! what an Instancer hands every consumer, one row per copy it shows.
//! Each row has the copy's stable instance id, the item copied, its world
//! matrix and its offset from its point (`Copy`), the time it reads, its
//! shading random number, and what its point carried in the point stream
//! (time attributes, `color`, any other named attribute).
//!
//! The viewport, Cycles and the USD export still read the evaluated
//! scene's Mesh Instances that `replicator::expand` makes from the same
//! copies; the set is the one place a consumer can read every copy's
//! values without rebuilding them (copy picking, scripts, and later the
//! renderers directly).
use super::point_set::{Column, PointSet, attr};
use super::replicator::Copy;
use crate::Scene;
use crate::time_tick::Tick;
use glam::DVec3;
use std::collections::BTreeMap;

/// What a copy's point carries besides its place, for the Instancer's
/// stages after placement.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyExtra {
    /// Seconds subtracted from the copy's time (`time_offset`).
    pub time_offset: f64,
    /// A factor on the copy's playback speed (`time_scale`).
    pub time_scale: f64,
    /// The point's `color`, when the stream has one.
    pub color: Option<DVec3>,
    /// The point's index in the stream it came from.
    pub point: usize,
}

impl Default for CopyExtra {
    fn default() -> Self {
        Self {
            time_offset: 0.,
            time_scale: 1.,
            color: None,
            point: 0,
        }
    }
}

/// The attributes the Instancer reads from its point stream; a cloud
/// read for an Instancer leaves its other maps out.
pub(crate) const INSTANCER_READS: [&str; 4] = [
    attr::VISIBLE,
    attr::TIME_OFFSET,
    attr::TIME_SCALE,
    attr::COLOR,
];

/// The columns of [`INSTANCER_READS`] in one point set, looked up once
/// rather than by name at every point.
pub(crate) struct StreamReads<'a> {
    visible: Option<&'a Column>,
    time_offset: Option<&'a Column>,
    time_scale: Option<&'a Column>,
    color: Option<&'a Column>,
}

impl<'a> StreamReads<'a> {
    pub(crate) fn of(set: &'a PointSet) -> Self {
        let get = |name| set.attributes.get(name);
        Self {
            visible: get(attr::VISIBLE),
            time_offset: get(attr::TIME_OFFSET),
            time_scale: get(attr::TIME_SCALE),
            color: get(attr::COLOR),
        }
    }

    /// Whether point `v`'s `visible` is under 0.5.
    pub(crate) fn hidden(&self, v: usize) -> bool {
        self.visible
            .and_then(|c| c.number(v))
            .is_some_and(|x| x < 0.5)
    }

    /// Whether the set carries any of them.
    pub(crate) fn any(&self) -> bool {
        self.visible.is_some()
            || self.time_offset.is_some()
            || self.time_scale.is_some()
            || self.color.is_some()
    }

    /// Point `v`'s extras.
    pub(crate) fn extra(&self, v: usize) -> CopyExtra {
        CopyExtra {
            time_offset: self.time_offset.and_then(|c| c.number(v)).unwrap_or(0.),
            time_scale: self.time_scale.and_then(|c| c.number(v)).unwrap_or(1.),
            color: self.color.and_then(|c| c.vector(v)),
            point: v,
        }
    }
}

impl CopyExtra {
    /// Whether the point shifts or scales the copy's time.
    pub fn has_time(&self) -> bool {
        self.time_offset != 0. || self.time_scale != 1.
    }
}

/// An Instancer's copies with every value a consumer reads, one row each.
#[derive(Clone, Debug, Default)]
pub struct InstanceSet {
    pub replicator: u64,
    pub copies: Vec<Copy>,
    pub extras: Vec<CopyExtra>,
    /// The time each copy reads; empty when every copy reads the scene's.
    pub times: Vec<Tick>,
    /// Each copy's shading random number (Cycles' Object Info Random is
    /// this over `u32::MAX`).
    pub randoms: Vec<u32>,
    /// Every named attribute of the copies' points, one value per copy.
    pub attributes: BTreeMap<String, Column>,
}

impl InstanceSet {
    pub fn len(&self) -> usize {
        self.copies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    /// The row of the copy with instance id `id`.
    pub fn row(&self, id: u64) -> Option<usize> {
        self.copies.iter().position(|c| c.id == id)
    }

    /// Row `i`'s colour: its point's `color`, else none.
    pub fn color(&self, i: usize) -> Option<DVec3> {
        self.extras.get(i)?.color
    }
}

/// Instancer `rep`'s Instance Set: for renders (`display` off, Density)
/// or the viewport (Display Density). Empty when it shows nothing.
pub fn instance_set(scene: &Scene, rep: u64, display: bool) -> InstanceSet {
    let Some(settings) = scene.item(rep).and_then(|i| i.replicator.as_deref()) else {
        return InstanceSet::default();
    };
    let (copies, extras, _, times) = super::replicator::timed_copies_ex(scene, rep, display);
    let stream =
        super::point_set::of_item(scene, settings.point_source, super::replicator::MAX_COPIES);
    let extras = extras.unwrap_or_else(|| plain_extras(&copies, stream.as_ref()));
    let randoms = copies
        .iter()
        .map(|c| super::replicator::copy_shading_random(settings.seed, rep, c.id, None))
        .collect();
    let attributes = stream.map_or_else(BTreeMap::new, |set| gathered_attributes(&set, &extras));
    InstanceSet {
        replicator: rep,
        copies,
        extras,
        times,
        randoms,
        attributes,
    }
}

/// Extras for copies whose stream carries none of [`INSTANCER_READS`]:
/// the defaults, with each copy's point found by its id.
fn plain_extras(copies: &[Copy], stream: Option<&PointSet>) -> Vec<CopyExtra> {
    let index: crate::fxhash::FxHashMap<u64, usize> = stream
        .map(|set| {
            set.ids
                .iter()
                .enumerate()
                .map(|(v, &id)| (id, v))
                .rev()
                .collect()
        })
        .unwrap_or_default();
    copies
        .iter()
        .map(|c| CopyExtra {
            point: index.get(&c.id).copied().unwrap_or(0),
            ..CopyExtra::default()
        })
        .collect()
}

/// The source stream's named attributes, read at each copy's point.
fn gathered_attributes(set: &PointSet, extras: &[CopyExtra]) -> BTreeMap<String, Column> {
    set.attributes
        .iter()
        .map(|(name, column)| {
            let fill = attr::default_of(name);
            let at = extras.iter().map(|x| x.point);
            let picked = match column {
                Column::Number(v) => {
                    Column::Number(at.map(|i| v.get(i).copied().unwrap_or(fill)).collect())
                }
                Column::Vector(v) => Column::Vector(
                    at.map(|i| v.get(i).copied().unwrap_or(DVec3::splat(fill)))
                        .collect(),
                ),
            };
            (name.clone(), picked)
        })
        .collect()
}
