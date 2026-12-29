// SPDX-License-Identifier: MIT
// Part of the Operandi kit SDK; see LICENSE in this crate and LICENSE-SDK.

//! One layout for every whole mesh that crosses between Operandi and a kit:
//! a Mesh Stack step's input and result, and a kit command that reads or
//! writes a mesh item (docs/guide/src/kits/mesh-packet.md).
//!
//! A packet is a header, the streams' bytes and a table naming the streams.
//! All numbers are little endian and every stream starts on an 8-byte
//! boundary, so a reader can use the bytes where they lie. The table says
//! what each stream is, so a later version can add streams and a kit built
//! today skips the ones it doesn't know. What the numbers mean for a mesh
//! (which maps follow which points) is the host's side:
//! `operandi-core/src/kits/mesh_packet.rs`.

/// The first bytes of every packet.
pub const MAGIC: [u8; 8] = *b"OPDIMESH";
/// A reader refuses another major version; a minor one only adds streams.
pub const MAJOR: u32 = 1;
pub const MINOR: u32 = 1;
/// Bytes in this version's header and in one row of its table. Both are
/// written into the packet, so either can grow without a new major version.
pub const HEADER_BYTES: usize = 64;
pub const ENTRY_BYTES: usize = 64;
/// Every stream starts on a multiple of this.
pub const ALIGN: usize = 8;
/// "No name" and "no string" in a u32 that points into the string table.
pub const NONE: u32 = u32::MAX;
/// The mesh a step works on, or a reply's one mesh. Linked meshes follow.
pub const MAIN: u32 = 0;

/// What a stream holds ([`Stream::kind`]). Numbers are never reused.
pub mod stream {
    /// Where each string ends in `STRING_BYTES` (u32), preceded by a 0.
    pub const STRING_ENDS: u32 = 1;
    /// UTF-8 text of every name, one after the other (u8).
    pub const STRING_BYTES: u32 = 2;
    /// Point positions in item space, metres (f64 x3).
    pub const POSITIONS: u32 = 10;
    /// Where each polygon's corners start, and the end (u32, polygons + 1).
    pub const FACE_OFFSETS: u32 = 11;
    /// Each corner's point (u32).
    pub const CORNER_POINTS: u32 = 12;
    /// Each polygon's material and part names (u32 into the strings).
    pub const FACE_MATERIAL: u32 = 13;
    pub const FACE_PART: u32 = 14;
    /// Each polygon's kind, from [`super::face_kind`] (u8).
    pub const FACE_KIND: u32 = 15;
    /// Each polygon's switches, from [`super::face_flag`] (u8).
    pub const FACE_FLAGS: u32 = 16;
    /// Vertex maps. The entry's name is the map's.
    pub const MAP_UV: u32 = 20;
    pub const MAP_WEIGHT: u32 = 21;
    pub const MAP_COLOR: u32 = 22;
    pub const MAP_MORPH: u32 = 23;
    /// What a Replicator reads from a point cloud: a rotation (radians) and
    /// a scale per point (f64 x3), and which variant a copy shows (f64).
    pub const ROTATIONS: u32 = 30;
    pub const SCALES: u32 = 31;
    pub const MEMBERS: u32 = 32;
    /// Edge weights: point pairs (u32 x2) and their weights (f64).
    pub const CREASE_EDGES: u32 = 40;
    pub const CREASE_WEIGHTS: u32 = 41;
    /// The step's selection: indices of the entry's domain (u32; x2 for
    /// edges). No stream means everything is selected.
    pub const SELECTED: u32 = 50;
    /// The step's falloffs: a weight per point, 0 to 1 (f64). No stream
    /// means every point has weight 1.
    pub const FALLOFF: u32 = 51;
    /// Each point's mirror partner (u32, [`super::NONE`] for a point with
    /// none), for a tool while Symmetry is on. Since 1.1.
    pub const MIRROR_POINTS: u32 = 52;
    /// Which input point or polygon each one in the reply came from (u32,
    /// [`super::NONE`] for a new one).
    pub const SOURCE_POINTS: u32 = 60;
    pub const SOURCE_POLYGONS: u32 = 61;
    /// A linked item: its id (u64), and its world matrix by columns (f64
    /// x16). The entry's name on `ITEM_ID` is the item's.
    pub const ITEM_ID: u32 = 70;
    pub const ITEM_WORLD: u32 = 71;
}

/// What a stream has a row for.
pub mod domain {
    pub const NONE: u32 = 0;
    pub const POINT: u32 = 1;
    pub const POLYGON: u32 = 2;
    pub const CORNER: u32 = 3;
    pub const EDGE: u32 = 4;
}

/// Bits of an entry's flags.
pub mod flag {
    /// A reply's stream with no rows: leave the input's data as it is.
    pub const KEEP: u32 = 1;
    /// A colour map whose alpha is a value of its own.
    pub const RGBA: u32 = 2;
    /// A morph map that holds positions instead of offsets.
    pub const ABSOLUTE: u32 = 4;
    /// The selected UV map. Only told, never set by a reply.
    pub const CURRENT: u32 = 8;
}

/// `FACE_KIND` values: a polygon's kind.
pub mod face_kind {
    pub const FACE: u8 = 0;
    pub const SUBDIVISION: u8 = 1;
    pub const CATMULL_CLARK: u8 = 2;
    pub const PATCH: u8 = 3;
    pub const LINE: u8 = 4;
    pub const CLOSED_LINE: u8 = 5;
    pub const CURVE: u8 = 6;
    pub const CLOSED_CURVE: u8 = 7;
    pub const BSPLINE: u8 = 8;
    pub const CLOSED_BSPLINE: u8 = 9;
    pub const BEZIER: u8 = 10;
    pub const CLOSED_BEZIER: u8 = 11;
    /// In a reply: this one polygon stays the kind it was, or gets a new
    /// polygon's. `FACE_FLAGS` uses the same number the same way.
    pub const UNSAID: u8 = 255;
}

/// Bits of `FACE_FLAGS`.
pub mod face_flag {
    pub const SMOOTH: u8 = 1;
    /// A curve's first and last points only shape its ends.
    pub const START_CONTROL: u8 = 2;
    pub const END_CONTROL: u8 = 4;
    /// In a reply that only says `SMOOTH`: a curve's ends stay as they were.
    pub const SAME_ENDS: u8 = 8;
}

/// A stream's number type, as its table entry gives it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Element {
    U8 = 1,
    U32 = 2,
    U64 = 3,
    F64 = 4,
}

impl Element {
    fn read(code: u32) -> Option<Self> {
        Some(match code {
            1 => Self::U8,
            2 => Self::U32,
            3 => Self::U64,
            4 => Self::F64,
            _ => return None,
        })
    }

    pub fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::U32 => 4,
            Self::U64 | Self::F64 => 8,
        }
    }
}

/// A row of the table: what a stream is and where its bytes lie.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stream {
    pub mesh: u32,
    /// From [`stream`].
    pub kind: u32,
    /// `None` for a number type of a later version.
    pub element: Option<Element>,
    /// Numbers per row.
    pub width: u32,
    /// Index into the strings, or [`NONE`].
    pub name: u32,
    /// From [`domain`].
    pub domain: u32,
    /// From [`flag`].
    pub flags: u32,
    pub offset: u64,
    pub rows: u64,
    /// Where one byte per row says whether the row has a value; 0 when
    /// every row has one.
    pub presence: u64,
}

impl Stream {
    pub fn keeps(&self) -> bool {
        self.flags & flag::KEEP != 0
    }
}

/// What a stream is, for [`Writer::write`].
#[derive(Clone, Copy, Debug)]
pub struct Label {
    pub mesh: u32,
    pub kind: u32,
    pub domain: u32,
    pub name: u32,
    pub flags: u32,
}

impl Label {
    pub fn new(mesh: u32, kind: u32, domain: u32) -> Self {
        Self {
            mesh,
            kind,
            domain,
            name: NONE,
            flags: 0,
        }
    }

    pub fn named(self, name: u32) -> Self {
        Self { name, ..self }
    }

    pub fn flags(self, flags: u32) -> Self {
        Self { flags, ..self }
    }
}

/// A number a stream can hold.
pub trait Number: Copy {
    const ELEMENT: Element;
    fn put(self, out: &mut Vec<u8>);
    /// Reads one value from exactly its own bytes.
    fn get(bytes: &[u8]) -> Self;
}

macro_rules! number {
    ($type:ty, $element:ident) => {
        impl Number for $type {
            const ELEMENT: Element = Element::$element;
            fn put(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn get(bytes: &[u8]) -> Self {
                Self::from_le_bytes(bytes.try_into().expect("one value's bytes"))
            }
        }
    };
}
number!(u8, U8);
number!(u32, U32);
number!(u64, U64);
number!(f64, F64);

/// Builds a packet, stream by stream.
pub struct Writer {
    bytes: Vec<u8>,
    entries: Vec<Stream>,
    string_ends: Vec<u32>,
    string_bytes: Vec<u8>,
    basis: u64,
    meshes: u32,
}

impl Writer {
    /// `basis` names the state of the mesh the packet was read from (0 for
    /// none). A reply carries its request's basis back.
    pub fn new(basis: u64, meshes: u32) -> Self {
        Self {
            bytes: vec![0; HEADER_BYTES],
            entries: Vec::new(),
            string_ends: vec![0],
            string_bytes: Vec::new(),
            basis,
            meshes,
        }
    }

    /// Room for `bytes` more, when the size is known.
    pub fn reserve(&mut self, bytes: usize) {
        self.bytes.reserve(bytes);
    }

    /// Adds a string and gives its index. The caller keeps the indices of
    /// the ones it uses again.
    pub fn string(&mut self, text: &str) -> Result<u32, String> {
        let end = self
            .string_bytes
            .len()
            .checked_add(text.len())
            .and_then(|end| u32::try_from(end).ok())
            .ok_or("The mesh's names are too long for one packet")?;
        self.string_bytes.extend_from_slice(text.as_bytes());
        self.string_ends.push(end);
        Ok((self.string_ends.len() - 2) as u32)
    }

    /// A stream of rows of `N` numbers that all have a value.
    pub fn write<T: Number, const N: usize>(
        &mut self,
        label: Label,
        rows: impl IntoIterator<Item = [T; N]>,
    ) {
        let offset = self.align();
        let mut count = 0;
        for row in rows {
            for value in row {
                value.put(&mut self.bytes);
            }
            count += 1;
        }
        self.entry::<T, N>(label, offset, count, 0);
    }

    /// A stream in which some rows have no value.
    pub fn write_sparse<T: Number + Default, const N: usize>(
        &mut self,
        label: Label,
        rows: impl IntoIterator<Item = Option<[T; N]>>,
    ) {
        let offset = self.align();
        let mut present = Vec::new();
        for row in rows {
            present.push(u8::from(row.is_some()));
            for value in row.unwrap_or([T::default(); N]) {
                value.put(&mut self.bytes);
            }
        }
        let rows = present.len() as u64;
        let presence = if present.contains(&0) {
            let presence = self.align();
            self.bytes.extend_from_slice(&present);
            presence
        } else {
            0
        };
        self.entry::<T, N>(label, offset, rows, presence);
    }

    /// Says that a reply leaves this stream's data as the input has it.
    pub fn keep(&mut self, label: Label) {
        let label = label.flags(label.flags | flag::KEEP);
        self.entry::<u8, 1>(label, 0, 0, 0);
    }

    pub fn finish(mut self) -> Vec<u8> {
        let ends = std::mem::take(&mut self.string_ends);
        let text = std::mem::take(&mut self.string_bytes);
        if !text.is_empty() || ends.len() > 1 {
            let label = |kind| Label::new(MAIN, kind, domain::NONE);
            self.write(label(stream::STRING_ENDS), ends.into_iter().map(|n| [n]));
            self.write(label(stream::STRING_BYTES), text.into_iter().map(|b| [b]));
        }
        let table = self.align();
        for entry in &self.entries {
            let element = entry.element.map_or(0, |e| e as u32);
            for value in [
                entry.mesh,
                entry.kind,
                element,
                entry.width,
                entry.name,
                entry.domain,
                entry.flags,
                0,
            ] {
                value.put(&mut self.bytes);
            }
            for value in [entry.offset, entry.rows, entry.presence, 0] {
                value.put(&mut self.bytes);
            }
        }
        let mut header = Vec::with_capacity(HEADER_BYTES);
        header.extend_from_slice(&MAGIC);
        for value in [MAJOR, MINOR, HEADER_BYTES as u32, ENTRY_BYTES as u32] {
            value.put(&mut header);
        }
        for value in [self.bytes.len() as u64, self.basis, table] {
            value.put(&mut header);
        }
        for value in [self.entries.len() as u32, self.meshes, 0, 0] {
            value.put(&mut header);
        }
        self.bytes[..HEADER_BYTES].copy_from_slice(&header);
        self.bytes
    }

    fn align(&mut self) -> u64 {
        self.bytes
            .resize(self.bytes.len().next_multiple_of(ALIGN), 0);
        self.bytes.len() as u64
    }

    fn entry<T: Number, const N: usize>(
        &mut self,
        label: Label,
        offset: u64,
        rows: u64,
        presence: u64,
    ) {
        let Label {
            mesh,
            kind,
            domain,
            name,
            flags,
        } = label;
        self.entries.push(Stream {
            mesh,
            kind,
            element: Some(T::ELEMENT),
            width: N as u32,
            name,
            domain,
            flags,
            offset,
            rows,
            presence,
        });
    }
}

/// A packet's table, checked: every stream lies inside the bytes.
pub struct Packet<'a> {
    bytes: &'a [u8],
    pub basis: u64,
    pub meshes: u32,
    pub streams: Vec<Stream>,
    strings: Vec<&'a str>,
}

const DAMAGED: &str = "The mesh packet is damaged";

impl<'a> Packet<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let head = Fields(
            bytes
                .get(..HEADER_BYTES)
                .ok_or("The mesh packet is too short")?,
        );
        if head.0[..MAGIC.len()] != MAGIC {
            return Err("This isn't a mesh packet".into());
        }
        let major = head.u32(8);
        if major != MAJOR {
            return Err(format!(
                "This mesh packet has version {major}; this Operandi reads version {MAJOR}"
            ));
        }
        let (header_bytes, entry_bytes) = (head.u32(16) as usize, head.u32(20) as usize);
        let (total, basis, table) = (head.u64(24), head.u64(32), head.u64(40));
        let (count, meshes) = (head.u32(48) as usize, head.u32(52));
        if header_bytes < HEADER_BYTES
            || entry_bytes < ENTRY_BYTES
            || total != bytes.len() as u64
            || !table.is_multiple_of(ALIGN as u64)
        {
            return Err(DAMAGED.into());
        }
        let table = usize::try_from(table)
            .ok()
            .and_then(|start| {
                let length = count.checked_mul(entry_bytes)?;
                bytes.get(start..start.checked_add(length)?)
            })
            .ok_or(DAMAGED)?;
        let mut packet = Self {
            bytes,
            basis,
            meshes,
            streams: Vec::with_capacity(count),
            strings: Vec::new(),
        };
        for row in table.chunks_exact(entry_bytes) {
            let row = Fields(row);
            let entry = Stream {
                mesh: row.u32(0),
                kind: row.u32(4),
                element: Element::read(row.u32(8)),
                width: row.u32(12),
                name: row.u32(16),
                domain: row.u32(20),
                flags: row.u32(24),
                offset: row.u64(32),
                rows: row.u64(40),
                presence: row.u64(48),
            };
            packet.check(&entry)?;
            packet.streams.push(entry);
        }
        packet.strings = packet.read_strings()?;
        if packet
            .streams
            .iter()
            .any(|s| s.name != NONE && packet.string(s.name).is_none())
        {
            return Err(DAMAGED.into());
        }
        Ok(packet)
    }

    fn check(&self, entry: &Stream) -> Result<(), String> {
        let inside = |offset: u64, length: Option<u64>| {
            offset.is_multiple_of(ALIGN as u64)
                && length
                    .and_then(|length| offset.checked_add(length))
                    .is_some_and(|end| end <= self.bytes.len() as u64)
        };
        // A later version's number type has a size only that version knows.
        let size = entry.element.map_or(0, |e| e.bytes() as u64);
        let length = entry
            .rows
            .checked_mul(u64::from(entry.width))
            .and_then(|n| n.checked_mul(size));
        if entry.mesh >= self.meshes.max(1)
            || entry.width == 0
            || !inside(entry.offset, length)
            || !inside(entry.presence, Some(entry.rows))
            || (entry.keeps() && entry.rows != 0)
        {
            return Err(DAMAGED.into());
        }
        Ok(())
    }

    fn read_strings(&self) -> Result<Vec<&'a str>, String> {
        let find = |kind| self.streams.iter().find(|s| s.kind == kind);
        let (Some(ends), Some(text)) = (find(stream::STRING_ENDS), find(stream::STRING_BYTES))
        else {
            return Ok(Vec::new());
        };
        let text = self.raw::<u8, 1>(text)?;
        let mut start = None;
        let mut out = Vec::new();
        for [end] in self.rows::<u32, 1>(ends)? {
            if let Some(start) = start {
                let piece = text.get(start..end as usize).ok_or(DAMAGED)?;
                out.push(std::str::from_utf8(piece).map_err(|_| "A name isn't UTF-8 text")?);
            }
            start = Some(end as usize);
        }
        Ok(out)
    }

    pub fn string(&self, index: u32) -> Option<&'a str> {
        self.strings.get(index as usize).copied()
    }

    pub fn name(&self, stream: &Stream) -> &'a str {
        self.string(stream.name).unwrap_or_default()
    }

    pub fn find(&self, mesh: u32, kind: u32) -> Option<&Stream> {
        self.streams
            .iter()
            .find(|s| s.mesh == mesh && s.kind == kind)
    }

    /// The bytes of a stream of rows of `N` numbers.
    fn raw<T: Number, const N: usize>(&self, stream: &Stream) -> Result<&'a [u8], String> {
        if stream.element != Some(T::ELEMENT) || stream.width as usize != N {
            return Err(format!(
                "Stream {} of the mesh packet holds {} numbers a row of the wrong type or count; \
                 it needs {N}",
                stream.kind, stream.width
            ));
        }
        // `check` has bounded both.
        let start = stream.offset as usize;
        Ok(&self.bytes[start..start + stream.rows as usize * N * T::ELEMENT.bytes()])
    }

    /// The rows of a stream, values for absent rows included.
    pub fn rows<T: Number, const N: usize>(
        &self,
        stream: &Stream,
    ) -> Result<impl ExactSizeIterator<Item = [T; N]> + use<'a, T, N>, String> {
        let size = T::ELEMENT.bytes();
        Ok(self
            .raw::<T, N>(stream)?
            .chunks_exact(N * size)
            .map(move |row| std::array::from_fn(|i| T::get(&row[i * size..][..size]))))
    }

    /// The rows of a stream, `None` where a row has no value.
    pub fn sparse_rows<T: Number, const N: usize>(
        &self,
        stream: &Stream,
    ) -> Result<impl ExactSizeIterator<Item = Option<[T; N]>> + use<'a, T, N>, String> {
        let start = stream.presence as usize;
        let presence = (start != 0).then(|| &self.bytes[start..start + stream.rows as usize]);
        Ok(self
            .rows::<T, N>(stream)?
            .enumerate()
            .map(move |(i, row)| presence.is_none_or(|p| p[i] != 0).then_some(row)))
    }
}

/// Whether a reply may say "keep" for a stream of this kind: the mesh's own
/// data, not what Operandi only tells the kit (selection, falloff, links).
/// `op_mesh_is_kept_kind` in operandi_mesh_packet.h is the same rule.
pub fn is_kept_kind(kind: u32) -> bool {
    matches!(
        kind,
        stream::POSITIONS..=stream::FACE_FLAGS
            | stream::MAP_UV..=stream::MAP_MORPH
            | stream::ROTATIONS..=stream::MEMBERS
            | stream::CREASE_EDGES
            | stream::CREASE_WEIGHTS
    )
}

/// The reply that leaves the main mesh of the packet `input` exactly as it
/// is: every stream of it marked keep, under the names it had. It is what a
/// compiled kit's function means when it returns without a result.
pub fn unchanged(input: &[u8]) -> Result<Vec<u8>, String> {
    let packet = Packet::read(input)?;
    let mut writer = Writer::new(packet.basis, 1);
    // In the input's order, so a name's index means the same in both.
    for text in &packet.strings {
        writer.string(text)?;
    }
    let own = |s: &&Stream| s.mesh == MAIN && is_kept_kind(s.kind);
    for stream in packet.streams.iter().filter(own) {
        writer.keep(Label::new(MAIN, stream.kind, stream.domain).named(stream.name));
    }
    Ok(writer.finish())
}

/// Numbers at fixed places in a header or a table row long enough for them.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn u32(&self, at: usize) -> u32 {
        u32::get(&self.0[at..at + 4])
    }
    fn u64(&self, at: usize) -> u64 {
        u64::get(&self.0[at..at + 8])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut w = Writer::new(42, 1);
        let name = w.string("Texture").unwrap();
        w.write(
            Label::new(MAIN, stream::POSITIONS, domain::POINT),
            [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
        );
        w.write_sparse(
            Label::new(MAIN, stream::MAP_WEIGHT, domain::POINT).named(name),
            [None, Some([0.5])],
        );
        w.keep(Label::new(MAIN, stream::FACE_KIND, domain::POLYGON));
        w.finish()
    }

    #[test]
    fn a_packet_reads_back_what_was_written() {
        let bytes = sample();
        let p = Packet::read(&bytes).unwrap();
        assert_eq!((p.basis, p.meshes), (42, 1));
        let positions = p.find(MAIN, stream::POSITIONS).unwrap();
        assert_eq!(
            p.rows::<f64, 3>(positions).unwrap().collect::<Vec<_>>(),
            [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
        );
        let weight = p.find(MAIN, stream::MAP_WEIGHT).unwrap();
        assert_eq!(p.name(weight), "Texture");
        assert_eq!(
            p.sparse_rows::<f64, 1>(weight).unwrap().collect::<Vec<_>>(),
            [None, Some([0.5])]
        );
        assert!(p.find(MAIN, stream::FACE_KIND).unwrap().keeps());
        assert!(p.rows::<u32, 1>(weight).is_err());
        assert!(p.rows::<f64, 2>(weight).is_err());
    }

    #[test]
    fn an_unchanged_reply_keeps_every_stream_of_the_mesh_under_its_name() {
        let mut w = Writer::new(7, 2);
        let name = w.string("Bend").unwrap();
        let label = |kind, domain| Label::new(MAIN, kind, domain);
        w.write(label(stream::POSITIONS, domain::POINT), [[0.0, 0.0, 0.0]]);
        w.write(
            label(stream::MAP_WEIGHT, domain::POINT).named(name),
            [[0.5]],
        );
        w.write(label(stream::SELECTED, domain::POINT), [[0u32]]);
        // A linked item's mesh is not the kit's to keep.
        w.write(
            Label::new(1, stream::POSITIONS, domain::POINT),
            [[1.0, 1.0, 1.0]],
        );
        let reply = unchanged(&w.finish()).unwrap();
        let p = Packet::read(&reply).unwrap();
        assert_eq!((p.basis, p.meshes), (7, 1));
        let kept: Vec<_> = p.streams.iter().filter(|s| s.keeps()).collect();
        assert_eq!(kept.len(), 2);
        assert_eq!(p.name(p.find(MAIN, stream::MAP_WEIGHT).unwrap()), "Bend");
        assert!(p.find(MAIN, stream::SELECTED).is_none());
    }

    #[test]
    fn every_damaged_packet_is_an_error_or_reads_safely() {
        let bytes = sample();
        for length in 0..bytes.len() {
            assert!(Packet::read(&bytes[..length]).is_err(), "cut at {length}");
        }
        for at in 0..bytes.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bytes = bytes.clone();
                bytes[at] = value;
                let Ok(p) = Packet::read(&bytes) else {
                    continue;
                };
                for s in &p.streams {
                    let _ = p.sparse_rows::<f64, 1>(s).map(Iterator::count);
                    let _ = p.sparse_rows::<f64, 3>(s).map(Iterator::count);
                    let _ = p.sparse_rows::<u32, 1>(s).map(Iterator::count);
                }
            }
        }
    }

    #[test]
    fn a_later_version_may_add_streams_and_longer_rows() {
        let mut bytes = sample();
        // An unknown stream with an unknown number type.
        let table = u64::get(&bytes[40..48]) as usize;
        bytes[table + 4..table + 8].copy_from_slice(&9999u32.to_le_bytes());
        bytes[table + 8..table + 12].copy_from_slice(&77u32.to_le_bytes());
        let p = Packet::read(&bytes).unwrap();
        assert!(p.find(MAIN, stream::POSITIONS).is_none());
        assert!(p.find(MAIN, stream::MAP_WEIGHT).is_some());
        assert_eq!(p.find(MAIN, 9999).unwrap().element, None);

        let mut newer = sample();
        newer[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert!(Packet::read(&newer).err().unwrap().contains("version 2"));
    }
}
