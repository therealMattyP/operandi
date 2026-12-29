//! Per-instance time for deformation (RP2-Q09 follow-up, provisional;
//! Leo, 2026-12-22): a copy whose time differs from the scene's shows its
//! prototype's mesh as the prototype's Mesh Stack makes it at the copy's
//! time, so deformers, skinning (a rig's joints posed at that time), MDD
//! caches and other time-dependent ops play offset per copy too, not only
//! the transforms.
//!
//! Each distinct (time, item) is evaluated once per expansion: the
//! document is posed at that time (keys, then the rig) and the item's
//! stack runs there through a Mesh Stack runtime kept for that time, so
//! the next frame reuses whatever ops didn't change. Copies at the same
//! time share one mesh (and one viewport batch). Items without a Mesh
//! Stack keep sharing the prototype's mesh, as before.
//!
//! Not covered: simulated cloth, smoke and particle shapes (they show
//! their current frame for every copy), and a live patch's tessellation
//! on a timed mesh.
use crate::time_tick::Tick;
use crate::{Item, MeshSlot, Scene};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Most per-time runtimes kept between frames: one per pose an Instancer
/// can ask for, twice over for a second Instancer's times.
const KEPT_RUNTIMES: usize = 2 * super::instance_time::MAX_POSES;

/// The Mesh Stack runtimes of recent copy times, oldest first.
static RUNTIMES: Mutex<Vec<(Tick, crate::mesh_stack::Runtime)>> = Mutex::new(Vec::new());

/// The runtime kept for `time`, made when there is none.
fn runtime(time: Tick) -> crate::mesh_stack::Runtime {
    let mut kept = RUNTIMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = kept.iter().position(|(t, _)| *t == time) {
        let entry = kept.remove(at);
        let runtime = entry.1.clone();
        kept.push(entry);
        return runtime;
    }
    if kept.len() >= KEPT_RUNTIMES {
        kept.remove(0);
    }
    let runtime = crate::mesh_stack::Runtime::default();
    kept.push((time, runtime.clone()));
    runtime
}

/// Timed meshes for one expansion of the Instancers.
pub(crate) struct TimedMeshes<'a> {
    /// The document scene (Base Meshes and their stacks).
    doc: &'a Scene,
    /// The document posed at each time asked for.
    posed: BTreeMap<Tick, Scene>,
    meshes: BTreeMap<(Tick, u64), Option<MeshSlot>>,
}

impl<'a> TimedMeshes<'a> {
    pub(crate) fn new(doc: &'a Scene) -> Self {
        Self {
            doc,
            posed: BTreeMap::new(),
            meshes: BTreeMap::new(),
        }
    }

    /// Gives copy `copy` of document item `source` the mesh `source`'s
    /// stack makes at `time`, as a mesh of its own (no longer an
    /// instance). Leaves it alone at the scene's own time or when the
    /// source has no stack.
    pub(crate) fn swap(&mut self, copy: &mut Item, source: u64, time: Tick) {
        if let Some(mesh) = self.mesh(source, time) {
            copy.mesh = mesh;
            copy.instance_of = None;
        }
    }

    /// The document at `time`.
    pub(crate) fn posed(&mut self, time: Tick) -> &Scene {
        let doc = self.doc;
        self.posed.entry(time).or_insert_with(|| pose(doc, time))
    }

    /// The mesh `source`'s stack makes at `time`; `None` at the scene's own
    /// time or without a stack.
    pub(crate) fn mesh(&mut self, source: u64, time: Tick) -> Option<MeshSlot> {
        if time == self.doc.time.current
            || self
                .doc
                .item(source)
                .is_none_or(|i| i.mesh_stack.is_none() || !i.is_mesh())
        {
            return None;
        }
        if let Some(known) = self.meshes.get(&(time, source)) {
            return known.clone();
        }
        let posed = self.posed(time);
        let made = posed
            .item(source)
            .and_then(|item| runtime(time).current(posed, item))
            .map(|e| MeshSlot::from(e.mesh));
        self.meshes.insert((time, source), made.clone());
        made
    }
}

/// `doc` at `time`: its keys, then its rig.
fn pose(doc: &Scene, time: Tick) -> Scene {
    let mut posed = crate::animation::evaluate_at(doc, time).into_owned();
    posed.time.current = time;
    if !posed.animation.rig.pieces.is_empty()
        && let Some(rigged) =
            crate::rig_eval::apply(&posed, &crate::rig_eval::evaluate(&posed), false)
    {
        posed = rigged;
    }
    posed
}
