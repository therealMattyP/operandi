//! Compact storage for big meshes in scene files (native version 34;
//! vertex normal maps from version 93).
//!
//! A mesh's points, polygons, UV maps and vertex normal maps are written
//! as JSON arrays while
//! they are small, so small scenes stay readable. Once one of them has
//! `PACK_MIN` or more entries it is written as a packed object instead:
//!
//! ```text
//! {"packed": "points", "count": N, "blobs": {"xyz": "<base64>"}}
//! ```
//!
//! Each blob is base64 of little-endian numbers (u8, u32, f32 or f64), so values
//! come back bit for bit. A pretty-printed polygon took about 600 bytes;
//! packed it takes about 45. Readers accept both forms, so older files keep
//! opening. On reading, every blob's length must match the declared
//! `count` exactly and every string index must be in range; point indices
//! are checked afterwards by `Mesh::validate`, as for the array form.
//!
//! From native version 94 a scene file can keep the packed lists as raw
//! bytes outside its JSON (`commands/block_file.rs`). A packed object then
//! names them instead of holding them:
//!
//! ```text
//! {"packed": "points", "count": N, "blocks": {"xyz": [at, bytes, crc32]}}
//! ```
//!
//! No base64: a third smaller, nothing to convert on the way out and
//! nothing to convert or scan on the way in. Which form is written
//! depends on whether the writer has somewhere to put blocks
//! ([`with_block_sink`]); the reader takes either, list by list.
use crate::{CornerNormal, Face, NormalRow};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use glam::{DVec2, DVec3};
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::ops::{Deref, Range};
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

/// Arrays with at least this many entries are packed.
pub const PACK_MIN: usize = 1024;

/// True when an array of `len` entries is written packed.
pub fn packs(len: usize) -> bool {
    len >= PACK_MIN
}

/// True when `mesh` writes any packed array (so its scene needs version 34).
pub fn mesh_packs(mesh: &crate::Mesh) -> bool {
    packs(mesh.vertices.len())
        || packs(mesh.faces.len())
        || mesh.uv_maps.values().any(|m| packs(m.len()))
}

/// True when `mesh` writes a vertex normal map packed (so its scene needs
/// version 93: older builds read a normal map only as arrays).
pub fn mesh_packs_normals(mesh: &crate::Mesh) -> bool {
    attributes_pack_normals(&mesh.attributes)
}

/// `mesh_packs_normals` from a mesh's attributes alone, which a packed
/// mesh keeps as they are (`MeshSlot::read_attributes`).
pub fn attributes_pack_normals(attributes: &crate::MeshAttributes) -> bool {
    let maps = &attributes.corner_normals;
    maps.values().any(|m| packs(m.len()))
}

/// What a list's encoding fails with once the file's writer has stopped
/// taking blocks (`commands/block_file.rs` reads it as "called off").
pub const BLOCKS_STOPPED: &str = "the file's writer stopped";

/// A base64 blob, borrowed from the input where the reader allows it.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Blob<'a>(#[serde(borrow)] Cow<'a, str>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packed<'a> {
    packed: String,
    count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    strings: Vec<String>,
    #[serde(borrow, default, skip_serializing_if = "BTreeMap::is_empty")]
    blobs: BTreeMap<String, Blob<'a>>,
    /// Lists kept outside the JSON: where, how many bytes, their CRC-32.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    blocks: BTreeMap<String, [u64; 3]>,
}

/// Where a writer puts raw blocks while it encodes on this thread: each
/// goes down `send` in the order it will lie in the file, and `at` is
/// where the next one starts.
struct BlockSink {
    send: SyncSender<Vec<u8>>,
    at: u64,
}

/// A whole file's bytes, shared with the lists read out of it.
pub type FileBytes = Arc<dyn Deref<Target = [u8]> + Send + Sync>;

thread_local! {
    static SINK: RefCell<Option<BlockSink>> = const { RefCell::new(None) };
    static SOURCE: RefCell<Option<FileBytes>> = const { RefCell::new(None) };
}

/// Puts back what a thread-local held when `with_*` began, also when the
/// closure panics, so one save or load never leaks into the next.
struct Restore<T: 'static>(
    &'static std::thread::LocalKey<RefCell<Option<T>>>,
    Option<T>,
);
impl<T> Drop for Restore<T> {
    fn drop(&mut self) {
        self.0.with(|slot| *slot.borrow_mut() = self.1.take());
    }
}

/// Runs `encode` with packed lists written as raw blocks: each is sent
/// down `send` in file order instead of being put in the JSON as base64,
/// the first lying at byte `start` of the file. Returns where the last
/// one ends.
pub fn with_block_sink<R>(
    send: SyncSender<Vec<u8>>,
    start: u64,
    encode: impl FnOnce() -> R,
) -> (R, u64) {
    let before = SINK.with(|s| s.borrow_mut().replace(BlockSink { send, at: start }));
    let restore = Restore(&SINK, before);
    let result = encode();
    let end = SINK.with(|s| s.borrow().as_ref().map_or(start, |sink| sink.at));
    drop(restore);
    (result, end)
}

/// Runs `decode` with `file` as the bytes that packed lists' `blocks`
/// point into.
pub fn with_block_source<R>(file: FileBytes, decode: impl FnOnce() -> R) -> R {
    let before = SOURCE.with(|s| s.borrow_mut().replace(file));
    let _restore = Restore(&SOURCE, before);
    decode()
}

/// A packed list's bytes: decoded from base64, or a stretch of the file.
enum Bytes {
    Decoded(Vec<u8>),
    InFile(FileBytes, Range<usize>),
}
impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Bytes::Decoded(bytes) => bytes,
            Bytes::InFile(file, range) => &file[range.clone()],
        }
    }
}

impl<'a> Packed<'a> {
    fn new(kind: &str, count: usize) -> Self {
        Self {
            packed: kind.into(),
            count,
            strings: Vec::new(),
            blobs: BTreeMap::new(),
            blocks: BTreeMap::new(),
        }
    }
    /// Keeps `bytes` as the list `name`: as a raw block when this thread
    /// is writing a file that takes them, as base64 otherwise.
    fn put(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        let sent = SINK.with(|sink| {
            let mut sink = sink.borrow_mut();
            let Some(sink) = sink.as_mut() else {
                return Ok(Err(bytes));
            };
            let block = [sink.at, bytes.len() as u64, crc32fast::hash(&bytes).into()];
            sink.at += block[1];
            // Fails once the file's writer has stopped taking blocks: a
            // failed write, or a save called off.
            let sent = sink.send.send(bytes);
            sent.map(|()| Ok(block))
                .map_err(|_| BLOCKS_STOPPED.to_string())
        })?;
        match sent {
            Ok(block) => {
                self.blocks.insert(name.into(), block);
            }
            Err(bytes) => {
                let text = Blob(Cow::Owned(STANDARD.encode(bytes)));
                self.blobs.insert(name.into(), text);
            }
        }
        Ok(())
    }
    /// The list `name` kept outside the JSON: `bytes` bytes at `at` of
    /// the file being read, which must be the `expected` number and match
    /// their checksum.
    fn block(
        &self,
        name: &str,
        at: u64,
        bytes: u64,
        crc: u64,
        expected: usize,
    ) -> Result<Bytes, String> {
        let kind = &self.packed;
        if bytes != expected as u64 {
            return Err(format!(
                "packed {kind}: {name} holds the wrong number of values"
            ));
        }
        let file = SOURCE
            .with(|source| source.borrow().clone())
            .ok_or_else(|| {
                format!("packed {kind}: {name} is kept in a file, and none is being read")
            })?;
        let range = usize::try_from(at)
            .ok()
            .and_then(|at| Some(at..at.checked_add(expected)?))
            .filter(|range| range.end <= file.len())
            .ok_or_else(|| format!("packed {kind}: {name} lies outside the file"))?;
        if u64::from(crc32fast::hash(&file[range.clone()])) != crc {
            return Err(format!(
                "packed {kind}: {name} is damaged (its checksum doesn't match)"
            ));
        }
        Ok(Bytes::InFile(file, range))
    }
    /// True when the list `name` was written, in either form.
    fn has(&self, name: &str) -> bool {
        self.blobs.contains_key(name) || self.blocks.contains_key(name)
    }
    /// The list `name`, which must hold exactly `len` values of `width` bytes.
    fn bytes(&self, name: &str, len: usize, width: usize) -> Result<Bytes, String> {
        let expected = len
            .checked_mul(width)
            .ok_or_else(|| format!("packed {}: {name} too large", self.packed))?;
        if let Some(&[at, bytes, crc]) = self.blocks.get(name) {
            return self.block(name, at, bytes, crc, expected);
        }
        let blob = self
            .blobs
            .get(name)
            .ok_or_else(|| format!("packed {}: missing {name}", self.packed))?;
        // Refuse before decoding when the text can't be that size.
        if blob.0.len() / 4 * 3 < expected || blob.0.len() / 4 * 3 > expected + 2 {
            return Err(format!(
                "packed {}: {name} holds the wrong number of values",
                self.packed
            ));
        }
        let bytes = STANDARD
            .decode(blob.0.as_bytes())
            .map_err(|e| format!("packed {}: {name}: {e}", self.packed))?;
        if bytes.len() != expected {
            return Err(format!(
                "packed {}: {name} holds the wrong number of values",
                self.packed
            ));
        }
        Ok(Bytes::Decoded(bytes))
    }
    fn u32s(&self, name: &str, len: usize) -> Result<Vec<u32>, String> {
        Ok(self
            .bytes(name, len, 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect())
    }
    fn f64s(&self, name: &str, len: usize) -> Result<Vec<f64>, String> {
        Ok(self
            .bytes(name, len, 8)?
            .as_chunks::<8>()
            .0
            .iter()
            .map(|&c| f64::from_le_bytes(c))
            .collect())
    }
    fn expect(&self, kind: &str) -> Result<(), String> {
        if self.packed == kind {
            Ok(())
        } else {
            Err(format!("expected packed {kind}, found {}", self.packed))
        }
    }
}

fn le_u32(values: impl Iterator<Item = u32>, capacity: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(capacity * 4);
    values.for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
    out
}
fn le_f64(values: impl Iterator<Item = f64>, capacity: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(capacity * 8);
    values.for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
    out
}
fn count_u32(n: usize) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| "packed mesh array too large".to_string())
}
/// Sum of per-entry corner counts, refusing overflow.
fn total(counts: &[u32]) -> Result<usize, String> {
    counts.iter().try_fold(0usize, |sum, &c| {
        sum.checked_add(c as usize)
            .ok_or_else(|| "packed corner counts overflow".to_string())
    })
}

/// An array type that has a packed form.
trait Packable: Sized {
    type Item: for<'de> Deserialize<'de>;
    fn from_items(items: Vec<Self::Item>) -> Self;
    fn pack(&self) -> Result<Packed<'static>, String>;
    fn unpack(packed: Packed<'_>) -> Result<Self, String>;
}

impl Packable for Vec<DVec3> {
    type Item = DVec3;
    fn from_items(items: Vec<DVec3>) -> Self {
        items
    }
    fn pack(&self) -> Result<Packed<'static>, String> {
        let mut p = Packed::new("points", self.len());
        p.put(
            "xyz",
            le_f64(self.iter().flat_map(|v| v.to_array()), self.len() * 3),
        )?;
        Ok(p)
    }
    fn unpack(p: Packed<'_>) -> Result<Self, String> {
        p.expect("points")?;
        let xyz = p.f64s("xyz", p.count.checked_mul(3).ok_or("too many points")?)?;
        Ok(xyz
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&c| DVec3::from_array(c))
            .collect())
    }
}

const SMOOTH: u8 = 1;
const HAS_UV: u8 = 2;
const HAS_PART: u8 = 4;
const HAS_LABEL: u8 = 8;

impl Packable for Vec<Face> {
    type Item = Face;
    fn from_items(items: Vec<Face>) -> Self {
        items
    }
    fn pack(&self) -> Result<Packed<'static>, String> {
        let mut p = Packed::new("polygons", self.len());
        // Materials, parts and labels share one string table.
        let mut table: BTreeMap<String, u32> = BTreeMap::new();
        let mut strings = Vec::new();
        let mut intern = |s: &str| -> Result<u32, String> {
            if let Some(&i) = table.get(s) {
                return Ok(i);
            }
            let i = count_u32(strings.len())?;
            strings.push(s.to_string());
            table.insert(s.to_string(), i);
            Ok(i)
        };
        let mut corners = Vec::with_capacity(self.len());
        let mut flags = Vec::with_capacity(self.len());
        let mut material = Vec::with_capacity(self.len());
        let mut part = Vec::new();
        let mut label = Vec::new();
        let mut uv = Vec::new();
        let mut indices = 0;
        for f in self {
            corners.push(count_u32(f.vertices.len())?);
            indices += f.vertices.len();
            let mut flag = 0;
            if f.smooth {
                flag |= SMOOTH;
            }
            if let Some(u) = &f.uv {
                // Per-face UVs must match the corner count to pack; the
                // validator enforces the same.
                if u.len() != f.vertices.len() {
                    return Err("polygon UV count differs from its corners".into());
                }
                flag |= HAS_UV;
                uv.extend(u.iter().flat_map(|v| v.to_array()));
            }
            if let Some(s) = &f.part {
                flag |= HAS_PART;
                part.push(intern(s)?);
            }
            if let Some(s) = &f.material_label {
                flag |= HAS_LABEL;
                label.push(intern(s)?);
            }
            material.push(intern(&f.material)?);
            flags.push(flag);
        }
        p.put("corners", le_u32(corners.iter().copied(), corners.len()))?;
        p.put(
            "indices",
            le_u32(
                self.iter().flat_map(|f| f.vertices.iter().copied()),
                indices,
            ),
        )?;
        p.put("flags", flags)?;
        p.put("material", le_u32(material.iter().copied(), material.len()))?;
        p.put("part", le_u32(part.iter().copied(), part.len()))?;
        p.put("label", le_u32(label.iter().copied(), label.len()))?;
        p.put("uv", le_f64(uv.iter().copied(), uv.len()))?;
        p.strings = strings;
        Ok(p)
    }
    fn unpack(p: Packed<'_>) -> Result<Self, String> {
        p.expect("polygons")?;
        let n = p.count;
        let corners = p.u32s("corners", n)?;
        let flags = p.bytes("flags", n, 1)?;
        let material = p.u32s("material", n)?;
        let count = |bit: u8| flags.iter().filter(|&&f| f & bit != 0).count();
        let part = p.u32s("part", count(HAS_PART))?;
        let label = p.u32s("label", count(HAS_LABEL))?;
        let indices = p.u32s("indices", total(&corners)?)?;
        let uv_corners = total(
            &corners
                .iter()
                .zip(flags.iter())
                .map(|(&c, &f)| if f & HAS_UV != 0 { c } else { 0 })
                .collect::<Vec<_>>(),
        )?;
        let uv = p.f64s("uv", uv_corners.checked_mul(2).ok_or("too many UVs")?)?;
        let string = |i: u32| {
            p.strings
                .get(i as usize)
                .cloned()
                .ok_or_else(|| "packed polygons: string index out of range".to_string())
        };
        let (mut at, mut uv_at, mut part_at, mut label_at) = (0, 0, 0, 0);
        let mut faces = Vec::with_capacity(n);
        for i in 0..n {
            let c = corners[i] as usize;
            let flag = flags[i];
            if flag & !(SMOOTH | HAS_UV | HAS_PART | HAS_LABEL) != 0 {
                return Err("packed polygons: unknown flag".into());
            }
            let face_uv = (flag & HAS_UV != 0).then(|| {
                let u = uv[uv_at..uv_at + 2 * c]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&v| DVec2::from_array(v))
                    .collect();
                uv_at += 2 * c;
                u
            });
            let face_part = if flag & HAS_PART != 0 {
                part_at += 1;
                Some(string(part[part_at - 1])?)
            } else {
                None
            };
            let face_label = if flag & HAS_LABEL != 0 {
                label_at += 1;
                Some(string(label[label_at - 1])?)
            } else {
                None
            };
            faces.push(Face {
                vertices: indices[at..at + c].to_vec(),
                uv: face_uv,
                material: string(material[i])?.into(),
                smooth: flag & SMOOTH != 0,
                part: face_part.map(Into::into),
                material_label: face_label.map(Into::into),
            });
            at += c;
        }
        Ok(faces)
    }
}

/// One UV map: per polygon, per corner, a coordinate or none.
impl Packable for Vec<Vec<Option<DVec2>>> {
    type Item = Vec<Option<DVec2>>;
    fn from_items(items: Vec<Self::Item>) -> Self {
        items
    }
    fn pack(&self) -> Result<Packed<'static>, String> {
        let mut p = Packed::new("uv map", self.len());
        let mut corners = Vec::with_capacity(self.len());
        let mut present = Vec::new();
        let mut values = Vec::new();
        for face in self {
            corners.push(count_u32(face.len())?);
            for v in face {
                present.push(u8::from(v.is_some()));
                if let Some(v) = v {
                    values.extend([v.x, v.y]);
                }
            }
        }
        p.put("corners", le_u32(corners.iter().copied(), corners.len()))?;
        p.put("present", present)?;
        p.put("uv", le_f64(values.iter().copied(), values.len()))?;
        Ok(p)
    }
    fn unpack(p: Packed<'_>) -> Result<Self, String> {
        p.expect("uv map")?;
        let corners = p.u32s("corners", p.count)?;
        let present = p.bytes("present", total(&corners)?, 1)?;
        if present.iter().any(|&b| b > 1) {
            return Err("packed uv map: bad presence flag".into());
        }
        let set = present.iter().filter(|&&b| b == 1).count();
        let uv = p.f64s("uv", set.checked_mul(2).ok_or("too many UVs")?)?;
        let (mut at, mut uv_at) = (0, 0);
        let mut map = Vec::with_capacity(p.count);
        for &c in &corners {
            let face = present[at..at + c as usize]
                .iter()
                .map(|&b| {
                    (b == 1).then(|| {
                        uv_at += 2;
                        DVec2::new(uv[uv_at - 2], uv[uv_at - 1])
                    })
                })
                .collect();
            map.push(face);
            at += c as usize;
        }
        Ok(map)
    }
}

/// Reads either form: a JSON array or a packed object.
struct Either<T>(PhantomData<T>);
impl<'de, T: Packable> Visitor<'de> for Either<T> {
    type Value = T;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an array or a packed array object")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<T, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1 << 16));
        while let Some(item) = seq.next_element::<T::Item>()? {
            items.push(item);
        }
        Ok(T::from_items(items))
    }
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
        let packed = Packed::deserialize(de::value::MapAccessDeserializer::new(map))?;
        T::unpack(packed).map_err(de::Error::custom)
    }
}
fn read<'de, D: Deserializer<'de>, T: Packable>(d: D) -> Result<T, D::Error> {
    d.deserialize_any(Either::<T>(PhantomData))
}
fn write<S: Serializer, T: Packable + Serialize>(
    value: &T,
    len: usize,
    s: S,
) -> Result<S::Ok, S::Error> {
    if packs(len) {
        value
            .pack()
            .map_err(serde::ser::Error::custom)?
            .serialize(s)
    } else {
        value.serialize(s)
    }
}

/// `Mesh::vertices`.
pub mod points {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Vec<DVec3>, s: S) -> Result<S::Ok, S::Error> {
        write(v, v.len(), s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DVec3>, D::Error> {
        read(d)
    }
}
/// `Mesh::faces`.
pub mod polygons {
    use super::*;
    pub fn serialize<S: Serializer>(v: &crate::Shared<Vec<Face>>, s: S) -> Result<S::Ok, S::Error> {
        write(&**v, v.len(), s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<crate::Shared<Vec<Face>>, D::Error> {
        read::<_, Vec<Face>>(d).map(Into::into)
    }
}
/// `Mesh::uv_maps`: each map packed on its own.
pub mod uv_maps {
    use super::*;
    type Map = Vec<Vec<Option<DVec2>>>;
    struct Out<'a>(&'a Map);
    impl Serialize for Out<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            write(self.0, self.0.len(), s)
        }
    }
    struct In(Map);
    impl<'de> Deserialize<'de> for In {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            read(d).map(In)
        }
    }
    pub fn serialize<S: Serializer>(
        m: &crate::Shared<BTreeMap<String, Map>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_map(m.iter().map(|(k, v)| (k, Out(v))))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<crate::Shared<BTreeMap<String, Map>>, D::Error> {
        let m = BTreeMap::<String, In>::deserialize(d)?;
        Ok(m.into_iter().map(|(k, v)| (k, v.0)).collect())
    }
}

/// Saving a mesh from its lists (a packed mesh, `MeshRead`) without
/// building its open form: the same four fields, in the same order and
/// with the same bytes, as `Mesh`'s own `Serialize`. A scene of 2,000
/// packed parts took twice as long to save through a temporary open copy
/// of each (huge-scene scene b, 2026-12-22).
pub mod from_lists {
    use super::*;
    use crate::packed_mesh::{MeshRead, UvMapRef};
    use serde::ser::SerializeStruct;

    /// True when every array of `mesh` is written packed, which is all
    /// this writer does (a mesh with a short list is saved open).
    pub fn writes(mesh: &dyn MeshRead) -> bool {
        packs(mesh.point_count()) && packs(mesh.polygon_count())
    }

    struct Points<'a>(&'a dyn MeshRead);
    impl Serialize for Points<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let points = self.0.points();
            let mut p = Packed::new("points", points.len());
            p.put(
                "xyz",
                le_f64(points.iter().flat_map(|v| v.to_array()), points.len() * 3),
            )
            .map_err(serde::ser::Error::custom)?;
            p.serialize(s)
        }
    }

    struct Polygons<'a>(&'a dyn MeshRead);
    impl Polygons<'_> {
        /// As `Vec<Face>::pack`, list for list.
        fn pack(&self) -> Result<Packed<'static>, String> {
            let mesh = self.0;
            let n = mesh.polygon_count();
            let mut p = Packed::new("polygons", n);
            let mut table: BTreeMap<String, u32> = BTreeMap::new();
            let mut strings = Vec::new();
            let mut intern = |s: &str| -> Result<u32, String> {
                if let Some(&i) = table.get(s) {
                    return Ok(i);
                }
                let i = count_u32(strings.len())?;
                strings.push(s.to_string());
                table.insert(s.to_string(), i);
                Ok(i)
            };
            let mut corners = Vec::with_capacity(n);
            let mut flags = Vec::with_capacity(n);
            let mut material = Vec::with_capacity(n);
            let (mut part, mut label, mut uv) = (Vec::new(), Vec::new(), Vec::new());
            let mut indices = Vec::with_capacity(mesh.corner_count());
            for f in 0..n {
                let polygon = mesh.polygon(f);
                corners.push(count_u32(polygon.len())?);
                indices.extend_from_slice(polygon);
                let mut flag = 0;
                if mesh.smooth(f) {
                    flag |= SMOOTH;
                }
                if mesh.has_face_uv(f) {
                    flag |= HAS_UV;
                    for c in 0..polygon.len() {
                        let v = mesh
                            .face_uv(f, c)
                            .ok_or("polygon UV count differs from its corners")?;
                        uv.extend(v.to_array());
                    }
                }
                if let Some(s) = mesh.part(f) {
                    flag |= HAS_PART;
                    part.push(intern(s)?);
                }
                if let Some(s) = mesh.material_label(f) {
                    flag |= HAS_LABEL;
                    label.push(intern(s)?);
                }
                material.push(intern(mesh.material(f))?);
                flags.push(flag);
            }
            p.put("corners", le_u32(corners.iter().copied(), corners.len()))?;
            p.put("indices", le_u32(indices.iter().copied(), indices.len()))?;
            p.put("flags", flags)?;
            p.put("material", le_u32(material.iter().copied(), material.len()))?;
            p.put("part", le_u32(part.iter().copied(), part.len()))?;
            p.put("label", le_u32(label.iter().copied(), label.len()))?;
            p.put("uv", le_f64(uv.iter().copied(), uv.len()))?;
            p.strings = strings;
            Ok(p)
        }
    }
    impl Serialize for Polygons<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            self.pack().map_err(serde::ser::Error::custom)?.serialize(s)
        }
    }

    struct UvMap<'a>(&'a dyn MeshRead, UvMapRef<'a>);
    impl UvMap<'_> {
        /// As `Vec<Vec<Option<DVec2>>>::pack`.
        fn pack(&self) -> Result<Packed<'static>, String> {
            let n = self.0.polygon_count();
            let mut p = Packed::new("uv map", n);
            let mut corners = Vec::with_capacity(n);
            let mut present = Vec::with_capacity(self.0.corner_count());
            let mut values = Vec::new();
            for f in 0..n {
                let count = self.0.polygon(f).len();
                corners.push(count_u32(count)?);
                for c in 0..count {
                    let v = self.1.get(f, c);
                    present.push(u8::from(v.is_some()));
                    if let Some(v) = v {
                        values.extend([v.x, v.y]);
                    }
                }
            }
            p.put("corners", le_u32(corners.iter().copied(), corners.len()))?;
            p.put("present", present)?;
            p.put("uv", le_f64(values.iter().copied(), values.len()))?;
            Ok(p)
        }
    }
    impl Serialize for UvMap<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            self.pack().map_err(serde::ser::Error::custom)?.serialize(s)
        }
    }

    struct UvMaps<'a>(&'a dyn MeshRead);
    impl Serialize for UvMaps<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let mesh = self.0;
            let mut names = mesh.uv_map_names();
            // `Mesh::uv_maps` is a sorted map.
            names.sort_unstable();
            s.collect_map(
                names
                    .into_iter()
                    .filter_map(|name| Some((name, UvMap(mesh, mesh.uv_map(name)?)))),
            )
        }
    }

    /// Writes `mesh` as `Mesh` writes itself. Only when [`writes`] says so.
    pub fn serialize<S: Serializer>(mesh: &dyn MeshRead, s: S) -> Result<S::Ok, S::Error> {
        let mut out = s.serialize_struct("Mesh", 4)?;
        out.serialize_field("attributes", mesh.attributes())?;
        out.serialize_field("vertices", &Points(mesh))?;
        out.serialize_field("faces", &Polygons(mesh))?;
        out.serialize_field("uv_maps", &UvMaps(mesh))?;
        out.end()
    }
}

/// One vertex normal map: per polygon, per corner, a normal or none.
/// Normals are held at single precision (normal_rows.rs), so they are
/// packed at it: 12 bytes a corner where the array form took about 25
/// characters, which was 3.5 GB of a 47-million-triangle scene's 8.9 GB
/// file (2026-12-06).
impl Packable for Vec<NormalRow> {
    type Item = NormalRow;
    fn from_items(items: Vec<Self::Item>) -> Self {
        items
    }
    fn pack(&self) -> Result<Packed<'static>, String> {
        let mut p = Packed::new(NORMAL_MAP, self.len());
        let mut corners = Vec::with_capacity(self.len());
        let mut present = Vec::new();
        let mut values = Vec::new();
        for row in self {
            corners.push(count_u32(row.len())?);
            for normal in row.iter() {
                let normal = normal.get_f32();
                present.push(u8::from(normal.is_some()));
                if let Some(xyz) = normal {
                    values.extend(xyz.iter().flat_map(|v| v.to_le_bytes()));
                }
            }
        }
        // The usual map, every polygon a triangle (or every one a quad)
        // and every corner with a normal, is the normals alone: one
        // count for all rows and no presence flags.
        match corners.first() {
            Some(&every) if corners.iter().all(|&c| c == every) => {
                p.put(EVERY_ROW, every.to_le_bytes().to_vec())?;
            }
            _ => p.put("corners", le_u32(corners.iter().copied(), corners.len()))?,
        }
        if present.contains(&0) {
            p.put("present", present)?;
        }
        p.put("xyz", values)?;
        Ok(p)
    }
    fn unpack(p: Packed<'_>) -> Result<Self, String> {
        p.expect(NORMAL_MAP)?;
        // Sizes are checked against the blobs before anything of that
        // size is made: a file can claim any count.
        let (every, corners) = match p.has(EVERY_ROW) {
            // Never zero: rows of no corners would make `count` rows
            // out of no data at all.
            true => match p.u32s(EVERY_ROW, 1)?[0] {
                0 => return Err("packed normal map: rows of no corners".into()),
                every => (Some(every), Vec::new()),
            },
            false => (None, p.u32s("corners", p.count)?),
        };
        let all = match every {
            Some(every) => (every as usize)
                .checked_mul(p.count)
                .ok_or("packed corner counts overflow")?,
            None => total(&corners)?,
        };
        let present = match p.has("present") {
            true => Some(p.bytes("present", all, 1)?),
            false => None,
        };
        if present.iter().any(|flags| flags.iter().any(|&b| b > 1)) {
            return Err("packed normal map: bad presence flag".into());
        }
        let set = present
            .as_ref()
            .map_or(all, |p| p.iter().filter(|&&b| b == 1).count());
        // Read straight from the blob's bytes: a list of the numbers
        // first would be one more copy of the biggest map in memory.
        let xyz = p.bytes("xyz", set.checked_mul(3).ok_or("too many normals")?, 4)?;
        let number = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let mut xyz = xyz.as_chunks::<12>().0.iter().map(|c| {
            let (x, y, z) = (number(&c[..4]), number(&c[4..8]), number(&c[8..]));
            CornerNormal::new(DVec3::new(x.into(), y.into(), z.into()))
        });
        let mut at = 0;
        let mut map = Vec::with_capacity(p.count);
        let mut counts = corners.iter().copied();
        for _ in 0..p.count {
            let c = every.or_else(|| counts.next()).unwrap_or(0) as usize;
            let row = (at..at + c)
                .map(
                    |corner| match present.as_ref().is_none_or(|p| p[corner] == 1) {
                        true => xyz.next().unwrap_or(CornerNormal::NONE),
                        false => CornerNormal::NONE,
                    },
                )
                .collect();
            map.push(row);
            at += c;
        }
        Ok(map)
    }
}

/// The `packed` kind of a vertex normal map.
const NORMAL_MAP: &str = "normal map";
/// The blob that stands in for `corners` when every row has the same
/// number of corners: that one number.
const EVERY_ROW: &str = "every";

/// `MeshAttributes::corner_normals`: each map packed on its own.
pub mod normal_maps {
    use super::*;
    type Map = Vec<NormalRow>;
    struct Out<'a>(&'a Map);
    impl Serialize for Out<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            write(self.0, self.0.len(), s)
        }
    }
    struct In(Map);
    impl<'de> Deserialize<'de> for In {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            read(d).map(In)
        }
    }
    pub fn serialize<S: Serializer>(m: &BTreeMap<String, Map>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(m.iter().map(|(k, v)| (k, Out(v))))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Map>, D::Error> {
        let m = BTreeMap::<String, In>::deserialize(d)?;
        Ok(m.into_iter().map(|(k, v)| (k, v.0)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;

    fn mesh(n: usize) -> Mesh {
        let vertices = (0..n + 2)
            .map(|i| DVec3::new(i as f64 / 7., (i % 3) as f64, -0.1))
            .collect();
        let faces = (0..n)
            .map(|i| Face {
                vertices: vec![i as u32, i as u32 + 1, i as u32 + 2],
                uv: (i % 2 == 0).then(|| vec![DVec2::new(0.1, 0.2); 3]),
                material: format!("M{}", i % 3).into(),
                smooth: i % 5 == 0,
                part: (i % 4 == 0).then(|| "Part".into()),
                material_label: (i % 6 == 0).then(|| "Label \"quoted\"".into()),
            })
            .collect();
        let mut mesh = Mesh {
            vertices,
            faces,
            ..Default::default()
        };
        let map = (0..n)
            .map(|i| vec![Some(DVec2::new(i as f64, 0.5)), None, Some(DVec2::ZERO)])
            .collect();
        mesh.uv_maps.insert("Texture".into(), map);
        mesh.uv_maps.insert("Empty".into(), Vec::new());
        // A normal map with absent corners, a value single precision
        // can't hold exactly, and one polygon of more than four corners'
        // worth of normals kept apart from the inline rows.
        let normals = (0..n)
            .map(|i| {
                let lean = DVec3::new(0.1, i as f64 / 3., -1.);
                NormalRow::from(vec![Some(lean), None, Some(DVec3::Y)])
            })
            .collect();
        let a = &mut mesh.attributes;
        a.corner_normals.insert("normal".into(), normals);
        mesh
    }

    #[test]
    fn packed_and_array_forms_read_back_the_same_mesh() {
        for n in [3, PACK_MIN - 3, PACK_MIN - 2, PACK_MIN, PACK_MIN + 5] {
            let m = mesh(n);
            let text = serde_json::to_string(&m).unwrap();
            assert_eq!(text.contains("\"packed\""), packs(n + 2), "{n}");
            assert_eq!(serde_json::from_str::<Mesh>(&text).unwrap(), m, "{n}");
            // And through a JSON value (owned strings, no borrowing).
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(serde_json::from_value::<Mesh>(value).unwrap(), m, "{n}");
        }
    }

    #[test]
    fn bad_packed_data_is_refused() {
        let text = serde_json::to_string(&mesh(PACK_MIN)).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let faces = &mut value["faces"];
        // A string index past the table.
        let mut bad = faces.clone();
        bad["strings"] = serde_json::json!([]);
        assert!(serde_json::from_value::<Vec<Face>>(bad.clone()).is_err());
        let mut m = value.clone();
        m["faces"] = bad;
        assert!(serde_json::from_value::<Mesh>(m).is_err());
        // Wrong kind, unknown key, missing blob, bad base64.
        for (key, v) in [
            ("packed", serde_json::json!("points")),
            ("extra", serde_json::json!(1)),
        ] {
            let mut m = value.clone();
            m["faces"][key] = v;
            assert!(serde_json::from_value::<Mesh>(m).is_err(), "{key}");
        }
        let mut m = value.clone();
        m["faces"]["blobs"]
            .as_object_mut()
            .unwrap()
            .remove("indices");
        assert!(serde_json::from_value::<Mesh>(m).is_err());
        let mut m = value.clone();
        m["vertices"]["blobs"]["xyz"] = serde_json::json!("!!!!");
        assert!(serde_json::from_value::<Mesh>(m).is_err());
        // A normal map: wrong kind, a presence flag that is neither, and
        // fewer normals than the flags promise.
        let normals = &value["attributes"]["corner_normals"]["normal"];
        assert_eq!(normals["packed"], "normal map");
        let mut m = value.clone();
        m["attributes"]["corner_normals"]["normal"]["packed"] = "uv map".into();
        assert!(serde_json::from_value::<Mesh>(m).is_err());
        let flags = STANDARD.encode(vec![2u8; PACK_MIN * 3]);
        let mut m = value.clone();
        m["attributes"]["corner_normals"]["normal"]["blobs"]["present"] = flags.into();
        assert!(serde_json::from_value::<Mesh>(m).is_err());
        let mut m = value.clone();
        m["attributes"]["corner_normals"]["normal"]["blobs"]["xyz"] = "".into();
        assert!(serde_json::from_value::<Mesh>(m).is_err());
    }

    /// A packed normal map is well under the array form and reads back
    /// bit for bit: mixed rows with absent corners, and the usual map of
    /// triangles with every normal set, which packs as the normals alone.
    #[test]
    fn a_packed_normal_map_is_smaller_and_exact() {
        let read_back = |map: &Vec<NormalRow>| -> (usize, Vec<NormalRow>) {
            let packed = serde_json::to_string(&map.pack().unwrap()).unwrap();
            let back = read(&mut serde_json::Deserializer::from_str(&packed)).unwrap();
            (packed.len(), back)
        };
        let mut mixed = mesh(PACK_MIN).attributes.corner_normals["normal"].clone();
        mixed.push(NormalRow::from(vec![Some(DVec3::X); 6]));
        let (_, back) = read_back(&mixed);
        assert_eq!(back, mixed);
        assert!(back[0][1].is_none() && back[PACK_MIN].len() == 6);
        let lean = DVec3::new(0.577_350_26, -0.577_350_26, 0.577_350_26);
        let full: Vec<NormalRow> = (0..PACK_MIN)
            .map(|_| NormalRow::from(vec![Some(lean); 3]))
            .collect();
        let (packed, back) = read_back(&full);
        assert_eq!(back, full);
        let arrays = serde_json::to_string(&full).unwrap().len();
        assert!(packed * 2 < arrays, "{packed} against {arrays}");
        // An overflowing row count is refused, not allocated.
        let mut huge = full.pack().unwrap();
        huge.count = usize::MAX;
        assert!(Vec::<NormalRow>::unpack(huge).is_err());
        let mut empty = full.pack().unwrap();
        empty.count = usize::MAX;
        empty.put(EVERY_ROW, 0u32.to_le_bytes().to_vec()).unwrap();
        empty.put("xyz", Vec::new()).unwrap();
        assert!(Vec::<NormalRow>::unpack(empty).is_err());
    }
}
