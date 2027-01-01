//! The `.opsim` cache file: simulated frames and solver checkpoints of
//! every solver of a scene, saved beside the scene. Layout in
//! docs/FILE_FORMATS.md ("Simulation cache"). Little-endian throughout.
//!
//! A file holds one block per solver, keyed by core's key for the solver
//! item. A block is a list of tagged chunks; readers skip tags they don't
//! know, which is where later domains (points, meshes, volumes) go.
//!
//! This file writes, opsim_read.rs reads. Both go through a file one
//! frame at a time: a cache can be bigger than the memory (cache.rs
//! keeps what is past its budget in a spill file), so neither may hold
//! all of it at once.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::cache::{CachedFrame, Kind, SimCache};
use crate::error::{PhysicsError, Result};
use crate::opsim_read::{CacheFile, Keep};
#[cfg(test)]
pub(crate) use crate::opsim_read::{
    decode_made_by, flip_frames, mpm_frames, particle_frames, smoke_frames,
};
use crate::setup::{FrameRate, SimSetup};
use crate::simulation::{Simulation, spill_lost};
use crate::solver::ComputePath;

/// Catches text-mode mangling (the CR LF) and `type`-ing the file (the ^Z).
pub const MAGIC: [u8; 8] = *b"OPSIM\r\n\x1a";
pub const VERSION: u32 = 1;
/// Past this size a save says so: core warns that the cache is getting big
/// (handoff spec answer: warn at about 2 GB).
pub const SIZE_WARNING_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// zstd level: fast, and frames of resting bodies still shrink a lot.
const ZSTD_LEVEL: i32 = 3;

pub(crate) const TAG_FRAMES: [u8; 4] = *b"FRMS";
pub(crate) const TAG_CHECKPOINT: [u8; 4] = *b"CHKP";
/// Which path made the frames: a byte (0 CPU, 1 GPU), then for a GPU the
/// device and driver names. A file without it was made on the CPU.
pub(crate) const TAG_MADE_BY: [u8; 4] = *b"MADE";
/// Which constraints are broken at which frames (stage 2); only written
/// when one is.
pub(crate) const TAG_BROKEN: [u8; 4] = *b"BRKN";
/// The setup's hash without its one-way layers and its whitewater's hash
/// (`SimSetup::hash_without_layers`): a file whose setup differs in its
/// kit worlds or whitewater alone keeps its frames, stale in those only.
/// Builds before it skip the chunk.
pub(crate) const TAG_LAYERS: [u8; 4] = *b"LAYR";
/// The shapes of bodies that change theirs (reshape.rs): a format byte,
/// then postcard `Vec<(i32, Vec<ShapeFrame>)>`, the frames that have any.
pub(crate) const TAG_SHAPES: [u8; 4] = *b"SHPS";
pub(crate) const SHAPES_FORMAT: u8 = 1;
/// The values of the bodies rules run on (body_rules.rs): a format byte,
/// then postcard `Vec<(i32, Values)>`, the frames that have any.
pub(crate) const TAG_BODY_VALUES: [u8; 4] = *b"BVAL";
pub(crate) const BODY_VALUES_FORMAT: u8 = 1;
/// The values of the constraints rules run on (constraint_drive.rs), in
/// the form of the body values.
pub(crate) const TAG_CONSTRAINT_VALUES: [u8; 4] = *b"CVAL";
/// Every frame's particles (stage 4): a format byte, then the frames and
/// their systems in postcard form; only written when there are particles.
const TAG_PARTICLES: [u8; 4] = *b"PRTC";
/// Every frame's FLIP liquid particles (stage 10), laid out like the
/// particles; only written when there is liquid. They are the liquid's
/// whole state, so a resume needs nothing else. Format 2 added the APIC
/// gradients (`FlipFrame::affine`), format 3 the rest layers
/// (`FlipFrame::rest`), format 4 the narrow band's deep liquid
/// (`FlipFrame::interior` and the grid it lies on); older files still
/// read.
const TAG_FLIPS: [u8; 4] = *b"FLIP";
pub(crate) const FLIPS_FORMAT: u8 = 5;
pub(crate) const FLIPS_FORMAT_NO_VALUES: u8 = 4;
pub(crate) const FLIPS_FORMAT_NO_INTERIOR: u8 = 3;
pub(crate) const FLIPS_FORMAT_NO_AFFINE: u8 = 1;
pub(crate) const FLIPS_FORMAT_NO_REST: u8 = 2;
/// 2: with each particle's simulation values; 1 without.
pub(crate) const PARTICLES_FORMAT: u8 = 2;
pub(crate) const PARTICLES_FORMAT_NO_VALUES: u8 = 1;
/// Every frame's cloth (stage 6), laid out like the particles; only
/// written when there is cloth.
const TAG_CLOTHS: [u8; 4] = *b"CLTH";
pub(crate) const CLOTHS_FORMAT: u8 = 4;
pub(crate) const CLOTHS_FORMAT_NO_RODS: u8 = 3;
pub(crate) const CLOTHS_FORMAT_NO_TEARS: u8 = 2;
pub(crate) const CLOTHS_FORMAT_NO_VALUES: u8 = 1;
/// Every frame's material points (stage 8), laid out like the particles;
/// only written when there are material bodies.
const TAG_MPMS: [u8; 4] = *b"MPMS";
/// Format 2 added the rest layers (`MpmFrame::rest`); format 1 still
/// reads.
/// 3: with each point's simulation values; 2 without; 1 without rest
/// layers either.
pub(crate) const MPMS_FORMAT: u8 = 3;
pub(crate) const MPMS_FORMAT_NO_VALUES: u8 = 2;
pub(crate) const MPMS_FORMAT_NO_REST: u8 = 1;
/// Every frame's smoke voxels (stage 9), laid out like the particles;
/// only written when there is smoke. The smoke's full state (velocity
/// included) rides in the checkpoints. Format 2 added tiled frames
/// (`SmokeFrame::tiles`); format 1 still reads.
const TAG_SMOKES: [u8; 4] = *b"SMOK";
pub(crate) const SMOKES_FORMAT: u8 = 2;
pub(crate) const SMOKES_FORMAT_DENSE: u8 = 1;
/// Every frame's whitewater (spray, foam and bubbles), laid out like the
/// particles; only written when a liquid makes whitewater. It is the
/// whitewater's whole state, so a resume needs nothing else. Format 2
/// added each particle's age and simulation values; format 1 still reads.
const TAG_WHITEWATERS: [u8; 4] = *b"WHWT";
pub(crate) const WHITEWATERS_FORMAT: u8 = 2;
pub(crate) const WHITEWATERS_FORMAT_NO_VALUES: u8 = 1;
/// The worlds on the common solver interface: per frame, each world's
/// `WorldFrame` as its own postcard bytes, so one that doesn't read is
/// dropped alone. Builds before it skip the chunk.
const TAG_WORLDS: [u8; 4] = *b"WRLD";
pub(crate) const WORLDS_FORMAT: u8 = 1;
pub(crate) const PATH_CPU: u8 = 0;
pub(crate) const PATH_GPU: u8 = 1;
pub(crate) const CODEC_STORED: u8 = 0;
pub(crate) const CODEC_ZSTD: u8 = 1;
pub(crate) const FLAG_STALE: u8 = 1;
/// A stale frame whose bodies, liquid and all else still stand: only its
/// whitewater is to be made again. A build that doesn't know the bit
/// reads the frame as stale and steps it again.
pub(crate) const FLAG_ONLY_LAYERS: u8 = 2;
/// With `FLAG_ONLY_LAYERS`: the whitewater is not stale, only kit worlds
/// are. Builds before it make the whitewater again too, which is safe.
pub(crate) const FLAG_WHITEWATER_KEPT: u8 = 4;
pub(crate) const FLAG_ASLEEP: u8 = 1;

/// What a save wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveReport {
    pub bytes: u64,
    /// Past [`SIZE_WARNING_BYTES`].
    pub size_warning: bool,
}

/// How far a save is. A piece is one frame's points, cloth or voxels of
/// one kind, or one checkpoint: what takes the time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveProgress {
    pub done: usize,
    pub total: usize,
}

/// One solver's part of a file: as read, or as a save writes it
/// (`Simulation::block`).
#[derive(Clone, Debug)]
pub struct SolverBlock {
    pub key: u64,
    pub setup_hash: u64,
    pub solver_name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub frame_rate: FrameRate,
    /// Which path made the frames.
    pub made_by: ComputePath,
    /// The setup's hash without its layers, and its whitewater's
    /// (`TAG_LAYERS`); `None` from a file without them.
    pub layers: Option<[u64; 2]>,
    pub(crate) cache: SimCache,
}

impl SolverBlock {
    /// How many frames the block holds.
    pub fn frame_count(&self) -> usize {
        self.cache.frames.len()
    }
    pub fn checkpoint_count(&self) -> usize {
        self.cache.checkpoints.len()
    }
    /// How many pieces a save of it writes (`SaveProgress`).
    fn pieces(&self) -> usize {
        let frames = self.cache.frames.values();
        let lists = frames.map(|f| Kind::ALL.iter().filter(|&&k| f.has(k)).count());
        lists.sum::<usize>() + self.cache.checkpoints.len()
    }
}

impl Kind {
    pub(crate) fn tag(self) -> [u8; 4] {
        match self {
            Kind::Particles => TAG_PARTICLES,
            Kind::Cloths => TAG_CLOTHS,
            Kind::Flips => TAG_FLIPS,
            Kind::Mpms => TAG_MPMS,
            Kind::Smokes => TAG_SMOKES,
            Kind::Whitewaters => TAG_WHITEWATERS,
            Kind::Worlds => TAG_WORLDS,
        }
    }

    /// The format byte this build starts a chunk of the kind with.
    fn format(self) -> u8 {
        match self {
            Kind::Particles => PARTICLES_FORMAT,
            Kind::Cloths => CLOTHS_FORMAT,
            Kind::Flips => FLIPS_FORMAT,
            Kind::Mpms => MPMS_FORMAT,
            Kind::Smokes => SMOKES_FORMAT,
            Kind::Whitewaters => WHITEWATERS_FORMAT,
            Kind::Worlds => WORLDS_FORMAT,
        }
    }

    /// What an error calls the kind.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Particles => "particles",
            Kind::Cloths => "cloth",
            Kind::Flips => "liquid",
            Kind::Mpms => "material points",
            Kind::Smokes => "smoke",
            Kind::Whitewaters => "whitewater",
            Kind::Worlds => "worlds",
        }
    }
}

/// Writes every given simulation into one file, replacing it atomically.
pub fn write_all(path: &Path, sims: &[(u64, &Simulation)]) -> Result<SaveReport> {
    let blocks = sims.iter().map(|&(key, sim)| sim.block(key)).collect();
    let report = write_blocks(path, blocks, &mut |_| true)?;
    Ok(report.expect("nothing stops this save"))
}

/// Writes the blocks into one file, replacing it atomically. `go_on`
/// hears of every piece written and stops the save by answering `false`:
/// the file then stays as it was and the result is `None`.
///
/// The blocks are copies of caches (`Simulation::block`), so their
/// simulations may go on meanwhile. Memory: one frame's points at a
/// time next to what the caches hold; a frame is let go of once it is
/// written.
pub fn write_blocks(
    path: &Path,
    mut blocks: Vec<SolverBlock>,
    go_on: &mut dyn FnMut(SaveProgress) -> bool,
) -> Result<Option<SaveReport>> {
    let tmp = path.with_extension("opsim.tmp");
    let total = blocks.iter().map(SolverBlock::pieces).sum();
    let progress = SaveProgress { done: 0, total };
    let mut watch = Watch { go_on, progress };
    let written = File::create(&tmp)
        .map_err(Halt::from)
        .and_then(|file| write_file(file, &mut blocks, &mut watch))
        .and_then(|bytes| Ok(std::fs::rename(&tmp, path).map(|()| bytes)?));
    match written {
        Ok(bytes) => Ok(Some(SaveReport {
            bytes,
            size_warning: bytes > SIZE_WARNING_BYTES,
        })),
        Err(halt) => {
            let _ = std::fs::remove_file(&tmp);
            match halt {
                Halt::Stopped => Ok(None),
                Halt::Failed(e) => Err(e),
            }
        }
    }
}

/// Reads every solver block of a file. Each block's frames keep to the
/// default cache budget (`DEFAULT_CACHE_BUDGET`) while they come in.
pub fn read_all(path: &Path) -> Result<Vec<SolverBlock>> {
    let mut file = CacheFile::open(path)?;
    let heads = file.heads().to_vec();
    let mut blocks = Vec::new();
    for head in heads {
        let mut cache = SimCache::default();
        let made_by = file.read_block(&head, &mut cache, &Keep::everything())?;
        let layers = file.layer_hashes(&head)?;
        blocks.push(SolverBlock {
            layers,
            key: head.key,
            setup_hash: head.setup_hash,
            solver_name: head.solver_name,
            frame_start: head.frame_start,
            frame_end: head.frame_end,
            frame_rate: head.frame_rate,
            made_by,
            cache,
        });
    }
    Ok(blocks)
}

impl Simulation {
    /// Saves this simulation alone. Core combines several solvers with
    /// [`write_all`].
    pub fn save(&self, path: &Path, key: u64) -> Result<SaveReport> {
        write_all(path, &[(key, self)])
    }

    /// This simulation's cache as [`write_blocks`] saves it under `key`.
    /// Cheap: the copy shares every frame and checkpoint with the cache,
    /// and stays as it is when the simulation goes on.
    pub fn block(&self, key: u64) -> SolverBlock {
        let s = &self.setup.settings;
        SolverBlock {
            key,
            setup_hash: self.hash,
            solver_name: self.solver_name().to_owned(),
            frame_start: s.frame_start,
            frame_end: s.frame_end,
            frame_rate: s.frame_rate,
            made_by: self.compute_path(),
            layers: Some(self.layer_hashes()),
            cache: self.cache.clone(),
        }
    }

    /// A simulation for `setup` with the cached frames of block `key`. When
    /// the file was made with another setup, every frame comes in stale and
    /// its checkpoints are dropped. A file without that block gives a fresh
    /// simulation (every frame missing).
    pub fn load(path: &Path, key: u64, setup: SimSetup) -> Result<Simulation> {
        Simulation::load_within(path, key, setup, crate::cache::DEFAULT_CACHE_BUDGET)
    }

    /// [`Simulation::load`] with the cache's memory budget set before
    /// the frames come in (`set_cache_budget`), so a file bigger than
    /// it never takes more.
    pub fn load_within(path: &Path, key: u64, setup: SimSetup, budget: u64) -> Result<Simulation> {
        let mut sim = Simulation::new(setup)?;
        sim.cache.set_budget(budget);
        let mut file = CacheFile::open(path)?;
        let Some(head) = file.heads().iter().find(|b| b.key == key).cloned() else {
            return Ok(sim);
        };
        let matches = head.setup_hash == sim.hash;
        // Another setup that differs in its layers alone: the frames
        // stand, stale in those.
        let layers = match matches {
            true => None,
            false => file.layer_hashes(&head)?,
        };
        let [core, whitewater] = sim.layer_hashes();
        let same_core = layers.is_some_and(|l| l[0] == core);
        let start = sim.setup.settings.frame_start;
        let keep = Keep {
            // The start frame is fresh from the setup.
            first: start.saturating_add(1),
            last: sim.setup.settings.frame_end,
            stale: !matches && !same_core,
            checkpoints: matches || same_core,
        };
        file.read_block(&head, &mut sim.cache, &keep)?;
        if let Some(l) = layers.filter(|_| same_core) {
            sim.cache
                .mark_layers_stale_from(start + 1, l[1] != whitewater);
        }
        Ok(sim)
    }
}

/// Why a save ends early.
enum Halt {
    /// Whoever watches it said so.
    Stopped,
    Failed(PhysicsError),
}

impl From<PhysicsError> for Halt {
    fn from(e: PhysicsError) -> Self {
        Halt::Failed(e)
    }
}

impl From<io::Error> for Halt {
    fn from(e: io::Error) -> Self {
        Halt::Failed(e.into())
    }
}

type Saved<T> = std::result::Result<T, Halt>;

/// Tells the save's watcher of each piece.
struct Watch<'a> {
    go_on: &'a mut dyn FnMut(SaveProgress) -> bool,
    progress: SaveProgress,
}

impl Watch<'_> {
    fn piece(&mut self) -> Saved<()> {
        self.progress.done += 1;
        if (self.go_on)(self.progress) {
            Ok(())
        } else {
            Err(Halt::Stopped)
        }
    }
}

type Out = BufWriter<File>;

/// The whole file; returns its length.
fn write_file(file: File, blocks: &mut [SolverBlock], watch: &mut Watch) -> Saved<u64> {
    let mut out = BufWriter::new(file);
    out.write_all(&MAGIC)?;
    out.write_all(&VERSION.to_le_bytes())?;
    out.write_all(&(blocks.len() as u32).to_le_bytes())?;
    for block in blocks {
        write_block(&mut out, block, watch)?;
    }
    out.flush()?;
    Ok(out.stream_position()?)
}

fn write_block(out: &mut Out, block: &mut SolverBlock, watch: &mut Watch) -> Saved<()> {
    let cache = &mut block.cache;
    let broken = encode_broken(cache);
    let shapes = encode_shapes(cache);
    let body_values = encode_values(cache, |s| &s.body_values);
    let constraint_values = encode_values(cache, |s| &s.constraint_values);
    let has = |kind: &Kind| cache.frames.values().any(|f| f.has(*kind));
    let kinds: Vec<Kind> = Kind::ALL.into_iter().filter(has).collect();
    let chunks = 2
        + u32::from(block.layers.is_some())
        + u32::from(broken.is_some())
        + u32::from(shapes.is_some())
        + u32::from(body_values.is_some())
        + u32::from(constraint_values.is_some())
        + kinds.len() as u32
        + cache.checkpoints.len() as u32;
    let mut head = Vec::new();
    put_u64(&mut head, block.key);
    put_u64(&mut head, block.setup_hash);
    let name = block.solver_name.as_bytes();
    put_u16(&mut head, name.len() as u16);
    head.extend_from_slice(name);
    put_i32(&mut head, block.frame_start);
    put_i32(&mut head, block.frame_end);
    put_u32(&mut head, block.frame_rate.num);
    put_u32(&mut head, block.frame_rate.den);
    put_u32(&mut head, chunks);
    out.write_all(&head)?;
    put_chunk(out, TAG_MADE_BY, &encode_made_by(&block.made_by))?;
    stream_chunk(out, TAG_FRAMES, |chunk| write_frames(chunk, cache))?;
    if let Some(raw) = broken {
        put_chunk(out, TAG_BROKEN, &raw)?;
    }
    if let Some(raw) = shapes {
        put_chunk(out, TAG_SHAPES, &raw)?;
    }
    if let Some(raw) = body_values {
        put_chunk(out, TAG_BODY_VALUES, &raw)?;
    }
    if let Some(raw) = constraint_values {
        put_chunk(out, TAG_CONSTRAINT_VALUES, &raw)?;
    }
    for kind in kinds {
        stream_chunk(out, kind.tag(), |chunk| {
            write_kind(chunk, cache, kind, watch)
        })?;
    }
    for (&frame, snapshot) in &cache.checkpoints {
        stream_chunk(out, TAG_CHECKPOINT, |chunk| {
            chunk.write(&frame.to_le_bytes())?;
            Ok(chunk.write(&snapshot.read().map_err(|_| spill_lost())?)?)
        })?;
        watch.piece()?;
    }
    if let Some(layers) = block.layers {
        let mut raw = Vec::new();
        put_u64(&mut raw, layers[0]);
        put_u64(&mut raw, layers[1]);
        put_chunk(out, TAG_LAYERS, &raw)?;
    }
    Ok(())
}

pub(crate) fn encode_made_by(path: &ComputePath) -> Vec<u8> {
    let mut raw = Vec::new();
    match path {
        ComputePath::Cpu => raw.push(PATH_CPU),
        ComputePath::Gpu { device, driver } => {
            raw.push(PATH_GPU);
            for text in [device, driver] {
                put_u16(&mut raw, text.len() as u16);
                raw.extend_from_slice(text.as_bytes());
            }
        }
    }
    raw
}

/// A small chunk, all at once: stored as it is when packing doesn't
/// make it smaller.
fn put_chunk(out: &mut Out, tag: [u8; 4], raw: &[u8]) -> Result<()> {
    let packed = zstd::bulk::compress(raw, ZSTD_LEVEL)?;
    let (codec, payload) = if packed.len() < raw.len() {
        (CODEC_ZSTD, packed.as_slice())
    } else {
        (CODEC_STORED, raw)
    };
    out.write_all(&tag)?;
    out.write_all(&[codec, 0, 0, 0])?;
    out.write_all(&(payload.len() as u64).to_le_bytes())?;
    out.write_all(&(raw.len() as u64).to_le_bytes())?;
    out.write_all(payload)?;
    Ok(())
}

/// The raw side of a chunk while it is written: what goes in is packed
/// as it comes.
struct ChunkBody<'a> {
    packer: zstd::stream::write::Encoder<'static, &'a mut Out>,
    raw_len: u64,
    /// One value's postcard form, kept between values for its room.
    scratch: Vec<u8>,
}

impl ChunkBody<'_> {
    fn write(&mut self, raw: &[u8]) -> io::Result<()> {
        self.raw_len += raw.len() as u64;
        self.packer.write_all(raw)
    }

    /// `value` in postcard form; `what` names it in an error.
    fn postcard<T: serde::Serialize + ?Sized>(&mut self, value: &T, what: &str) -> Result<()> {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        let scratch = postcard::to_extend(value, scratch)
            .map_err(|e| PhysicsError::Format(format!("{what}: {e}")))?;
        self.write(&scratch)?;
        self.scratch = scratch;
        Ok(())
    }
}

/// A chunk of any size: `body` writes its raw bytes piece by piece,
/// they are packed on the way into the file, and the two lengths in
/// the chunk's header are filled in once they are known. Always packed;
/// a reader takes either codec.
fn stream_chunk(
    out: &mut Out,
    tag: [u8; 4],
    body: impl FnOnce(&mut ChunkBody) -> Saved<()>,
) -> Saved<()> {
    out.write_all(&tag)?;
    out.write_all(&[CODEC_ZSTD, 0, 0, 0])?;
    let lengths_at = out.stream_position()?;
    out.write_all(&[0; 16])?;
    let mut chunk = ChunkBody {
        packer: zstd::stream::write::Encoder::new(&mut *out, ZSTD_LEVEL)?,
        raw_len: 0,
        scratch: Vec::new(),
    };
    body(&mut chunk)?;
    let raw_len = chunk.raw_len;
    chunk.packer.finish()?;
    let end = out.stream_position()?;
    out.seek(SeekFrom::Start(lengths_at))?;
    out.write_all(&(end - lengths_at - 16).to_le_bytes())?;
    out.write_all(&raw_len.to_le_bytes())?;
    out.seek(SeekFrom::Start(end))?;
    Ok(())
}

/// Every frame's bodies and contacts. They are always in memory, so
/// nothing is read back for them.
fn write_frames(chunk: &mut ChunkBody, cache: &SimCache) -> Saved<()> {
    chunk.write(&(cache.frames.len() as u32).to_le_bytes())?;
    let mut raw = Vec::new();
    for (&frame, cached) in &cache.frames {
        raw.clear();
        encode_frame(&mut raw, frame, cached);
        chunk.write(&raw)?;
    }
    Ok(())
}

fn encode_frame(out: &mut Vec<u8>, frame: i32, cached: &CachedFrame) {
    put_i32(out, frame);
    out.push(
        match (cached.stale, cached.only_layers, cached.whitewater_stale) {
            (false, _, _) => 0,
            (true, false, _) => FLAG_STALE,
            (true, true, true) => FLAG_STALE | FLAG_ONLY_LAYERS,
            (true, true, false) => FLAG_STALE | FLAG_ONLY_LAYERS | FLAG_WHITEWATER_KEPT,
        },
    );
    let bodies = &cached.small().state.bodies;
    put_u32(out, bodies.len() as u32);
    for b in bodies {
        put_u64(out, b.id.0);
        put_f32s(out, &b.pose.position);
        put_f32s(out, &b.pose.rotation);
        put_f32s(out, &b.velocity.linear);
        put_f32s(out, &b.velocity.angular);
        out.push(if b.asleep { FLAG_ASLEEP } else { 0 });
    }
    let contacts = &cached.small().contacts;
    put_u32(out, contacts.len() as u32);
    for c in contacts {
        put_u64(out, c.bodies[0].0);
        put_u64(out, c.bodies[1].0);
        put_f32s(out, &c.point);
        put_f32s(out, &c.normal);
        put_f32s(out, &[c.impulse]);
    }
}

/// The frames with reshaping bodies, their shapes (`TAG_SHAPES`).
fn encode_shapes(cache: &SimCache) -> Option<Vec<u8>> {
    let frames: Vec<(i32, &Vec<crate::reshape::ShapeFrame>)> = (cache.frames.iter())
        .map(|(&frame, f)| (frame, &f.small().state.shapes))
        .filter(|(_, shapes)| !shapes.is_empty())
        .collect();
    if frames.is_empty() {
        return None;
    }
    postcard::to_extend(&frames, vec![SHAPES_FORMAT]).ok()
}

/// The frames with values of one kind (`TAG_BODY_VALUES`,
/// `TAG_CONSTRAINT_VALUES`), those values.
fn encode_values(
    cache: &SimCache,
    of: impl Fn(&crate::results::FrameState) -> &crate::values::Values,
) -> Option<Vec<u8>> {
    let frames: Vec<(i32, &crate::values::Values)> = (cache.frames.iter())
        .map(|(&frame, f)| (frame, of(&f.small().state)))
        .filter(|(_, values)| !values.is_empty())
        .collect();
    if frames.is_empty() {
        return None;
    }
    postcard::to_extend(&frames, vec![BODY_VALUES_FORMAT]).ok()
}

/// Per frame with broken constraints: frame `i32`, count `u32`, ids `u64`.
fn encode_broken(cache: &SimCache) -> Option<Vec<u8>> {
    let frames: Vec<(&i32, &CachedFrame)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.small().state.broken.is_empty())
        .collect();
    if frames.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    put_u32(&mut out, frames.len() as u32);
    for (&frame, cached) in frames {
        let broken = &cached.small().state.broken;
        put_i32(&mut out, frame);
        put_u32(&mut out, broken.len() as u32);
        for id in broken {
            put_u64(&mut out, id.0);
        }
    }
    Some(out)
}

/// One kind's chunk: a format byte, then every frame that has the kind
/// as a `(frame, list)` pair, the pairs counted first. That is the
/// postcard form of all the pairs in one list, written pair by pair.
/// A frame whose points are in the spill file is read for its pair and
/// let go of again; one that has no later kind leaves the block.
fn write_kind(
    chunk: &mut ChunkBody,
    cache: &mut SimCache,
    kind: Kind,
    watch: &mut Watch,
) -> Saved<()> {
    let what = kind.name();
    chunk.write(&[kind.format()])?;
    let count = cache.frames.values().filter(|f| f.has(kind)).count();
    chunk.postcard(&count, what)?;
    let later = &Kind::ALL[kind as usize + 1..];
    for (&frame, cached) in cache.frames.iter_mut().filter(|(_, f)| f.has(kind)) {
        let lists = cached.peek().map_err(|_| spill_lost())?;
        match kind {
            Kind::Particles => chunk.postcard(&(frame, lists.particles()), what)?,
            Kind::Cloths => chunk.postcard(&(frame, lists.cloths()), what)?,
            Kind::Flips => chunk.postcard(&(frame, lists.flips()), what)?,
            Kind::Mpms => chunk.postcard(&(frame, lists.mpms()), what)?,
            Kind::Smokes => chunk.postcard(&(frame, lists.smokes()), what)?,
            Kind::Whitewaters => chunk.postcard(&(frame, lists.whitewaters()), what)?,
            Kind::Worlds => {
                let each = crate::solver_world::FrameBytes::pack(lists.worlds())?;
                chunk.postcard(&(frame, each), what)?
            }
        }
        drop(lists);
        if !later.iter().any(|&k| cached.has(k)) {
            cached.unload();
        }
        watch.piece()?;
    }
    Ok(())
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f32s(out: &mut Vec<u8>, values: &[f32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}
