//! The physics runtime's calls in a build without the `physics` feature
//! (`--no-default-features`): scenes with bodies and solvers open, edit and
//! save as usual, nothing simulates, and every call that would says so.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub use crate::physics::physics_pace::JobPace;
use crate::{Editor, Result};

/// File extension of the simulation cache beside a scene.
pub const CACHE_EXTENSION: &str = "opsim";
const NO_PHYSICS: &str = "This build of Operandi has no physics";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhysicsRuntime;

impl PhysicsRuntime {
    pub fn revision(&self) -> u64 {
        0
    }
    pub fn reset(&self) {}
    pub fn set_cache_budget(&self, _bytes: u64) {}
    pub fn default_cache_budget(&self, _bytes: u64) {}
    pub fn build_in_background(&self, _slower_than: Option<std::time::Duration>) {}
    pub fn save_in_background(&self, _on: bool) {}
    pub fn building(&self) -> bool {
        false
    }
    pub fn simulating(&self) -> bool {
        false
    }
    pub(crate) fn ask_cancel(&self) -> Result<()> {
        Err(NO_PHYSICS.into())
    }
    pub fn take_cancel(&self) -> bool {
        false
    }
    pub fn cache_size_text(&self) -> Option<String> {
        None
    }
    /// Nothing is simulated, so no frame has particles to show.
    pub fn points_at_frame(
        &self,
        _scene: &crate::Scene,
        _frame: i64,
    ) -> Option<crate::physics_particles::ParticlePoints> {
        None
    }
}

/// A frame's state in one solver's cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStatus {
    Valid,
    Stale,
    Missing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CacheBar {
    pub solver: u64,
    pub start: i64,
    pub frames: Vec<FrameStatus>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobEnd {
    Finished,
    Stopped,
    Ended,
}

pub struct SimulateJob;

impl SimulateJob {
    pub fn total(&self) -> u32 {
        0
    }
    pub fn progress(&self) -> JobProgress {
        JobProgress::default()
    }
    pub fn run(&self, _: &AtomicBool, _: impl FnMut(JobProgress)) -> Result<()> {
        Err(NO_PHYSICS.into())
    }
    pub fn run_until(
        &self,
        _: &AtomicBool,
        _: &AtomicBool,
        _: impl FnMut(JobProgress),
    ) -> Result<JobEnd> {
        Err(NO_PHYSICS.into())
    }
}

pub fn cache_path(scene_path: &Path) -> PathBuf {
    scene_path.with_extension(CACHE_EXTENSION)
}

/// How a save of a cache file in the background ended (never here).
#[derive(Clone, Debug, PartialEq)]
pub struct CacheSaveEnded {
    pub path: PathBuf,
    pub seconds: f64,
    pub result: std::result::Result<Option<String>, String>,
}

/// How far a cache file's save in the background is (never here).
#[derive(Clone, Debug, PartialEq)]
pub struct CacheSaveProgress {
    pub path: PathBuf,
    pub done: usize,
    pub total: usize,
    pub seconds: f64,
}

pub fn cache_save_progress() -> Option<CacheSaveProgress> {
    None
}
pub fn take_cache_saves_ended() -> Vec<CacheSaveEnded> {
    Vec::new()
}
pub fn finish_cache_saves() {}
pub fn remove_shown_smoke() {}

impl Editor {
    pub fn physics_sync(&mut self) {}
    pub fn physics_sync_now(&mut self) {}
    pub fn physics_show_current(&mut self, _step: bool) {}
    pub fn physics_revision(&self) -> u64 {
        0
    }
    pub fn physics_cache_bars(&self) -> Vec<CacheBar> {
        Vec::new()
    }
    pub fn physics_ready_at(&self, _frame: i64) -> bool {
        true
    }
    pub fn physics_points_at(
        &self,
        _frame: i64,
    ) -> Option<crate::physics_particles::ParticlePoints> {
        None
    }
    pub fn physics_broken_constraints(&self) -> Vec<u64> {
        Vec::new()
    }
    pub fn physics_events(&self, _min_impulse: f64) -> Vec<crate::physics_forces::PhysicsEvent> {
        Vec::new()
    }
    pub fn physics_material_domains(&self) -> std::collections::BTreeMap<u64, [glam::DVec3; 2]> {
        Default::default()
    }
    pub fn physics_problems(&self, _solver: u64) -> Vec<String> {
        vec![NO_PHYSICS.into()]
    }
    pub(crate) fn physics_cache_summary(&self, _solver: u64) -> serde_json::Value {
        serde_json::json!({ "problems": [NO_PHYSICS] })
    }
    pub(crate) fn physics_simulate_headless(&mut self, _to: Option<i64>) -> Result<()> {
        Err(NO_PHYSICS.into())
    }
    pub fn physics_job(&mut self, _to: Option<i64>) -> Result<SimulateJob> {
        Err(NO_PHYSICS.into())
    }
    pub(crate) fn physics_clear_cache(&mut self) -> Result<()> {
        Err(NO_PHYSICS.into())
    }
    pub fn physics_export_smoke(&mut self, _folder: &Path, _items: &[u64]) -> Result<usize> {
        Err(NO_PHYSICS.into())
    }
    pub fn physics_save_cache(&self, _scene_path: &Path) -> Result<Option<String>> {
        Ok(None)
    }
    pub fn physics_load_cache(&mut self, _scene_path: &Path) {}
    pub(crate) fn physics_bake(&mut self, _items: &[u64]) -> Result<()> {
        Err(NO_PHYSICS.into())
    }
}
