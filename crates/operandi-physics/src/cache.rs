//! The result cache: every simulated frame and the solver checkpoints to
//! resume from.
//!
//! Frames stay in memory up to a budget. Past it the least recently read
//! ones keep only their bodies and contacts there; their points, cloth
//! and voxels go to a spill file (spill.rs) and are read back the next
//! time someone asks for them. A million particles are about 70 MB a
//! frame, so without this a few hundred frames filled the memory.
//!
//! Checkpoints count toward the same budget and leave memory before any
//! frame does: they are only read to resume. One of a world with a big
//! mesh collider is as large as that mesh every time, so the biggest are
//! also written less often.
//!
//! A copy of the cache shares the frames and checkpoints with it (they
//! are counted references), so a save can write from a copy while the
//! simulation goes on.
//!
//! Ported from aisPhysics (`cache.py`, SimCache) under the MIT licence;
//! its copyright and permission notice is in
//! LICENSES/MIT-aisPhysics.txt (see also NOTICE and docs/DEPENDENCIES.md).
//! The budget and the spill file are Operandi's own.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::cloth::ClothFrame;
use crate::flip::FlipFrame;
use crate::mpm::MpmFrame;
use crate::particles::ParticleFrame;
use crate::results::FrameState;
use crate::smoke::SmokeFrame;
use crate::solver::SolvedFrame;
use crate::solver_world::WorldFrame;
use crate::spill::{Extent, SpillFile};
use crate::whitewater::WhitewaterFrame;

/// How much memory a simulation's frames take before the least recently
/// read ones go to the spill file, unless core sets another
/// (`Simulation::set_cache_budget`).
pub const DEFAULT_CACHE_BUDGET: u64 = 2 << 30;
/// A frame smaller than this never leaves memory: bodies and contacts
/// stay there anyway, and a file read costs more than it saves.
const SMALL_FRAME: usize = 64 << 10;
/// The frames read last always stay in memory: stepping reads the frame
/// before, and the window shows one.
const KEPT_FRAMES: usize = 2;
/// Checkpoints may take this much per `checkpoint_interval` frames, or
/// as much as those frames' points, cloth and voxels when that is more;
/// bigger ones are written less often (`checkpoint_due_after`).
pub(crate) const CHECKPOINT_ROOM: usize = 32 << 20;

/// Counts reads of frames, so the least recently read one is known.
static CLOCK: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
thread_local! {
    /// How many frames this thread brought back into memory from a
    /// spill file: how a test sees that a save brings none.
    pub(crate) static BROUGHT_BACK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn now() -> u64 {
    CLOCK.fetch_add(1, Ordering::Relaxed)
}

/// One of a frame's big lists, in the order a cache file holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Particles,
    Cloths,
    Flips,
    Mpms,
    Smokes,
    Whitewaters,
    /// The worlds on the common solver interface (solver_world.rs).
    Worlds,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Particles,
        Kind::Cloths,
        Kind::Flips,
        Kind::Mpms,
        Kind::Smokes,
        Kind::Whitewaters,
        Kind::Worlds,
    ];

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// Which of a frame's big lists hold something, a bit each.
fn kinds_of(state: &FrameState) -> u8 {
    let bit = |kind: Kind, empty: bool| if empty { 0 } else { kind.bit() };
    bit(Kind::Particles, state.particles.is_empty())
        | bit(Kind::Cloths, state.cloths.is_empty())
        | bit(Kind::Flips, state.flips.is_empty())
        | bit(Kind::Mpms, state.mpms.is_empty())
        | bit(Kind::Smokes, state.smokes.is_empty())
        | bit(Kind::Whitewaters, state.whitewaters.is_empty())
        | bit(Kind::Worlds, state.worlds.is_empty())
}

/// One frame in the cache.
pub(crate) struct CachedFrame {
    /// Simulated with an older setup.
    pub stale: bool,
    /// Stale only in its one-way layers, the whitewater and the kit
    /// worlds: its bodies, liquid and the rest are of this setup, so those
    /// can be made again from them without stepping. Only ever set on a
    /// stale frame.
    pub only_layers: bool,
    /// With `only_layers`: the whitewater is stale too (else only kit
    /// worlds, which tell by their keys).
    pub whitewater_stale: bool,
    /// The whole frame, while it is in memory.
    full: OnceLock<Arc<SolvedFrame>>,
    /// Once written to the spill file: where its big lists are, and the
    /// rest of it.
    spilled: Option<Spilled>,
    /// About how much memory its big lists take.
    bytes: usize,
    /// Which of them hold something, known without reading them back.
    kinds: u8,
    /// When it was last read, on `CLOCK`.
    used: AtomicU64,
    /// A number of its own for what the frame holds, on `CLOCK` too: a
    /// frame simulated again or filled gets a new one, a copy keeps it.
    stamp: u64,
}

#[derive(Clone)]
struct Spilled {
    /// The frame without its big lists.
    small: Arc<SolvedFrame>,
    lists: Arc<Extent>,
}

/// A frame's big lists as they are written to the spill file.
type Lists = (
    Vec<FlipFrame>,
    Vec<ParticleFrame>,
    Vec<ClothFrame>,
    Vec<MpmFrame>,
    Vec<SmokeFrame>,
    Vec<WhitewaterFrame>,
    Vec<WorldFrame>,
);

/// The same lists, borrowed: they serialise to the same bytes.
type ListsRef<'a> = (
    &'a Vec<FlipFrame>,
    &'a Vec<ParticleFrame>,
    &'a Vec<ClothFrame>,
    &'a Vec<MpmFrame>,
    &'a Vec<SmokeFrame>,
    &'a Vec<WhitewaterFrame>,
    &'a Vec<WorldFrame>,
);

fn lists_of(state: &FrameState) -> ListsRef<'_> {
    (
        &state.flips,
        &state.particles,
        &state.cloths,
        &state.mpms,
        &state.smokes,
        &state.whitewaters,
        &state.worlds,
    )
}

/// A frame without its big lists.
fn small_copy(solved: &SolvedFrame) -> SolvedFrame {
    SolvedFrame {
        state: FrameState {
            frame: solved.state.frame,
            bodies: solved.state.bodies.clone(),
            broken: solved.state.broken.clone(),
            flips: Vec::new(),
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            // Small: they stay with the bodies.
            shapes: solved.state.shapes.clone(),
            body_values: solved.state.body_values.clone(),
            constraint_values: solved.state.constraint_values.clone(),
        },
        contacts: solved.contacts.clone(),
    }
}

/// A frame's big lists, as a save reads them: borrowed while the frame
/// is in memory, else read from the spill file for this once.
pub(crate) enum Peeked<'a> {
    Held(&'a FrameState),
    Read(Box<Lists>),
}

impl Peeked<'_> {
    pub fn flips(&self) -> &Vec<FlipFrame> {
        match self {
            Peeked::Held(state) => &state.flips,
            Peeked::Read(lists) => &lists.0,
        }
    }
    pub fn particles(&self) -> &Vec<ParticleFrame> {
        match self {
            Peeked::Held(state) => &state.particles,
            Peeked::Read(lists) => &lists.1,
        }
    }
    pub fn cloths(&self) -> &Vec<ClothFrame> {
        match self {
            Peeked::Held(state) => &state.cloths,
            Peeked::Read(lists) => &lists.2,
        }
    }
    pub fn mpms(&self) -> &Vec<MpmFrame> {
        match self {
            Peeked::Held(state) => &state.mpms,
            Peeked::Read(lists) => &lists.3,
        }
    }
    pub fn smokes(&self) -> &Vec<SmokeFrame> {
        match self {
            Peeked::Held(state) => &state.smokes,
            Peeked::Read(lists) => &lists.4,
        }
    }
    pub fn whitewaters(&self) -> &Vec<WhitewaterFrame> {
        match self {
            Peeked::Held(state) => &state.whitewaters,
            Peeked::Read(lists) => &lists.5,
        }
    }
    pub fn worlds(&self) -> &Vec<WorldFrame> {
        match self {
            Peeked::Held(state) => &state.worlds,
            Peeked::Read(lists) => &lists.6,
        }
    }
}

fn put_lists(state: &mut FrameState, lists: Lists) {
    (
        state.flips,
        state.particles,
        state.cloths,
        state.mpms,
        state.smokes,
        state.whitewaters,
        state.worlds,
    ) = lists;
}

/// Whether `frame`, stepped just now and `interval` frames after the last
/// place for a checkpoint, gets one. `last` is the checkpoint before it
/// (its frame and its size), `frame_bytes` the frame's points, cloth and
/// voxels. A snapshot bigger than `CHECKPOINT_ROOM`, and bigger than the
/// points, cloth and voxels of the frames since that place, waits until
/// as many intervals have passed as it is times bigger. A world with a
/// mesh collider of a million triangles is 160 MB each time, next to
/// frames of a few kilobytes; a resume from further back steps more
/// frames again instead. The size is the checkpoint before's.
pub(crate) fn checkpoint_due_after(
    last: Option<(i32, usize)>,
    frame_bytes: usize,
    frame: i32,
    interval: u32,
) -> bool {
    let Some((last, size)) = last else {
        return true;
    };
    let room = (frame_bytes.saturating_mul(interval as usize)).max(CHECKPOINT_ROOM);
    let stride = size.div_ceil(room) as i64;
    stride <= 1 || i64::from(frame) - i64::from(last) >= stride * i64::from(interval)
}

/// About how many bytes a frame's big lists take in memory.
pub(crate) fn list_bytes(state: &FrameState) -> usize {
    fn of<T>(list: &[T]) -> usize {
        std::mem::size_of_val(list)
    }
    let flips = state.flips.iter().map(|f| {
        of(&f.ids)
            + of(&f.positions)
            + of(&f.velocities)
            + of(&f.affine)
            + of(&f.rest)
            + of(&f.rest_distortion)
            + of(&f.interior)
    });
    let particles = state.particles.iter().map(|p| {
        of(&p.ids)
            + of(&p.positions)
            + of(&p.velocities)
            + of(&p.orientations)
            + of(&p.spins)
            + of(&p.scales)
            + of(&p.ages)
            + of(&p.lifetimes)
            + of(&p.prototypes)
            + of(&p.hits)
            + of(&p.deaths)
    });
    let cloths = state
        .cloths
        .iter()
        .map(|c| of(&c.positions) + of(&c.velocities));
    let mpms = state.mpms.iter().map(|m| {
        of(&m.ids)
            + of(&m.positions)
            + of(&m.velocities)
            + of(&m.affine)
            + of(&m.deformation)
            + of(&m.plastic)
            + of(&m.rest)
            + of(&m.rest_distortion)
    });
    let smokes = state.smokes.iter().map(|s| {
        of(&s.density) + of(&s.temperature) + of(&s.fuel) + of(&s.flame) + of(&s.velocity)
    });
    let whitewaters = state.whitewaters.iter().map(|w| {
        of(&w.ids) + of(&w.positions) + of(&w.velocities) + of(&w.kinds) + of(&w.lifetimes)
    });
    flips.sum::<usize>()
        + particles.sum::<usize>()
        + cloths.sum::<usize>()
        + mpms.sum::<usize>()
        + smokes.sum::<usize>()
        + whitewaters.sum::<usize>()
        + state.worlds.iter().map(WorldFrame::bytes).sum::<usize>()
}

impl CachedFrame {
    pub fn new(solved: SolvedFrame, stale: bool) -> Self {
        CachedFrame {
            stale,
            only_layers: false,
            whitewater_stale: false,
            bytes: list_bytes(&solved.state),
            kinds: kinds_of(&solved.state),
            full: OnceLock::from(Arc::new(solved)),
            spilled: None,
            used: AtomicU64::new(now()),
            stamp: now(),
        }
    }

    /// Tells what the frame holds from what it held before, and from
    /// every other frame of this run of the app (`Simulation::frame_stamp`).
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The whole frame. Its big lists are read back from the spill file
    /// when they aren't in memory; should that fail, they are empty and
    /// the file is marked (`SimCache::read_error`).
    pub fn solved(&self) -> &SolvedFrame {
        self.used.store(now(), Ordering::Relaxed);
        self.full.get_or_init(|| {
            let spilled = (self.spilled.as_ref()).expect("a frame is in memory or spilled");
            #[cfg(test)]
            BROUGHT_BACK.with(|n| n.set(n.get() + 1));
            let mut solved = (*spilled.small).clone();
            if let Ok(lists) = spilled.read() {
                put_lists(&mut solved.state, *lists);
            }
            Arc::new(solved)
        })
    }

    /// The whole frame, to change: what the spill file holds of it no
    /// longer counts. A copy of the cache keeps the frame as it was.
    pub fn solved_mut(&mut self) -> &mut SolvedFrame {
        self.solved();
        self.spilled = None;
        self.stamp = now();
        Arc::make_mut(self.full.get_mut().expect("just read"))
    }

    /// Gives the frame the whitewater made again for it.  A frame that
    /// holds none and gets none isn't read for it.
    pub fn put_whitewaters(&mut self, whitewaters: Vec<WhitewaterFrame>) {
        if !whitewaters.is_empty() || self.has(Kind::Whitewaters) {
            self.solved_mut().state.whitewaters = whitewaters;
            self.recount();
        }
    }

    /// Gives the frame its world frames made again (kit worlds').
    pub fn put_worlds(&mut self, worlds: Vec<WorldFrame>) {
        if !worlds.is_empty() || self.has(Kind::Worlds) {
            self.solved_mut().state.worlds = worlds;
            self.recount();
        }
    }

    /// The layers are made again: a frame that was stale only in them is
    /// valid.
    pub fn layers_made(&mut self) {
        if self.only_layers {
            self.stale = false;
            self.only_layers = false;
            self.whitewater_stale = false;
        }
    }

    /// Counts the big lists again, after `solved_mut` changed them.
    fn recount(&mut self) {
        if let Some(solved) = self.full.get() {
            self.bytes = list_bytes(&solved.state);
            self.kinds = kinds_of(&solved.state);
        }
    }

    /// Whether the frame holds any of `kind`. Reads nothing.
    pub fn has(&self, kind: Kind) -> bool {
        self.kinds & kind.bit() != 0
    }

    /// The big lists for one look, as a save takes it: what the spill
    /// file holds is read but doesn't come back into memory, and the
    /// frame doesn't count as read. A failed read is an error here (and
    /// marks the file, `SimCache::read_error`): a save must not write
    /// a frame without its points.
    pub fn peek(&self) -> io::Result<Peeked<'_>> {
        match (self.full.get(), &self.spilled) {
            (Some(solved), _) => Ok(Peeked::Held(&solved.state)),
            (None, Some(spilled)) => spilled.read().map(Peeked::Read),
            (None, None) => unreachable!("a frame is in memory or spilled"),
        }
    }

    /// Lets go of the big lists for good, without writing them
    /// anywhere: for a copy of the cache that has read them for the
    /// last time (a save), so that it doesn't hold on to memory the
    /// cache itself has given up since.
    pub fn unload(&mut self) {
        let Some(full) = self.full.take() else {
            return;
        };
        if self.spilled.is_none() {
            self.full = OnceLock::from(Arc::new(small_copy(&full)));
            self.bytes = 0;
            self.kinds = 0;
        }
    }

    /// The frame's bodies, broken constraints and contacts, which are
    /// always in memory. Its points, cloth and voxels are empty when
    /// they aren't: read `solved` for them.
    pub fn small(&self) -> &SolvedFrame {
        match (self.full.get(), &self.spilled) {
            (Some(solved), _) => solved,
            (None, Some(spilled)) => &spilled.small,
            (None, None) => unreachable!("a frame is in memory or spilled"),
        }
    }

    /// How many bytes of big lists it holds in memory now.
    fn in_memory(&self) -> usize {
        if self.full.get().is_some() {
            self.bytes
        } else {
            0
        }
    }

    /// Takes the big lists out of memory, writing them to `spill` first
    /// unless they are there already. On a failed write the frame stays
    /// as it is.
    fn evict(&mut self, spill: &Arc<SpillFile>) -> io::Result<()> {
        let Some(solved) = self.full.take() else {
            return Ok(());
        };
        if self.spilled.is_some() {
            return Ok(());
        }
        let written = postcard::to_stdvec(&lists_of(&solved.state))
            .map_err(io::Error::other)
            .and_then(|bytes| spill.write(&bytes));
        match written {
            Ok(extent) => {
                // Alone with the frame its lists are simply dropped; a
                // copy of the cache that still reads it keeps them.
                let small = match Arc::try_unwrap(solved) {
                    Ok(mut solved) => {
                        put_lists(&mut solved.state, Lists::default());
                        solved
                    }
                    Err(shared) => small_copy(&shared),
                };
                self.spilled = Some(Spilled {
                    small: Arc::new(small),
                    lists: Arc::new(extent),
                });
                Ok(())
            }
            Err(e) => {
                self.full = OnceLock::from(solved);
                Err(e)
            }
        }
    }
}

impl Spilled {
    /// The big lists, from the spill file.
    fn read(&self) -> io::Result<Box<Lists>> {
        let bytes = self.lists.read()?;
        postcard::from_bytes(&bytes).map_err(io::Error::other)
    }
}

impl Clone for CachedFrame {
    fn clone(&self) -> Self {
        CachedFrame {
            stale: self.stale,
            only_layers: self.only_layers,
            whitewater_stale: self.whitewater_stale,
            full: self.full.clone(),
            spilled: self.spilled.clone(),
            bytes: self.bytes,
            kinds: self.kinds,
            used: AtomicU64::new(self.used.load(Ordering::Relaxed)),
            stamp: self.stamp,
        }
    }
}

impl PartialEq for CachedFrame {
    fn eq(&self, other: &Self) -> bool {
        self.stale == other.stale && self.solved() == other.solved()
    }
}

impl std::fmt::Debug for CachedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedFrame")
            .field("frame", &self.small().state.frame)
            .field("stale", &self.stale)
            .field("in_memory", &self.full.get().is_some())
            .finish()
    }
}

/// A solver snapshot in the cache.
#[derive(Clone)]
pub(crate) enum Checkpoint {
    /// In memory (shared with the copies of the cache).
    Held(Arc<Vec<u8>>),
    /// In the spill file.
    Spilled(Arc<Extent>),
}

impl Checkpoint {
    /// How many bytes the snapshot is.
    pub fn len(&self) -> usize {
        match self {
            Checkpoint::Held(bytes) => bytes.len(),
            Checkpoint::Spilled(extent) => extent.len() as usize,
        }
    }

    /// The snapshot, read back from the spill file when it isn't in
    /// memory (it doesn't come back in: a resume reads it once). A
    /// failed read marks the file (`SimCache::read_error`).
    pub fn read(&self) -> io::Result<Cow<'_, [u8]>> {
        match self {
            Checkpoint::Held(bytes) => Ok(Cow::Borrowed(bytes.as_slice())),
            Checkpoint::Spilled(extent) => extent.read().map(Cow::Owned),
        }
    }

    /// How many bytes it holds in memory now.
    fn in_memory(&self) -> usize {
        match self {
            Checkpoint::Held(bytes) => bytes.len(),
            Checkpoint::Spilled(_) => 0,
        }
    }

    /// Writes it to `spill` and lets go of the memory. On a failed
    /// write it stays as it is.
    fn evict(&mut self, spill: &Arc<SpillFile>) -> io::Result<()> {
        if let Checkpoint::Held(bytes) = self {
            *self = Checkpoint::Spilled(Arc::new(spill.write(bytes)?));
        }
        Ok(())
    }
}

impl From<Vec<u8>> for Checkpoint {
    fn from(bytes: Vec<u8>) -> Self {
        Checkpoint::Held(Arc::new(bytes))
    }
}

impl PartialEq for Checkpoint {
    fn eq(&self, other: &Self) -> bool {
        match (self.read(), other.read()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Debug for Checkpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checkpoint")
            .field("len", &self.len())
            .field("in_memory", &matches!(self, Checkpoint::Held(_)))
            .finish()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SimCache {
    pub frames: BTreeMap<i32, CachedFrame>,
    /// Solver snapshots, each taken at the end of its frame.
    pub checkpoints: BTreeMap<i32, Checkpoint>,
    /// How many bytes the frames' big lists and the checkpoints may
    /// hold in memory.
    budget: u64,
    /// Made the first time a frame has to leave memory.
    spill: Option<Arc<SpillFile>>,
    /// Why frames can't leave memory (a full disk, say); they stay.
    spill_error: Option<String>,
}

impl Default for SimCache {
    fn default() -> Self {
        SimCache {
            frames: BTreeMap::new(),
            checkpoints: BTreeMap::new(),
            budget: DEFAULT_CACHE_BUDGET,
            spill: None,
            spill_error: None,
        }
    }
}

/// How much room a simulation's cache takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheMemory {
    /// Bytes of points, cloth and voxels in memory, about.
    pub in_memory: u64,
    /// Bytes in the spill file.
    pub on_disk: u64,
    /// Bytes of solver checkpoints in memory.
    pub checkpoints: u64,
    /// What the two together may take in memory.
    pub budget: u64,
}

impl SimCache {
    pub fn store_frame(&mut self, solved: SolvedFrame) {
        let frame = solved.state.frame;
        self.frames.insert(frame, CachedFrame::new(solved, false));
        self.trim();
    }

    pub fn store_checkpoint(&mut self, frame: i32, snapshot: impl Into<Checkpoint>) {
        self.checkpoints.insert(frame, snapshot.into());
        self.trim();
    }

    /// The latest checkpoint at or before `frame`.
    pub fn nearest_checkpoint(&self, frame: i32) -> Option<(i32, &Checkpoint)> {
        let (&at, checkpoint) = self.checkpoints.range(..=frame).next_back()?;
        Some((at, checkpoint))
    }

    /// `checkpoint_due_after` for `frame` as the cache holds it.
    #[cfg(test)]
    pub fn checkpoint_due(&self, frame: i32, interval: u32) -> bool {
        let last = (self.nearest_checkpoint(frame - 1)).map(|(at, snapshot)| (at, snapshot.len()));
        let frames = self.frames.get(&frame).map_or(0, |f| f.bytes);
        checkpoint_due_after(last, frames, frame, interval)
    }

    pub fn is_valid(&self, frame: i32) -> bool {
        self.frames.get(&frame).is_some_and(|f| !f.stale)
    }

    /// Frames from `frame` on stay visible but are marked stale; their
    /// checkpoints go, as they no longer lead anywhere valid.
    pub fn mark_stale_from(&mut self, frame: i32) {
        for cached in self.frames.range_mut(frame..).map(|(_, f)| f) {
            cached.stale = true;
            cached.only_layers = false;
            cached.whitewater_stale = false;
        }
        self.checkpoints.retain(|&f, _| f < frame);
    }

    /// Frames from `frame` on that are valid, or stale in their layers
    /// only, turn stale in their layers only: the kit worlds (by their
    /// keys) and, with `whitewater`, the whitewater are made again from
    /// what they hold. The checkpoints stay, as the solver's state is the
    /// same.
    pub fn mark_layers_stale_from(&mut self, frame: i32, whitewater: bool) {
        for cached in self.frames.range_mut(frame..).map(|(_, f)| f) {
            if !cached.stale {
                cached.stale = true;
                cached.only_layers = true;
                cached.whitewater_stale = whitewater;
            } else if cached.only_layers {
                cached.whitewater_stale |= whitewater;
            }
        }
    }

    /// Frame `frame`, when valid, turns stale in its kit worlds only.
    pub fn mark_layers_stale_at(&mut self, frame: i32) {
        if let Some(cached) = self.frames.get_mut(&frame)
            && !cached.stale
        {
            cached.stale = true;
            cached.only_layers = true;
        }
    }

    /// Whether `frame` is stale only in its layers.
    pub fn only_layers(&self, frame: i32) -> bool {
        (self.frames.get(&frame)).is_some_and(|f| f.stale && f.only_layers)
    }

    /// Drops everything outside `first..=last` (the range changed).
    pub fn keep_range(&mut self, first: i32, last: i32) {
        self.frames.retain(|&f, _| (first..=last).contains(&f));
        self.checkpoints.retain(|&f, _| (first..=last).contains(&f));
    }

    /// Puts points, cloth or voxels on a frame that has none of them
    /// yet (a file being read gives them one frame at a time), and
    /// keeps to the budget. A frame the cache doesn't hold is left out.
    pub fn fill_frame(&mut self, frame: i32, fill: impl FnOnce(&mut FrameState)) {
        let Some(cached) = self.frames.get_mut(&frame) else {
            return;
        };
        fill(&mut cached.solved_mut().state);
        cached.recount();
        self.trim();
    }

    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = bytes;
        self.trim();
    }

    pub fn memory(&self) -> CacheMemory {
        CacheMemory {
            in_memory: self.frames.values().map(|f| f.in_memory() as u64).sum(),
            on_disk: self.spill.as_ref().map_or(0, |s| s.used()),
            checkpoints: self.checkpoints_in_memory(),
            budget: self.budget,
        }
    }

    /// Why frames can't leave memory although the budget is full.
    pub fn spill_error(&self) -> Option<&str> {
        self.spill_error.as_deref()
    }

    /// Whether a frame couldn't be read back from the spill file: its
    /// points are lost, and nothing may be stepped on from it.
    pub fn read_error(&self) -> bool {
        self.spill.as_ref().is_some_and(|s| s.failed())
    }

    fn checkpoints_in_memory(&self) -> u64 {
        (self.checkpoints.values())
            .map(|c| c.in_memory() as u64)
            .sum()
    }

    /// The spill file, made now if this is the first time it is needed.
    fn spill_file(&mut self) -> Option<Arc<SpillFile>> {
        if let Some(spill) = &self.spill {
            return Some(spill.clone());
        }
        match SpillFile::create() {
            Ok(spill) => Some(self.spill.insert(spill).clone()),
            Err(e) => {
                self.spill_error = Some(e.to_string());
                None
            }
        }
    }

    /// Brings what is in memory back under the budget: the checkpoints
    /// go to the spill file first, then the least recently read frames.
    /// Reading frames only brings them in, so whoever reads many calls
    /// this after.
    pub fn trim(&mut self) {
        let frames: u64 = self.frames.values().map(|f| f.in_memory() as u64).sum();
        let mut in_memory = frames + self.checkpoints_in_memory();
        if in_memory <= self.budget {
            return;
        }
        let mut held: Vec<(u64, i32)> = self
            .frames
            .iter()
            .filter(|(_, f)| f.in_memory() >= SMALL_FRAME)
            .map(|(&frame, f)| (f.used.load(Ordering::Relaxed), frame))
            .collect();
        held.sort_unstable();
        held.truncate(held.len().saturating_sub(KEPT_FRAMES));
        let big = |c: &Checkpoint| c.in_memory() >= SMALL_FRAME;
        if held.is_empty() && !self.checkpoints.values().any(big) {
            return;
        }
        let Some(spill) = self.spill_file() else {
            return;
        };
        for checkpoint in self.checkpoints.values_mut().filter(|c| big(c)) {
            if in_memory <= self.budget {
                break;
            }
            let bytes = checkpoint.in_memory() as u64;
            if let Err(e) = checkpoint.evict(&spill) {
                self.spill_error = Some(e.to_string());
                return;
            }
            in_memory -= bytes;
        }
        for (_, frame) in held {
            if in_memory <= self.budget {
                break;
            }
            let cached = self.frames.get_mut(&frame).expect("listed above");
            let bytes = cached.in_memory() as u64;
            if let Err(e) = cached.evict(&spill) {
                self.spill_error = Some(e.to_string());
                return;
            }
            in_memory -= bytes;
        }
        self.spill_error = None;
    }
}
