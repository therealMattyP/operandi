//! Reading a `.opsim` cache file (opsim.rs writes it and says how it is
//! laid out).
//!
//! A file is read in two goes. First only the headers: which blocks
//! there are and where each of their chunks lies. Then one block's
//! chunks, each as a stream that is unpacked while it is read, so the
//! frames go into the cache one at a time and the cache can put them
//! in its spill file as they come. A file never has to fit in memory,
//! and a solver's block is found without unpacking the others.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::cache::{CachedFrame, Kind, SimCache};
use crate::cloth::ClothFrame;
use crate::constraint::ConstraintId;
use crate::error::{PhysicsError, Result};
use crate::flip::FlipFrame;
use crate::mpm::MpmFrame;
use crate::opsim::{
    BODY_VALUES_FORMAT, CLOTHS_FORMAT, CLOTHS_FORMAT_NO_RODS, CLOTHS_FORMAT_NO_TEARS,
    CLOTHS_FORMAT_NO_VALUES, CODEC_STORED, CODEC_ZSTD, FLAG_ASLEEP, FLAG_ONLY_LAYERS, FLAG_STALE,
    FLAG_WHITEWATER_KEPT, FLIPS_FORMAT, FLIPS_FORMAT_NO_AFFINE, FLIPS_FORMAT_NO_INTERIOR,
    FLIPS_FORMAT_NO_REST, FLIPS_FORMAT_NO_VALUES, MAGIC, MPMS_FORMAT, MPMS_FORMAT_NO_REST,
    MPMS_FORMAT_NO_VALUES, PARTICLES_FORMAT, PARTICLES_FORMAT_NO_VALUES, PATH_CPU, PATH_GPU,
    SHAPES_FORMAT, SMOKES_FORMAT, SMOKES_FORMAT_DENSE, TAG_BODY_VALUES, TAG_BROKEN, TAG_CHECKPOINT,
    TAG_CONSTRAINT_VALUES, TAG_FRAMES, TAG_LAYERS, TAG_MADE_BY, TAG_SHAPES, VERSION,
    WHITEWATERS_FORMAT, WHITEWATERS_FORMAT_NO_VALUES, WORLDS_FORMAT,
};
use crate::particles::ParticleFrame;
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{BodyId, FrameRate, Pose, Velocity};
use crate::smoke::SmokeFrame;
use crate::solver::{ComputePath, SolvedFrame};
use crate::whitewater::WhitewaterFrame;

/// Bytes of one body in a frames chunk: id, position, rotation, linear
/// and angular velocity, flags.
const BODY_BYTES: usize = 8 + 12 + 16 + 12 + 12 + 1;
/// Bytes of one contact: two ids, point, normal, impulse.
const CONTACT_BYTES: usize = 8 + 8 + 12 + 12 + 4;
/// The least a pair reader asks the file for at a time.
const LEAST_READ: usize = 64 << 10;

/// What a reader keeps of a block.
pub(crate) struct Keep {
    /// Frames (and checkpoints) from `first` to `last`.
    pub first: i32,
    pub last: i32,
    /// Every frame comes in stale: the setup is another.
    pub stale: bool,
    pub checkpoints: bool,
}

impl Keep {
    pub fn everything() -> Keep {
        Keep {
            first: i32::MIN,
            last: i32::MAX,
            stale: false,
            checkpoints: true,
        }
    }

    fn frame(&self, frame: i32) -> bool {
        (self.first..=self.last).contains(&frame)
    }
}

/// A block's header and where its chunks lie.
#[derive(Clone, Debug)]
pub(crate) struct BlockHead {
    pub key: u64,
    pub setup_hash: u64,
    pub solver_name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub frame_rate: FrameRate,
    chunks: Vec<ChunkHead>,
}

#[derive(Clone, Copy, Debug)]
struct ChunkHead {
    tag: [u8; 4],
    codec: u8,
    /// Where the payload starts in the file.
    at: u64,
    stored_len: u64,
    raw_len: u64,
}

/// A cache file open for reading, its headers read.
pub(crate) struct CacheFile {
    file: BufReader<File>,
    heads: Vec<BlockHead>,
}

impl CacheFile {
    pub fn open(path: &Path) -> Result<CacheFile> {
        let file = File::open(path)?;
        let left = file.metadata()?.len();
        let mut src = Source {
            reader: BufReader::new(file),
            left,
        };
        if src.array::<8>()? != MAGIC {
            return format_error("not a simulation cache (wrong magic)");
        }
        let version = src.u32()?;
        if version != VERSION {
            return format_error(&format!("version {version}; this build reads {VERSION}"));
        }
        let mut heads = Vec::new();
        for _ in 0..src.u32()? {
            heads.push(read_head(&mut src)?);
        }
        Ok(CacheFile {
            file: src.reader,
            heads,
        })
    }

    /// The blocks of the file, in its order.
    pub fn heads(&self) -> &[BlockHead] {
        &self.heads
    }

    /// Reads what `keep` asks of a block into `cache`, a frame at a
    /// time; the cache keeps to its budget meanwhile. Returns which path
    /// made the frames.
    pub fn read_block(
        &mut self,
        head: &BlockHead,
        cache: &mut SimCache,
        keep: &Keep,
    ) -> Result<ComputePath> {
        let mut made_by = ComputePath::Cpu;
        // Everything else belongs to frames, so they come first wherever
        // they are in the file; then the broken lists, while no frame
        // has points yet that changing it would read back.
        for chunk in head.chunks.iter().filter(|c| c.tag == TAG_FRAMES) {
            read_frames(&mut self.raw(chunk)?, cache, keep)?;
        }
        for chunk in head.chunks.iter().filter(|c| c.tag == TAG_BROKEN) {
            decode_broken(&self.raw(chunk)?.rest()?, cache)?;
        }
        for chunk in &head.chunks {
            match chunk.tag {
                TAG_MADE_BY => made_by = decode_made_by(&self.raw(chunk)?.rest()?)?,
                TAG_SHAPES => decode_shapes(&self.raw(chunk)?.rest()?, cache)?,
                TAG_BODY_VALUES => {
                    decode_values(&self.raw(chunk)?.rest()?, cache, |s| &mut s.body_values)?
                }
                TAG_CONSTRAINT_VALUES => decode_values(&self.raw(chunk)?.rest()?, cache, |s| {
                    &mut s.constraint_values
                })?,
                TAG_CHECKPOINT if keep.checkpoints => {
                    let mut raw = self.raw(chunk)?;
                    let frame = raw.i32()?;
                    if keep.frame(frame) {
                        cache.store_checkpoint(frame, raw.rest()?);
                    }
                }
                tag => {
                    // A tag no kind has is a later kind of chunk.
                    if let Some(kind) = Kind::ALL.into_iter().find(|k| k.tag() == tag) {
                        read_kind(self.raw(chunk)?, kind, cache, keep)?;
                    }
                }
            }
        }
        cache.trim();
        Ok(made_by)
    }

    /// The block's layer hashes (`TAG_LAYERS`), when the file has them.
    pub(crate) fn layer_hashes(&mut self, head: &BlockHead) -> Result<Option<[u64; 2]>> {
        let Some(chunk) = head.chunks.iter().find(|c| c.tag == TAG_LAYERS) else {
            return Ok(None);
        };
        let mut raw = self.raw(chunk)?;
        Ok(Some([raw.u64()?, raw.u64()?]))
    }

    /// A chunk's raw bytes, unpacked as they are read.
    fn raw(&mut self, chunk: &ChunkHead) -> Result<Source<Box<dyn Read + '_>>> {
        self.file.seek(SeekFrom::Start(chunk.at))?;
        let stored = (&mut self.file).take(chunk.stored_len);
        let reader: Box<dyn Read + '_> = match chunk.codec {
            CODEC_STORED if chunk.stored_len == chunk.raw_len => Box::new(stored),
            CODEC_STORED => return format_error("a chunk is shorter than its header says"),
            CODEC_ZSTD => Box::new(zstd::stream::read::Decoder::with_buffer(stored)?),
            other => return format_error(&format!("unknown chunk codec {other}")),
        };
        Ok(Source {
            reader,
            left: chunk.raw_len,
        })
    }
}

fn read_head(src: &mut Source<BufReader<File>>) -> Result<BlockHead> {
    let key = src.u64()?;
    let setup_hash = src.u64()?;
    let name_len = src.u16()? as usize;
    let solver_name = String::from_utf8(src.bytes(name_len)?)
        .map_err(|_| PhysicsError::Format("solver name is not UTF-8".into()))?;
    let frame_start = src.i32()?;
    let frame_end = src.i32()?;
    let frame_rate = FrameRate {
        num: src.u32()?,
        den: src.u32()?,
    };
    let mut chunks = Vec::new();
    for _ in 0..src.u32()? {
        let tag = src.array::<4>()?;
        let codec = src.array::<4>()?[0];
        let stored_len = src.u64()?;
        let raw_len = src.u64()?;
        let at = src.reader.stream_position()?;
        if stored_len > src.left {
            return format_error("the file ends early");
        }
        src.left -= stored_len;
        src.reader.seek_relative(stored_len as i64)?;
        chunks.push(ChunkHead {
            tag,
            codec,
            at,
            stored_len,
            raw_len,
        });
    }
    Ok(BlockHead {
        key,
        setup_hash,
        solver_name,
        frame_start,
        frame_end,
        frame_rate,
        chunks,
    })
}

/// Bytes read one value after another, failing (not panicking) where
/// they end. `left` is how many there should still be: the file's
/// length, or what a chunk's header says its raw bytes are.
struct Source<R> {
    reader: R,
    left: u64,
}

impl<R: Read> Source<R> {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<()> {
        if bytes.len() as u64 > self.left {
            return format_error("the file ends early");
        }
        self.left -= bytes.len() as u64;
        self.reader.read_exact(bytes).map_err(ended)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0; N];
        self.fill(&mut a)?;
        Ok(a)
    }
    /// The next `n` bytes. Room is only made for what really comes: a
    /// damaged length can't ask for a huge buffer up front.
    fn bytes(&mut self, n: usize) -> Result<Vec<u8>> {
        if n as u64 > self.left {
            return format_error("the file ends early");
        }
        let mut bytes = Vec::new();
        (&mut self.reader).take(n as u64).read_to_end(&mut bytes)?;
        self.left -= bytes.len() as u64;
        if bytes.len() != n {
            return format_error("a chunk is shorter than its header says");
        }
        Ok(bytes)
    }
    /// Everything that is left.
    fn rest(&mut self) -> Result<Vec<u8>> {
        self.bytes(usize::try_from(self.left).unwrap_or(usize::MAX))
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
}

/// A read that found the end where bytes should be.
fn ended(e: std::io::Error) -> PhysicsError {
    if e.kind() == std::io::ErrorKind::UnexpectedEof {
        PhysicsError::Format("a chunk is shorter than its header says".into())
    } else {
        e.into()
    }
}

/// Postcard values read one after another off a chunk's raw bytes,
/// without holding all of the chunk: as many bytes as the value before
/// took (and a bit) are read ahead, and more when that wasn't enough.
struct Pairs<R> {
    source: Source<R>,
    held: Vec<u8>,
    /// How many bytes the next value probably takes.
    guess: usize,
}

impl<R: Read> Pairs<R> {
    fn new(source: Source<R>) -> Self {
        Pairs {
            source,
            held: Vec::new(),
            guess: 0,
        }
    }

    /// The next value; `what` names it in an error.
    fn next<T: DeserializeOwned>(&mut self, what: &str) -> Result<T> {
        let mut want = self.guess;
        loop {
            self.hold(want)?;
            match postcard::take_from_bytes::<T>(&self.held) {
                Ok((value, rest)) => {
                    let used = self.held.len() - rest.len();
                    self.held.drain(..used);
                    self.guess = used + used / 16;
                    return Ok(value);
                }
                // The value goes on past what is held, and there is more.
                Err(postcard::Error::DeserializeUnexpectedEnd) if self.source.left > 0 => {
                    want = self.held.len() * 2;
                }
                Err(e) => return Err(PhysicsError::Format(format!("{what}: {e}"))),
            }
        }
    }

    /// Reads on until `want` bytes are held (never less than
    /// `LEAST_READ`), or the chunk ends.
    fn hold(&mut self, want: usize) -> Result<()> {
        let missing = want.max(LEAST_READ).saturating_sub(self.held.len());
        let take = (missing as u64).min(self.source.left);
        let _ = self.held.try_reserve(take as usize);
        let read = (&mut self.source.reader)
            .take(take)
            .read_to_end(&mut self.held)? as u64;
        // A chunk that ends before its header's length has nothing left.
        self.source.left = if read < take {
            0
        } else {
            self.source.left - read
        };
        Ok(())
    }
}

/// Every pair of a kind's chunk written in layout `T`, one at a time.
fn each_pair<T, K, R: Read>(
    pairs: &mut Pairs<R>,
    what: &str,
    mut each: impl FnMut(i32, Vec<K>) -> Result<()>,
) -> Result<()>
where
    T: DeserializeOwned + Into<K>,
{
    let count: usize = pairs.next(what)?;
    for _ in 0..count {
        let (frame, list): (i32, Vec<T>) = pairs.next(what)?;
        each(frame, list.into_iter().map(Into::into).collect())?;
    }
    Ok(())
}

/// Every frame's bodies and contacts: the frames themselves, their
/// points, cloth and voxels come with the kinds' chunks.
fn read_frames<R: Read>(src: &mut Source<R>, cache: &mut SimCache, keep: &Keep) -> Result<()> {
    for _ in 0..src.u32()? {
        let frame = src.i32()?;
        let flags = src.u8()?;
        let stale = flags & FLAG_STALE != 0;
        let count = src.u32()? as usize;
        let raw = src.bytes(count.saturating_mul(BODY_BYTES))?;
        let mut r = Reader::new(&raw);
        let bodies = (0..count)
            .map(|_| read_body(&mut r))
            .collect::<Result<Vec<_>>>()?;
        let count = src.u32()? as usize;
        let raw = src.bytes(count.saturating_mul(CONTACT_BYTES))?;
        let mut r = Reader::new(&raw);
        let contacts = (0..count)
            .map(|_| read_contact(&mut r))
            .collect::<Result<Vec<_>>>()?;
        if !keep.frame(frame) {
            continue;
        }
        let solved = SolvedFrame {
            state: FrameState {
                frame,
                bodies,
                broken: Vec::new(),
                flips: Vec::new(),
                particles: Vec::new(),
                cloths: Vec::new(),
                mpms: Vec::new(),
                smokes: Vec::new(),
                whitewaters: Vec::new(),
                worlds: Vec::new(),
                shapes: Vec::new(),
                body_values: Default::default(),
                constraint_values: Default::default(),
            },
            contacts,
        };
        let mut cached = CachedFrame::new(solved, stale || keep.stale);
        // Under another setup the whole frame is stale, whatever it was.
        cached.only_layers = stale && !keep.stale && flags & FLAG_ONLY_LAYERS != 0;
        cached.whitewater_stale = cached.only_layers && flags & FLAG_WHITEWATER_KEPT == 0;
        cache.frames.insert(frame, cached);
    }
    Ok(())
}

pub(crate) fn decode_made_by(raw: &[u8]) -> Result<ComputePath> {
    let mut r = Reader::new(raw);
    match r.take(1)?[0] {
        PATH_CPU => Ok(ComputePath::Cpu),
        PATH_GPU => {
            let mut text = || -> Result<String> {
                let len = r.u16()? as usize;
                String::from_utf8(r.take(len)?.to_vec())
                    .map_err(|_| PhysicsError::Format("device name is not UTF-8".into()))
            };
            let device = text()?;
            let driver = text()?;
            Ok(ComputePath::Gpu { device, driver })
        }
        other => format_error(&format!("unknown compute path {other}")),
    }
}

/// The shapes of reshaping bodies onto their frames. A format this build
/// doesn't know leaves the frames with their start shapes.
fn decode_shapes(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, rest)) = raw.split_first() else {
        return format_error("an empty chunk (shapes)");
    };
    if format != SHAPES_FORMAT {
        return Ok(());
    }
    let frames: Vec<(i32, Vec<crate::reshape::ShapeFrame>)> = match postcard::from_bytes(rest) {
        Ok(frames) => frames,
        Err(e) => return format_error(&format!("the shapes don't read: {e}")),
    };
    for (frame, shapes) in frames {
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.shapes = shapes;
        }
    }
    Ok(())
}

/// The body values onto their frames. A format this build doesn't know
/// leaves the frames without them (the rules give them again).
fn decode_values(
    raw: &[u8],
    cache: &mut SimCache,
    into: impl Fn(&mut crate::results::FrameState) -> &mut crate::values::Values,
) -> Result<()> {
    let Some((&format, rest)) = raw.split_first() else {
        return format_error("an empty chunk (values)");
    };
    if format != BODY_VALUES_FORMAT {
        return Ok(());
    }
    let frames: Vec<(i32, crate::values::Values)> = match postcard::from_bytes(rest) {
        Ok(frames) => frames,
        Err(e) => return format_error(&format!("the values don't read: {e}")),
    };
    for (frame, values) in frames {
        if let Some(cached) = cache.frames.get_mut(&frame) {
            *into(&mut cached.solved_mut().state) = values;
        }
    }
    Ok(())
}

fn decode_broken(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let mut r = Reader::new(raw);
    for _ in 0..r.u32()? {
        let frame = r.i32()?;
        let ids = (0..r.u32()?)
            .map(|_| r.u64().map(ConstraintId))
            .collect::<Result<Vec<_>>>()?;
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.broken = ids;
        }
    }
    Ok(())
}

/// One kind's chunk: a format byte, then `(frame, list)` pairs (opsim.rs,
/// `write_kind`). Each pair goes onto its frame as it is read. A format
/// this build doesn't know leaves the frames without the kind.
fn read_kind<R: Read>(
    mut src: Source<R>,
    kind: Kind,
    cache: &mut SimCache,
    keep: &Keep,
) -> Result<()> {
    if src.left == 0 {
        return format_error(&format!("an empty chunk ({})", kind.name()));
    }
    let format = src.u8()?;
    let mut pairs = Pairs::new(src);
    let what = kind.name();
    match kind {
        Kind::Particles if format == PARTICLES_FORMAT => {
            each_pair::<ParticleFrame, _, _>(&mut pairs, what, |frame, list: Vec<ParticleFrame>| {
                if list.iter().any(|s| !s.is_consistent()) {
                    return format_error("a particle frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.particles = list)
            })
        }
        Kind::Particles if format == PARTICLES_FORMAT_NO_VALUES => {
            each_pair::<ParticleFrameNoValues, _, _>(
                &mut pairs,
                what,
                |frame, list: Vec<ParticleFrame>| {
                    if list.iter().any(|s| !s.is_consistent()) {
                        return format_error("a particle frame's lists differ in length");
                    }
                    put(cache, keep, frame, |state| state.particles = list)
                },
            )
        }
        Kind::Cloths if format == CLOTHS_FORMAT => {
            each_pair::<ClothFrame, _, _>(&mut pairs, what, |frame, list: Vec<ClothFrame>| {
                if list.iter().any(|c| !c.is_consistent()) {
                    return format_error("a cloth frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.cloths = list)
            })
        }
        Kind::Cloths if format == CLOTHS_FORMAT_NO_RODS => {
            each_pair::<ClothFrameNoRods, _, _>(&mut pairs, what, |frame, list: Vec<ClothFrame>| {
                if list.iter().any(|c| !c.is_consistent()) {
                    return format_error("a cloth frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.cloths = list)
            })
        }
        Kind::Cloths if format == CLOTHS_FORMAT_NO_TEARS => each_pair::<ClothFrameNoTears, _, _>(
            &mut pairs,
            what,
            |frame, list: Vec<ClothFrame>| {
                if list.iter().any(|c| !c.is_consistent()) {
                    return format_error("a cloth frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.cloths = list)
            },
        ),
        Kind::Cloths if format == CLOTHS_FORMAT_NO_VALUES => each_pair::<ClothFrameNoValues, _, _>(
            &mut pairs,
            what,
            |frame, list: Vec<ClothFrame>| {
                if list.iter().any(|c| !c.is_consistent()) {
                    return format_error("a cloth frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.cloths = list)
            },
        ),
        Kind::Flips => {
            each_flip_pair(format, &mut pairs, |frame, list| {
                if list.iter().any(|f| !f.is_consistent()) {
                    return format_error("a liquid frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.flips = list)
            })?;
            Ok(())
        }
        Kind::Mpms => {
            each_mpm_pair(format, &mut pairs, |frame, list| {
                if list.iter().any(|m| !m.is_consistent()) {
                    return format_error("a material point frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.mpms = list)
            })?;
            Ok(())
        }
        Kind::Smokes => {
            each_smoke_pair(format, &mut pairs, |frame, list| {
                if list.iter().any(|s| !s.is_consistent()) {
                    return format_error("a smoke frame's channels don't fit its box");
                }
                put(cache, keep, frame, |state| state.smokes = list)
            })?;
            Ok(())
        }
        Kind::Whitewaters => {
            let each = |frame, list: Vec<WhitewaterFrame>| {
                if list.iter().any(|w| !w.is_consistent()) {
                    return format_error("a whitewater frame's lists differ in length");
                }
                put(cache, keep, frame, |state| state.whitewaters = list)
            };
            match format {
                WHITEWATERS_FORMAT => each_pair::<WhitewaterFrame, _, _>(&mut pairs, what, each),
                WHITEWATERS_FORMAT_NO_VALUES => {
                    each_pair::<WhitewaterFrameNoValues, _, _>(&mut pairs, what, each)
                }
                _ => Ok(()), // a later format
            }
        }
        Kind::Worlds if format == WORLDS_FORMAT => {
            use crate::solver_world::FrameBytes;
            let mut dropped = Vec::new();
            each_pair::<FrameBytes, _, _>(&mut pairs, what, |frame, list: Vec<FrameBytes>| {
                let read: Vec<_> = list.iter().filter_map(FrameBytes::unpack).collect();
                if read.len() < list.len() {
                    dropped.push(frame);
                }
                put(cache, keep, frame, |state| state.worlds = read)
            })?;
            // A world frame that doesn't read is made again where it can
            // be (a kit world's, from the frames around it).
            for frame in dropped {
                cache.mark_layers_stale_at(frame);
            }
            Ok(())
        }
        _ => Ok(()), // a later format
    }
}

/// Puts one kind's list on a frame the reader keeps.
fn put(
    cache: &mut SimCache,
    keep: &Keep,
    frame: i32,
    fill: impl FnOnce(&mut FrameState),
) -> Result<()> {
    if keep.frame(frame) {
        cache.fill_frame(frame, fill);
    }
    Ok(())
}

/// The pairs of a liquid chunk in `format`, older layouts brought up to
/// today's; `false` for a format this reader doesn't know.
fn each_flip_pair<R: Read>(
    format: u8,
    pairs: &mut Pairs<R>,
    each: impl FnMut(i32, Vec<FlipFrame>) -> Result<()>,
) -> Result<bool> {
    let what = Kind::Flips.name();
    match format {
        FLIPS_FORMAT => each_pair::<FlipFrame, _, _>(pairs, what, each)?,
        FLIPS_FORMAT_NO_AFFINE => each_pair::<FlipFrameNoAffine, _, _>(pairs, what, each)?,
        FLIPS_FORMAT_NO_REST => each_pair::<FlipFrameNoRest, _, _>(pairs, what, each)?,
        FLIPS_FORMAT_NO_INTERIOR => each_pair::<FlipFrameNoInterior, _, _>(pairs, what, each)?,
        FLIPS_FORMAT_NO_VALUES => each_pair::<FlipFrameNoValues, _, _>(pairs, what, each)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Each frame's liquid domains.
#[cfg(test)]
pub(crate) type FlipFrames = Vec<(i32, Vec<FlipFrame>)>;

/// The `(frame, domains)` pairs of a liquid chunk's body in `format`, or
/// `None` for a format this reader doesn't know.
#[cfg(test)]
pub(crate) fn flip_frames(format: u8, body: &[u8]) -> Result<Option<FlipFrames>> {
    let mut frames = Vec::new();
    let source = Source {
        reader: body,
        left: body.len() as u64,
    };
    let known = each_flip_pair(format, &mut Pairs::new(source), |frame, list| {
        frames.push((frame, list));
        Ok(())
    })?;
    Ok(known.then_some(frames))
}

/// Each `(frame, domains)` pair of a smoke chunk's body in `format`;
/// `false` for a format this reader doesn't know (a later one).
fn each_smoke_pair<R: Read>(
    format: u8,
    pairs: &mut Pairs<R>,
    each: impl FnMut(i32, Vec<SmokeFrame>) -> Result<()>,
) -> Result<bool> {
    let what = Kind::Smokes.name();
    match format {
        SMOKES_FORMAT => each_pair::<SmokeFrame, _, _>(pairs, what, each)?,
        SMOKES_FORMAT_DENSE => each_pair::<SmokeFrameDense, _, _>(pairs, what, each)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Each frame's smoke domains.
#[cfg(test)]
pub(crate) type SmokeFrames = Vec<(i32, Vec<SmokeFrame>)>;

/// The `(frame, domains)` pairs of a smoke chunk's body in `format`, or
/// `None` for a format this reader doesn't know.
#[cfg(test)]
pub(crate) fn smoke_frames(format: u8, body: &[u8]) -> Result<Option<SmokeFrames>> {
    let mut frames = Vec::new();
    let source = Source {
        reader: body,
        left: body.len() as u64,
    };
    let known = each_smoke_pair(format, &mut Pairs::new(source), |frame, list| {
        frames.push((frame, list));
        Ok(())
    })?;
    Ok(known.then_some(frames))
}

/// A smoke frame as format 1 wrote it, always dense over its box.
#[derive(serde::Deserialize)]
struct SmokeFrameDense {
    smoke: crate::smoke::SmokeId,
    dims: [u32; 3],
    origin: [f32; 3],
    voxel_size: f32,
    active_min: [u32; 3],
    active_max: [u32; 3],
    density: Vec<f32>,
    temperature: Vec<f32>,
    fuel: Vec<f32>,
    flame: Vec<f32>,
    velocity: Vec<[f32; 3]>,
}

impl From<SmokeFrameDense> for SmokeFrame {
    fn from(f: SmokeFrameDense) -> SmokeFrame {
        SmokeFrame {
            smoke: f.smoke,
            dims: f.dims,
            origin: f.origin,
            voxel_size: f.voxel_size,
            active_min: f.active_min,
            active_max: f.active_max,
            density: f.density,
            temperature: f.temperature,
            fuel: f.fuel,
            flame: f.flame,
            velocity: f.velocity,
            tiles: Vec::new(),
        }
    }
}

/// A cloth frame as format 1 wrote it, before simulation values.
#[derive(serde::Deserialize)]
struct ClothFrameNoValues {
    cloth: crate::cloth::ClothId,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
}

impl From<ClothFrameNoValues> for ClothFrame {
    fn from(f: ClothFrameNoValues) -> ClothFrame {
        ClothFrame {
            cloth: f.cloth,
            positions: f.positions,
            velocities: f.velocities,
            values: crate::values::Values::default(),
            torn: Vec::new(),
            turns: Vec::new(),
            spins: Vec::new(),
        }
    }
}

/// A cloth frame as format 3 wrote it, before rope turns.
#[derive(serde::Deserialize)]
struct ClothFrameNoRods {
    cloth: crate::cloth::ClothId,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    values: crate::values::Values,
    torn: Vec<[u32; 2]>,
}

impl From<ClothFrameNoRods> for ClothFrame {
    fn from(f: ClothFrameNoRods) -> ClothFrame {
        ClothFrame {
            cloth: f.cloth,
            positions: f.positions,
            velocities: f.velocities,
            values: f.values,
            torn: f.torn,
            turns: Vec::new(),
            spins: Vec::new(),
        }
    }
}

/// A cloth frame as format 2 wrote it, before torn springs.
#[derive(serde::Deserialize)]
struct ClothFrameNoTears {
    cloth: crate::cloth::ClothId,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    values: crate::values::Values,
}

impl From<ClothFrameNoTears> for ClothFrame {
    fn from(f: ClothFrameNoTears) -> ClothFrame {
        ClothFrame {
            cloth: f.cloth,
            positions: f.positions,
            velocities: f.velocities,
            values: f.values,
            torn: Vec::new(),
            turns: Vec::new(),
            spins: Vec::new(),
        }
    }
}

/// A particle frame as format 1 wrote it, before simulation values.
#[derive(serde::Deserialize)]
struct ParticleFrameNoValues {
    system: crate::particles::ParticleSystemId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    orientations: Vec<[f32; 4]>,
    spins: Vec<[f32; 3]>,
    scales: Vec<f32>,
    ages: Vec<f32>,
    lifetimes: Vec<f32>,
    prototypes: Vec<u32>,
    next_id: u64,
    carry: Vec<(crate::particles::EmitterId, f32)>,
    hits: Vec<[f32; 3]>,
    deaths: Vec<[f32; 3]>,
}

impl From<ParticleFrameNoValues> for ParticleFrame {
    fn from(f: ParticleFrameNoValues) -> ParticleFrame {
        ParticleFrame {
            system: f.system,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            orientations: f.orientations,
            spins: f.spins,
            scales: f.scales,
            ages: f.ages,
            lifetimes: f.lifetimes,
            prototypes: f.prototypes,
            next_id: f.next_id,
            carry: f.carry,
            hits: f.hits,
            deaths: f.deaths,
            values: Default::default(),
        }
    }
}

/// A whitewater frame as format 1 wrote it, before ages and values.
#[derive(serde::Deserialize)]
struct WhitewaterFrameNoValues {
    whitewater: crate::whitewater::WhitewaterId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    kinds: Vec<crate::whitewater::WhitewaterKind>,
    lifetimes: Vec<f32>,
    next_id: u64,
}

impl From<WhitewaterFrameNoValues> for WhitewaterFrame {
    fn from(w: WhitewaterFrameNoValues) -> WhitewaterFrame {
        WhitewaterFrame {
            ages: vec![0.0; w.ids.len()],
            whitewater: w.whitewater,
            ids: w.ids,
            positions: w.positions,
            velocities: w.velocities,
            kinds: w.kinds,
            lifetimes: w.lifetimes,
            values: Default::default(),
            next_id: w.next_id,
        }
    }
}

/// A liquid frame as format 4 wrote it, before simulation values.
#[derive(serde::Deserialize)]
struct FlipFrameNoValues {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    rest: Vec<[f32; 3]>,
    rest_distortion: Vec<f32>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
    interior: Vec<crate::flip::InteriorCell>,
    grid_origin: [f32; 3],
    grid_size: [u32; 3],
    band_volume: f64,
}

impl From<FlipFrameNoValues> for FlipFrame {
    fn from(f: FlipFrameNoValues) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: f.affine,
            rest: f.rest,
            rest_distortion: f.rest_distortion,
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            interior: f.interior,
            grid_origin: f.grid_origin,
            grid_size: f.grid_size,
            band_volume: f.band_volume,
            values: Default::default(),
            kin: Default::default(),
        }
    }
}

/// A liquid frame as format 3 wrote it, before the narrow band.
#[derive(serde::Deserialize)]
struct FlipFrameNoInterior {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    rest: Vec<[f32; 3]>,
    rest_distortion: Vec<f32>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoInterior> for FlipFrame {
    fn from(f: FlipFrameNoInterior) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: f.affine,
            rest: f.rest,
            rest_distortion: f.rest_distortion,
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// A liquid frame as format 2 wrote it, before rest layers.
#[derive(serde::Deserialize)]
struct FlipFrameNoRest {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoRest> for FlipFrame {
    fn from(f: FlipFrameNoRest) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: f.affine,
            rest: Vec::new(),
            rest_distortion: Vec::new(),
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// A liquid frame as format 1 wrote it, before APIC.
#[derive(serde::Deserialize)]
struct FlipFrameNoAffine {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoAffine> for FlipFrame {
    fn from(f: FlipFrameNoAffine) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: Vec::new(),
            rest: Vec::new(),
            rest_distortion: Vec::new(),
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// The pairs of a material point chunk in `format`, like
/// `each_flip_pair`.
fn each_mpm_pair<R: Read>(
    format: u8,
    pairs: &mut Pairs<R>,
    each: impl FnMut(i32, Vec<MpmFrame>) -> Result<()>,
) -> Result<bool> {
    let what = Kind::Mpms.name();
    match format {
        MPMS_FORMAT => each_pair::<MpmFrame, _, _>(pairs, what, each)?,
        MPMS_FORMAT_NO_VALUES => each_pair::<MpmFrameNoValues, _, _>(pairs, what, each)?,
        MPMS_FORMAT_NO_REST => each_pair::<MpmFrameNoRest, _, _>(pairs, what, each)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Each frame's material bodies.
#[cfg(test)]
pub(crate) type MpmFrames = Vec<(i32, Vec<MpmFrame>)>;

/// The `(frame, bodies)` pairs of a material point chunk's body in
/// `format`, or `None` for a format this reader doesn't know.
#[cfg(test)]
pub(crate) fn mpm_frames(format: u8, body: &[u8]) -> Result<Option<MpmFrames>> {
    let mut frames = Vec::new();
    let source = Source {
        reader: body,
        left: body.len() as u64,
    };
    let known = each_mpm_pair(format, &mut Pairs::new(source), |frame, list| {
        frames.push((frame, list));
        Ok(())
    })?;
    Ok(known.then_some(frames))
}

/// The `(frame, systems)` pairs of a particle chunk's body in `format`.
#[cfg(test)]
pub(crate) fn particle_frames(format: u8, body: &[u8]) -> Result<Vec<(i32, Vec<ParticleFrame>)>> {
    let mut frames = Vec::new();
    let source = Source {
        reader: body,
        left: body.len() as u64,
    };
    let mut pairs = Pairs::new(source);
    let each = |frame, list| {
        frames.push((frame, list));
        Ok(())
    };
    if format == PARTICLES_FORMAT_NO_VALUES {
        each_pair::<ParticleFrameNoValues, _, _>(&mut pairs, "particles", each)?;
    } else {
        each_pair::<ParticleFrame, _, _>(&mut pairs, "particles", each)?;
    }
    Ok(frames)
}

/// A material point frame as format 1 wrote it, before rest layers.
#[derive(serde::Deserialize)]
struct MpmFrameNoRest {
    mpm: crate::mpm::MpmId,
    ids: Vec<u32>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    deformation: Vec<[f32; 9]>,
    plastic: Vec<f32>,
}

impl From<MpmFrameNoRest> for MpmFrame {
    fn from(m: MpmFrameNoRest) -> MpmFrame {
        MpmFrame {
            mpm: m.mpm,
            ids: m.ids,
            positions: m.positions,
            velocities: m.velocities,
            affine: m.affine,
            deformation: m.deformation,
            plastic: m.plastic,
            rest: Vec::new(),
            rest_distortion: Vec::new(),
            values: Default::default(),
        }
    }
}

/// A material point frame as format 2 wrote it, before simulation values.
#[derive(serde::Deserialize)]
struct MpmFrameNoValues {
    mpm: crate::mpm::MpmId,
    ids: Vec<u32>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    deformation: Vec<[f32; 9]>,
    plastic: Vec<f32>,
    rest: Vec<[f32; 3]>,
    rest_distortion: Vec<f32>,
}

impl From<MpmFrameNoValues> for MpmFrame {
    fn from(m: MpmFrameNoValues) -> MpmFrame {
        MpmFrame {
            mpm: m.mpm,
            ids: m.ids,
            positions: m.positions,
            velocities: m.velocities,
            affine: m.affine,
            deformation: m.deformation,
            plastic: m.plastic,
            rest: m.rest,
            rest_distortion: m.rest_distortion,
            values: Default::default(),
        }
    }
}

fn read_body(r: &mut Reader) -> Result<BodyState> {
    let id = BodyId(r.u64()?);
    let position = r.f32s()?;
    let rotation = r.f32s()?;
    let linear = r.f32s()?;
    let angular = r.f32s()?;
    let asleep = r.u8()? & FLAG_ASLEEP != 0;
    Ok(BodyState {
        id,
        pose: Pose { position, rotation },
        velocity: Velocity { linear, angular },
        asleep,
    })
}

fn read_contact(r: &mut Reader) -> Result<Contact> {
    let bodies = [BodyId(r.u64()?), BodyId(r.u64()?)];
    let point = r.f32s()?;
    let normal = r.f32s()?;
    let [impulse] = r.f32s()?;
    Ok(Contact {
        bodies,
        point,
        normal,
        impulse,
    })
}

fn format_error<T>(message: &str) -> Result<T> {
    Err(PhysicsError::Format(message.into()))
}

/// Reads little-endian values off a byte slice, failing (not panicking) at
/// the end.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return format_error("the file ends early");
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut values = [0.0; N];
        for v in &mut values {
            *v = f32::from_le_bytes(self.array()?);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives a little at a time, as an unpacker does.
    struct Trickle<'a>(&'a [u8]);

    impl Read for Trickle<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let n = into.len().min(self.0.len()).min(1000);
            into[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    /// Lists far smaller and far bigger than the one before, and than
    /// what is read ahead.
    #[test]
    fn values_of_any_size_come_one_after_another() {
        let values: Vec<Vec<u32>> = [3, 70_000, 5, 300_000, 0, 40_000, 40_100]
            .map(|n| (0..n).collect())
            .to_vec();
        let mut raw = Vec::new();
        for value in &values {
            raw = postcard::to_extend(value, raw).unwrap();
        }
        let mut pairs = Pairs::new(Source {
            reader: Trickle(&raw),
            left: raw.len() as u64,
        });
        for value in &values {
            assert!(&pairs.next::<Vec<u32>>("test").unwrap() == value);
        }
        assert!(pairs.next::<Vec<u32>>("test").is_err(), "nothing is left");
    }

    #[test]
    fn a_chunk_shorter_than_its_header_is_an_error() {
        let raw = postcard::to_stdvec(&(0..100_000u32).collect::<Vec<_>>()).unwrap();
        let mut pairs = Pairs::new(Source {
            reader: &raw[..raw.len() / 2],
            left: raw.len() as u64,
        });
        let error = pairs.next::<Vec<u32>>("test").unwrap_err();
        assert!(matches!(error, PhysicsError::Format(_)), "{error}");
    }
}
