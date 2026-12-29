//! A kit's packet put back onto the mesh it was made from.
//!
//! The reply is a whole mesh. A stream marked keep leaves the input's data
//! as it is, one with values replaces it, and a map or edge weight the
//! reply doesn't mention is gone. When points or polygons changed, kept
//! data and everything the packet has no stream for (selection sets, vertex
//! normals, labels ...) follow the elements they came from
//! (`mesh_carry/sourced.rs`). A reply that doesn't add up is refused whole.
use super::{REPLICA_MAPS, kind_of};
use crate::geometry::mesh_carry::sourced::{Lineage, carry_edges_and_flags, sourced};
use crate::meshop_types::SelElement;
use crate::topology::edge_key;
use crate::{CurveKind, Face, Mesh, MeshCrease, PolygonRepresentation, Result, Tag, TypedMap};
use glam::{DVec2, DVec3, DVec4};
use operandi_kit_api::mesh_packet::{
    MAIN, NONE, Packet, Stream, domain, face_flag, face_kind, flag, stream,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// A kit's mesh, ready to use. `Mesh::validate` hasn't run on it.
pub struct Applied {
    pub mesh: Mesh,
    /// Points and polygons are still the input's, in number and order.
    pub same_elements: bool,
    /// What the person should know about data that couldn't follow.
    pub notes: Vec<String>,
    /// What the kit selected on its mesh, if it says so. Only a tool reads
    /// it, so for anything else a wrong one does no harm.
    picked: Result<Option<Picked>>,
    /// The input point and polygon each one came from, when they changed.
    came_from: Option<Lineage>,
}

/// A selection on a mesh.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    Points(Vec<u32>),
    /// Each edge's lower point first.
    Edges(Vec<(u32, u32)>),
    Polygons(Vec<u32>),
}

impl Picked {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Points(picked) | Self::Polygons(picked) => picked.is_empty(),
            Self::Edges(picked) => picked.is_empty(),
        }
    }

    /// The elements as numbers on `mesh`: an edge's is its place in
    /// `mesh.edges()`.
    pub(crate) fn numbers(&self, mesh: &Mesh) -> (SelElement, Vec<u32>) {
        match self {
            Self::Points(picked) => (SelElement::Point, picked.clone()),
            Self::Polygons(picked) => (SelElement::Polygon, picked.clone()),
            Self::Edges(picked) => {
                let picked: HashSet<(u32, u32)> = picked.iter().copied().collect();
                let edges = (0..).zip(mesh.edges());
                let numbers = edges.filter(|(_, e)| picked.contains(e)).map(|(i, _)| i);
                (SelElement::Edge, numbers.collect())
            }
        }
    }
}

impl Applied {
    /// What is selected on the mesh: what the kit says, else what came from
    /// `before`, the selection on its input. `None` leaves it as it was.
    pub fn selection(&self, before: Option<&Picked>) -> Result<Option<Picked>> {
        if let Some(picked) = self.picked.clone()? {
            return Ok(Some(picked));
        }
        let (Some(lineage), Some(before)) = (&self.came_from, before) else {
            return Ok(None);
        };
        Ok(Some(match before {
            Picked::Points(old) => {
                Picked::Points(lineage.points_from(&old.iter().copied().collect()))
            }
            Picked::Polygons(old) => {
                let new = lineage.polygon_set(&old.iter().copied().collect());
                Picked::Polygons(new.into_iter().collect())
            }
            Picked::Edges(old) => {
                let old: HashSet<(u32, u32)> = old.iter().copied().collect();
                let new = self.mesh.edges().into_iter();
                Picked::Edges(
                    new.filter(|&edge| lineage.edge(edge).is_some_and(|e| old.contains(&e)))
                        .collect(),
                )
            }
        }))
    }
}

/// Only the selection of the reply `bytes`, for a kit that was asked for no
/// more. It is one of `input`, whatever else the reply says about its mesh.
pub fn picked(bytes: &[u8], input: &Mesh, basis: u64) -> Result<Option<Picked>> {
    Reply::read(bytes, input, basis)?.picked(input)
}

/// The mesh of the reply `bytes`. `input` is the mesh the kit got, and
/// `basis` the one its packet had.
pub fn apply(bytes: &[u8], input: &Mesh, basis: u64) -> Result<Applied> {
    let reply = Reply::read(bytes, input, basis)?;
    let points = reply.points()?;
    let loops = reply.loops(points.len())?;
    let same_loops = loops.is_none();
    let sources = reply.point_sources(points.len(), same_loops)?;
    let polygons = reply.polygon_sources(loops.as_ref().map_or(input.faces.len(), Vec::len))?;
    let same_elements = same_loops
        && points.len() == input.vertices.len()
        && (reply.keeps_order(&sources) && polygons.as_deref().is_none_or(in_order));
    if same_elements {
        let mesh = Mesh {
            vertices: points,
            faces: input.faces.clone(),
            uv_maps: input.uv_maps.clone(),
            attributes: input.attributes.clone(),
        };
        let mesh = reply.with_data(mesh, None)?;
        return Ok(Applied {
            picked: reply.picked(&mesh),
            mesh,
            same_elements,
            notes: Vec::new(),
            came_from: None,
        });
    }
    let loops = loops.unwrap_or_else(|| input.faces.iter().map(|f| f.vertices.clone()).collect());
    let lineage = Lineage::new(input, sources, polygons, &loops);
    if lineage.unrelated() && reply.keeps_a_map() {
        return Err(
            "The kit's mesh keeps maps of its input, but no point or polygon in it says which \
             input one it came from (source_points, source_polygons)"
                .into(),
        );
    }
    let new = Face {
        vertices: Vec::new(),
        uv: None,
        material: input
            .faces
            .first()
            .map_or(crate::material::DEFAULT_MATERIAL.into(), |f| f.material),
        smooth: true,
        part: None,
        material_label: None,
    };
    let mesh = sourced(input, points, loops, &lineage, &new);
    let notes = reply.lost_corners(&lineage, mesh.faces.len());
    let mesh = reply.with_data(mesh, Some(&lineage))?;
    Ok(Applied {
        picked: reply.picked(&mesh),
        mesh,
        same_elements,
        notes: notes.into_iter().collect(),
        came_from: Some(lineage),
    })
}

fn in_order(sources: &[Option<u32>]) -> bool {
    sources
        .iter()
        .enumerate()
        .all(|(i, &source)| source == Some(i as u32))
}

/// Which map a stream is: its kind, domain and name.
type MapKey<'a> = (u32, u32, &'a str);

struct Reply<'a> {
    packet: Packet<'a>,
    input: &'a Mesh,
}

impl<'a> Reply<'a> {
    fn read(bytes: &'a [u8], input: &'a Mesh, basis: u64) -> Result<Self> {
        let packet = Packet::read(bytes)?;
        if packet.meshes != 1 {
            return Err("A kit returns one mesh".into());
        }
        if packet.basis != basis && packet.streams.iter().any(Stream::keeps) {
            return Err(
                "The mesh changed after the kit read it; read it again before writing".into(),
            );
        }
        let mut seen = HashSet::new();
        for entry in &packet.streams {
            if !known(entry.kind) {
                return Err(format!(
                    "The kit's mesh has a stream ({}) this Operandi doesn't know",
                    entry.kind
                ));
            }
            if !seen.insert((entry.kind, entry.domain, entry.name)) {
                return Err(format!(
                    "The kit's mesh has {} twice",
                    describe(entry.kind, packet.name(entry))
                ));
            }
        }
        Ok(Self { packet, input })
    }

    fn given(&self, kind: u32) -> Option<&Stream> {
        self.packet.find(MAIN, kind).filter(|s| !s.keeps())
    }

    /// The selection the reply gives, which only a tool uses.
    fn picked(&self, mesh: &Mesh) -> Result<Option<Picked>> {
        let Some(entry) = self.given(stream::SELECTED) else {
            return Ok(None);
        };
        let inside = |index: u32, count: usize, what: &str| {
            if (index as usize) < count {
                Ok(index)
            } else {
                Err(format!(
                    "The kit selects {what} {index}, but its mesh has {count}"
                ))
            }
        };
        let points = mesh.vertices.len();
        let single = |count, what| -> Result<Vec<u32>> {
            let mut picked = self
                .packet
                .rows::<u32, 1>(entry)?
                .map(|[index]| inside(index, count, what))
                .collect::<Result<Vec<_>>>()?;
            picked.sort_unstable();
            picked.dedup();
            Ok(picked)
        };
        Ok(Some(match entry.domain {
            domain::POINT => Picked::Points(single(points, "point")?),
            domain::POLYGON => Picked::Polygons(single(mesh.faces.len(), "polygon")?),
            domain::EDGE => {
                let there: HashSet<(u32, u32)> = mesh.edges().into_iter().collect();
                let mut picked = Vec::new();
                for [a, b] in self.packet.rows::<u32, 2>(entry)? {
                    let edge = edge_key(a, b);
                    if !there.contains(&edge) {
                        return Err(format!(
                            "The kit selects the edge between points {a} and {b}, which its mesh \
                             doesn't have"
                        ));
                    }
                    picked.push(edge);
                }
                picked.sort_unstable();
                picked.dedup();
                Picked::Edges(picked)
            }
            _ => return Err("The kit's selection isn't of points, edges or polygons".into()),
        }))
    }

    fn mentioned(&self, kind: u32) -> bool {
        self.packet.find(MAIN, kind).is_some()
    }

    /// One row per element, every number of it finite.
    fn rows<const N: usize>(&self, entry: &Stream, count: usize) -> Result<Vec<Option<[f64; N]>>> {
        let what = || describe(entry.kind, self.packet.name(entry));
        if entry.rows != count as u64 {
            return Err(format!(
                "The kit's mesh has {} rows for {}; it needs {count}",
                entry.rows,
                what()
            ));
        }
        self.packet
            .sparse_rows::<f64, N>(entry)?
            .enumerate()
            .map(|(row, value)| {
                if value.iter().flatten().all(|x| x.is_finite()) {
                    Ok(value)
                } else {
                    Err(format!(
                        "Row {row} of {} in the kit's mesh isn't a finite number",
                        what()
                    ))
                }
            })
            .collect()
    }

    fn points(&self) -> Result<Vec<DVec3>> {
        let entry = self
            .packet
            .find(MAIN, stream::POSITIONS)
            .ok_or("The kit's mesh has no point positions")?;
        if entry.keeps() {
            return Ok(self.input.vertices.clone());
        }
        self.rows::<3>(entry, entry.rows as usize)?
            .into_iter()
            .map(|p| {
                p.map(DVec3::from_array)
                    .ok_or_else(|| "Every point in the kit's mesh needs a position".into())
            })
            .collect()
    }

    /// The polygons, or `None` when they are the input's.
    fn loops(&self, points: usize) -> Result<Option<Vec<Vec<u32>>>> {
        let find = |kind| {
            self.packet
                .find(MAIN, kind)
                .ok_or("The kit's mesh has no polygon lists")
        };
        let (offsets, corners) = (find(stream::FACE_OFFSETS)?, find(stream::CORNER_POINTS)?);
        if offsets.keeps() != corners.keeps() {
            return Err("The kit's mesh keeps only half of its polygon lists".into());
        }
        if offsets.keeps() {
            if let Some(p) = highest(self.input).filter(|&p| p as usize >= points) {
                return Err(format!(
                    "The kit's mesh keeps its polygons, but they use point {p} and it has only \
                     {points} points"
                ));
            }
            return Ok(None);
        }
        let corners: Vec<u32> = self.packet.rows::<u32, 1>(corners)?.map(|[p]| p).collect();
        if let Some(p) = corners.iter().find(|&&p| p as usize >= points) {
            return Err(format!(
                "A polygon in the kit's mesh names point {p}, but it has only {points} points"
            ));
        }
        let mut offsets = self.packet.rows::<u32, 1>(offsets)?;
        let bad = "The polygon offsets of the kit's mesh don't match its corners";
        if offsets.next() != Some([0]) {
            return Err(bad.into());
        }
        let mut start = 0;
        let mut loops = Vec::with_capacity(offsets.len());
        for [end] in offsets {
            let end = end as usize;
            loops.push(corners.get(start..end).ok_or(bad)?.to_vec());
            start = end;
        }
        if start != corners.len() {
            return Err(bad.into());
        }
        let same = loops.len() == self.input.faces.len()
            && loops
                .iter()
                .zip(&self.input.faces)
                .all(|(corners, face)| *corners == face.vertices);
        Ok((!same).then_some(loops))
    }

    fn point_sources(&self, points: usize, same_loops: bool) -> Result<Vec<Option<u32>>> {
        let old = self.input.vertices.len();
        match self.packet.find(MAIN, stream::SOURCE_POINTS) {
            Some(entry) if !entry.keeps() => self.sources(entry, points, old, "point"),
            // Polygons kept as they were go round the same points.
            None if !same_loops => Ok(vec![None; points]),
            _ => numbered(points, old, "points", "source_points"),
        }
    }

    /// `None` leaves it to the polygons' own points.
    fn polygon_sources(&self, polygons: usize) -> Result<Option<Vec<Option<u32>>>> {
        let old = self.input.faces.len();
        self.packet
            .find(MAIN, stream::SOURCE_POLYGONS)
            .map(|entry| {
                if entry.keeps() {
                    numbered(polygons, old, "polygons", "source_polygons")
                } else {
                    self.sources(entry, polygons, old, "polygon")
                }
            })
            .transpose()
    }

    fn sources(
        &self,
        entry: &Stream,
        count: usize,
        old: usize,
        what: &str,
    ) -> Result<Vec<Option<u32>>> {
        if entry.rows != count as u64 {
            return Err(format!(
                "The kit's mesh gives {} source {what}s for {count} {what}s",
                entry.rows
            ));
        }
        self.packet
            .rows::<u32, 1>(entry)?
            .map(|[source]| match source {
                NONE => Ok(None),
                source if (source as usize) < old => Ok(Some(source)),
                source => Err(format!(
                    "The kit's mesh names source {what} {source}, but its input has {old}"
                )),
            })
            .collect()
    }

    fn keeps_order(&self, sources: &[Option<u32>]) -> bool {
        in_order(sources)
    }

    fn keeps_a_map(&self) -> bool {
        self.packet
            .streams
            .iter()
            .any(|s| s.keeps() && (is_map(s.kind) || matches!(s.kind, stream::CREASE_EDGES)))
    }

    /// Said when polygons lost values of a kept corner map because nothing
    /// says where they came from. New polygons on their own are no loss.
    fn lost_corners(&self, lineage: &Lineage, polygons: usize) -> Option<String> {
        let kept = self
            .packet
            .streams
            .iter()
            .any(|s| s.keeps() && s.domain == domain::CORNER && is_map(s.kind));
        if !kept {
            return None;
        }
        let old = self.input.faces.len();
        let found: HashSet<usize> = (0..polygons).filter_map(|f| lineage.polygon(f)).collect();
        let new = (0..polygons)
            .filter(|&f| lineage.polygon(f).is_none())
            .count();
        (found.len() < old && new > 0).then(|| {
            format!(
                "{new} polygons have no values in the UV and corner maps the kit left alone: \
                 it didn't say which polygons they came from"
            )
        })
    }

    /// `mesh` with everything the reply says about tags, maps and edges.
    fn with_data(&self, mut mesh: Mesh, lineage: Option<&Lineage>) -> Result<Mesh> {
        self.tags(&mut mesh)?;
        self.kinds(&mut mesh, lineage)?;
        if let Some(lineage) = lineage {
            carry_edges_and_flags(self.input, lineage, &mut mesh);
        }
        self.check_kept_maps()?;
        self.drop_maps(&mut mesh);
        self.replace_maps(&mut mesh)?;
        self.creases(&mut mesh)?;
        Ok(mesh)
    }

    fn tags(&self, mesh: &mut Mesh) -> Result<()> {
        let count = mesh.faces.len();
        if let Some(entry) = self.given(stream::FACE_MATERIAL) {
            let tags = self.names(entry, count)?;
            for (f, tag) in tags.into_iter().enumerate() {
                if let Some(tag) = tag
                    && mesh.faces[f].material != tag
                {
                    let face = &mut mesh.faces[f];
                    face.material = tag;
                    // The label belonged to the old material.
                    face.material_label = None;
                }
            }
        }
        if let Some(entry) = self.given(stream::FACE_PART) {
            let parts = self.names(entry, count)?;
            for (f, part) in parts.into_iter().enumerate() {
                if mesh.faces[f].part != part {
                    mesh.faces[f].part = part;
                }
            }
        }
        Ok(())
    }

    /// One name per polygon; an empty one counts as none.
    fn names(&self, entry: &Stream, count: usize) -> Result<Vec<Option<Tag>>> {
        if entry.rows != count as u64 {
            return Err(self.wrong_count(entry, count));
        }
        let mut last: Option<(u32, Option<Tag>)> = None;
        self.packet
            .rows::<u32, 1>(entry)?
            .map(|[index]| {
                if let Some((same, tag)) = last
                    && same == index
                {
                    return Ok(tag);
                }
                let tag = match index {
                    NONE => None,
                    index => Some(
                        self.packet
                            .string(index)
                            .ok_or("The kit's mesh names a tag that isn't in it")?,
                    )
                    .filter(|name| !name.trim().is_empty())
                    .map(Tag::from),
                };
                last = Some((index, tag));
                Ok(tag)
            })
            .collect()
    }

    fn wrong_count(&self, entry: &Stream, count: usize) -> String {
        format!(
            "The kit's mesh has {} rows for {}; it needs {count}, one per polygon",
            entry.rows,
            describe(entry.kind, self.packet.name(entry))
        )
    }

    fn bytes(&self, kind: u32, count: usize) -> Result<Option<Vec<u8>>> {
        self.given(kind)
            .map(|entry| {
                if entry.rows != count as u64 {
                    return Err(self.wrong_count(entry, count));
                }
                Ok(self.packet.rows::<u8, 1>(entry)?.map(|[b]| b).collect())
            })
            .transpose()
    }

    /// Polygon kinds and switches.
    fn kinds(&self, mesh: &mut Mesh, lineage: Option<&Lineage>) -> Result<()> {
        let count = mesh.faces.len();
        let codes = self.bytes(stream::FACE_KIND, count)?;
        let flags = self.bytes(stream::FACE_FLAGS, count)?;
        if codes.is_none() && flags.is_none() && lineage.is_none() {
            return Ok(());
        }
        let mut kinds = mesh.attributes.representations.clone();
        if let Some(lineage) = lineage {
            // New polygons on an all-subdivision mesh are subdivision ones
            // too, as when a script writes a mesh.
            let new = crate::script_mesh::shared_subdivision(self.input).unwrap_or_default();
            if new != PolygonRepresentation::Face {
                kinds.resize(count, new);
                for (f, kind) in kinds.iter_mut().enumerate() {
                    if lineage.polygon(f).is_none() {
                        *kind = new;
                    }
                }
            }
        }
        if codes.is_some() || flags.is_some() {
            kinds.resize(count, PolygonRepresentation::Face);
        }
        for (f, &code) in codes.iter().flatten().enumerate() {
            // The same kind keeps its curve's end controls.
            if code != face_kind::UNSAID && super::kind_code(kinds[f]) != code {
                kinds[f] = kind_of(code).ok_or_else(|| {
                    format!("Polygon {f} of the kit's mesh has unknown kind {code}")
                })?;
            }
        }
        for (f, &flags) in flags.iter().flatten().enumerate() {
            if flags == face_kind::UNSAID {
                continue;
            }
            let smooth = flags & face_flag::SMOOTH != 0;
            if mesh.faces[f].smooth != smooth {
                mesh.faces[f].smooth = smooth;
            }
            if let PolygonRepresentation::Polyline {
                curve:
                    CurveKind::Curve {
                        start_control,
                        end_control,
                    },
                ..
            } = &mut kinds[f]
                && flags & face_flag::SAME_ENDS == 0
            {
                *start_control = flags & face_flag::START_CONTROL != 0;
                *end_control = flags & face_flag::END_CONTROL != 0;
            }
        }
        if kinds.iter().all(|k| *k == PolygonRepresentation::Face) {
            kinds.clear();
        }
        if mesh.attributes.representations != kinds {
            mesh.attributes.representations = kinds;
        }
        Ok(())
    }

    fn maps(&self) -> impl Iterator<Item = (MapKey<'a>, &Stream)> {
        self.packet
            .streams
            .iter()
            .filter(|s| is_map(s.kind))
            .map(|s| ((s.kind, s.domain, self.packet.name(s)), s))
    }

    /// A kept map has to be one the input has.
    fn check_kept_maps(&self) -> Result<()> {
        let a = &self.input.attributes;
        for ((kind, domain, name), entry) in self.maps() {
            let there = match (kind, domain) {
                (stream::MAP_UV, domain::CORNER) => self.input.uv_maps.contains_key(name),
                (stream::MAP_WEIGHT, domain::POINT) => a.point_weights.contains_key(name),
                (stream::MAP_WEIGHT, domain::CORNER) => a.corner_weights.contains_key(name),
                (stream::MAP_COLOR, domain::POINT) => a.point_colors.contains_key(name),
                (stream::MAP_COLOR, domain::CORNER) => a.corner_colors.contains_key(name),
                (stream::MAP_MORPH, domain::POINT) => a.relative_morphs.contains_key(name),
                _ => REPLICA_MAPS
                    .iter()
                    .any(|r| r.stream == kind && r.of(&a.typed_maps).is_some()),
            };
            if entry.keeps() && !there {
                return Err(format!(
                    "The kit's mesh keeps {}, but its input has none",
                    describe(kind, name)
                ));
            }
        }
        Ok(())
    }

    /// Takes away the maps the reply doesn't mention, and what belongs to
    /// the old values of the ones it replaces.
    fn drop_maps(&self, mesh: &mut Mesh) {
        let mentioned: BTreeSet<MapKey> = self.maps().map(|(key, _)| key).collect();
        let replaced: BTreeSet<MapKey> = self
            .maps()
            .filter(|(_, entry)| !entry.keeps())
            .map(|(key, _)| key)
            .collect();
        let gone = |kind, domain, name: &str| !mentioned.contains(&(kind, domain, name));
        let uv_gone = |name: &str| {
            self.input.uv_maps.contains_key(name)
                && gone(stream::MAP_UV, domain::CORNER, name)
                && gone(stream::MAP_UV, domain::POINT, name)
        };
        let uv_new = |name: &str| {
            uv_gone(name)
                || replaced.contains(&(stream::MAP_UV, domain::CORNER, name))
                || replaced.contains(&(stream::MAP_UV, domain::POINT, name))
        };
        // Written to only when something goes: a mesh whose maps all stay
        // keeps sharing them with the input.
        if mesh.uv_maps.keys().any(|name| uv_gone(name)) {
            mesh.uv_maps.retain(|name, _| !uv_gone(name));
        }
        let a = &mesh.attributes;
        let changes = a
            .uv_records
            .keys()
            .chain(a.point_uvs.keys())
            .any(|n| uv_new(n))
            || a.current_uv_map.as_deref().is_some_and(uv_gone)
            || a.point_weights
                .keys()
                .any(|n| gone(stream::MAP_WEIGHT, domain::POINT, n))
            || a.corner_weights
                .keys()
                .any(|n| gone(stream::MAP_WEIGHT, domain::CORNER, n))
            || a.point_colors
                .keys()
                .any(|n| gone(stream::MAP_COLOR, domain::POINT, n))
            || a.corner_colors
                .keys()
                .any(|n| gone(stream::MAP_COLOR, domain::CORNER, n))
            || a.relative_morphs
                .keys()
                .any(|n| gone(stream::MAP_MORPH, domain::POINT, n))
            || REPLICA_MAPS
                .iter()
                .any(|r| r.of(&a.typed_maps).is_some() && !self.mentioned(r.stream));
        if !changes {
            return;
        }
        let a = &mut *mesh.attributes;
        a.uv_records.retain(|n, _| !uv_new(n));
        a.point_uvs.retain(|n, _| !uv_new(n));
        a.current_uv_map.take_if(|n| uv_gone(n));
        a.point_weights
            .retain(|n, _| !gone(stream::MAP_WEIGHT, domain::POINT, n));
        a.corner_weights
            .retain(|n, _| !gone(stream::MAP_WEIGHT, domain::CORNER, n));
        a.point_colors
            .retain(|n, _| !gone(stream::MAP_COLOR, domain::POINT, n));
        a.corner_colors
            .retain(|n, _| !gone(stream::MAP_COLOR, domain::CORNER, n));
        a.rgba_colors
            .retain(|n| a.point_colors.contains_key(n) || a.corner_colors.contains_key(n));
        a.relative_morphs
            .retain(|n, _| !gone(stream::MAP_MORPH, domain::POINT, n));
        a.absolute_morphs
            .retain(|n| a.relative_morphs.contains_key(n));
        for replica in &REPLICA_MAPS {
            if replica.of(&a.typed_maps).is_some() && !self.mentioned(replica.stream) {
                a.typed_maps.remove(replica.map);
            }
        }
    }

    fn replace_maps(&self, mesh: &mut Mesh) -> Result<()> {
        for ((kind, domain, name), entry) in self.maps() {
            if entry.keeps() {
                continue;
            }
            if name.is_empty() && !is_replica(kind) {
                return Err("A map in the kit's mesh has no name".into());
            }
            match (kind, domain) {
                (stream::MAP_UV, _) => self.uv_map(mesh, name, entry)?,
                (stream::MAP_WEIGHT, domain::POINT) => {
                    let map = self.point_rows(entry, mesh, |[w]| w)?;
                    mesh.attributes.point_weights.insert(name.into(), map);
                }
                (stream::MAP_WEIGHT, domain::CORNER) => {
                    let rows = self.corner_rows(entry, mesh, |[w]| w)?;
                    mesh.attributes.corner_weights.insert(name.into(), rows);
                }
                (stream::MAP_COLOR, _) => self.color_map(mesh, name, entry)?,
                (stream::MAP_MORPH, domain::POINT) => {
                    let map = self.point_rows(entry, mesh, DVec3::from_array)?;
                    let a = &mut *mesh.attributes;
                    a.relative_morphs.insert(name.into(), map);
                    set(&mut a.absolute_morphs, name, entry, flag::ABSOLUTE);
                }
                (_, domain::POINT) => self.replica_map(mesh, kind, entry)?,
                _ => {
                    return Err(format!(
                        "{} in the kit's mesh needs one value per point",
                        describe(kind, name)
                    ));
                }
            }
        }
        Ok(())
    }

    fn uv_map(&self, mesh: &mut Mesh, name: &str, entry: &Stream) -> Result<()> {
        let rows = match entry.domain {
            domain::CORNER => self.corner_rows(entry, mesh, DVec2::from_array)?,
            // One value per point is the same map with no seams.
            domain::POINT => {
                let points = self.rows::<2>(entry, mesh.vertices.len())?;
                mesh.faces
                    .iter()
                    .map(|f| {
                        f.vertices
                            .iter()
                            .map(|&p| points[p as usize].map(DVec2::from_array))
                            .collect()
                    })
                    .collect()
            }
            _ => {
                return Err(format!(
                    "UV map “{name}” in the kit's mesh needs one value per corner or per point"
                ));
            }
        };
        mesh.uv_maps.insert(name.into(), rows);
        Ok(())
    }

    /// Colours are RGB or RGBA. An RGB map's alpha is always 1.
    fn color_map(&self, mesh: &mut Mesh, name: &str, entry: &Stream) -> Result<()> {
        let rgba = entry.flags & flag::RGBA != 0;
        let four = |[r, g, b, a]: [f64; 4]| DVec4::new(r, g, b, if rgba { a } else { 1.0 });
        let three = |[r, g, b]: [f64; 3]| DVec4::new(r, g, b, 1.0);
        let wide = entry.width != 3;
        match entry.domain {
            domain::POINT => {
                let map = if wide {
                    self.point_rows(entry, mesh, four)?
                } else {
                    self.point_rows(entry, mesh, three)?
                };
                mesh.attributes.point_colors.insert(name.into(), map);
            }
            domain::CORNER => {
                let rows = if wide {
                    self.corner_rows(entry, mesh, four)?
                } else {
                    self.corner_rows(entry, mesh, three)?
                };
                mesh.attributes.corner_colors.insert(name.into(), rows);
            }
            _ => {
                return Err(format!(
                    "Colour map “{name}” in the kit's mesh needs one value per point or per corner"
                ));
            }
        }
        set(&mut mesh.attributes.rgba_colors, name, entry, flag::RGBA);
        Ok(())
    }

    fn replica_map(&self, mesh: &mut Mesh, kind: u32, entry: &Stream) -> Result<()> {
        let replica = REPLICA_MAPS
            .iter()
            .find(|r| r.stream == kind)
            .ok_or("The kit's mesh has a map of an unknown kind")?;
        let points = if replica.dimension == 1 {
            self.point_rows(entry, mesh, |[v]| vec![v])?
        } else {
            self.point_rows(entry, mesh, |v: [f64; 3]| v.to_vec())?
        };
        if kind == stream::MEMBERS
            && let Some((p, v)) = points
                .iter()
                .find(|(_, v)| v[0] < 0.0 || v[0].fract() != 0.0)
        {
            return Err(format!(
                "Member of point {p} in the kit's mesh is {}, not a whole number from 0 up",
                v[0]
            ));
        }
        let maps = &mut mesh.attributes.typed_maps;
        if points.is_empty() {
            maps.remove(replica.map);
            return Ok(());
        }
        maps.insert(
            replica.map.into(),
            TypedMap {
                kind: replica.kind.into(),
                dimension: replica.dimension,
                zero_default: false,
                points,
                corners: Vec::new(),
            },
        );
        Ok(())
    }

    fn point_rows<T, const N: usize>(
        &self,
        entry: &Stream,
        mesh: &Mesh,
        value: impl Fn([f64; N]) -> T,
    ) -> Result<BTreeMap<u32, T>> {
        Ok(self
            .rows::<N>(entry, mesh.vertices.len())?
            .into_iter()
            .enumerate()
            .filter_map(|(p, row)| Some((p as u32, value(row?))))
            .collect())
    }

    fn corner_rows<T, const N: usize>(
        &self,
        entry: &Stream,
        mesh: &Mesh,
        value: impl Fn([f64; N]) -> T,
    ) -> Result<Vec<Vec<Option<T>>>> {
        let corners = mesh.faces.iter().map(|f| f.vertices.len()).sum();
        let mut rows = self.rows::<N>(entry, corners)?.into_iter();
        Ok(mesh
            .faces
            .iter()
            .map(|f| {
                rows.by_ref()
                    .take(f.vertices.len())
                    .map(|row| row.map(&value))
                    .collect()
            })
            .collect())
    }

    fn creases(&self, mesh: &mut Mesh) -> Result<()> {
        let edges = self.packet.find(MAIN, stream::CREASE_EDGES);
        let weights = self.packet.find(MAIN, stream::CREASE_WEIGHTS);
        let (Some(edges), Some(weights)) = (edges, weights) else {
            if edges.is_some() || weights.is_some() {
                return Err("The kit's mesh has edge weights without edges, or edges alone".into());
            }
            if !mesh.attributes.creases.is_empty() {
                mesh.attributes.creases.clear();
            }
            return Ok(());
        };
        if edges.keeps() && weights.keeps() {
            return Ok(());
        }
        let weights = self.rows::<1>(weights, edges.rows as usize)?;
        let there: HashSet<(u32, u32)> = mesh.edges().into_iter().collect();
        let mut seen = HashSet::new();
        let mut creases = Vec::with_capacity(weights.len());
        for ([a, b], weight) in self.packet.rows::<u32, 2>(edges)?.zip(weights) {
            let edge = edge_key(a, b);
            let weight = weight.ok_or("Every edge weight in the kit's mesh needs a value")?[0];
            if !there.contains(&edge) {
                return Err(format!(
                    "The kit's mesh has a weight for the edge between points {a} and {b}, \
                     but no polygon has that edge"
                ));
            }
            if !seen.insert(edge) {
                return Err(format!(
                    "The kit's mesh has two weights for the edge between points {a} and {b}"
                ));
            }
            creases.push(MeshCrease {
                a: edge.0,
                b: edge.1,
                weight,
            });
        }
        mesh.attributes.creases = creases;
        Ok(())
    }
}

/// The numbering of the input, then new elements.
fn numbered(count: usize, old: usize, what: &str, attribute: &str) -> Result<Vec<Option<u32>>> {
    if count < old {
        return Err(format!(
            "The kit's mesh has {count} {what} and its input {old}: say which input one each \
             came from ({attribute}), or return a new operandi.Mesh"
        ));
    }
    Ok((0..count).map(|i| (i < old).then_some(i as u32)).collect())
}

fn highest(mesh: &Mesh) -> Option<u32> {
    mesh.faces.iter().flat_map(|f| &f.vertices).max().copied()
}

/// Puts `name` in a set of names, or takes it out, by a stream's flag.
fn set(names: &mut BTreeSet<String>, name: &str, entry: &Stream, flag: u32) {
    if entry.flags & flag != 0 {
        names.insert(name.to_owned());
    } else {
        names.remove(name);
    }
}

fn is_replica(kind: u32) -> bool {
    REPLICA_MAPS.iter().any(|r| r.stream == kind)
}

fn is_map(kind: u32) -> bool {
    matches!(
        kind,
        stream::MAP_UV | stream::MAP_WEIGHT | stream::MAP_COLOR | stream::MAP_MORPH
    ) || is_replica(kind)
}

fn known(kind: u32) -> bool {
    is_map(kind)
        || matches!(
            kind,
            stream::STRING_ENDS
                | stream::STRING_BYTES
                | stream::POSITIONS
                | stream::FACE_OFFSETS
                | stream::CORNER_POINTS
                | stream::FACE_MATERIAL
                | stream::FACE_PART
                | stream::FACE_KIND
                | stream::FACE_FLAGS
                | stream::CREASE_EDGES
                | stream::CREASE_WEIGHTS
                | stream::SELECTED
                | stream::FALLOFF
                | stream::MIRROR_POINTS
                | stream::SOURCE_POINTS
                | stream::SOURCE_POLYGONS
                | stream::ITEM_ID
                | stream::ITEM_WORLD
        )
}

/// A stream in words, for a message.
fn describe(kind: u32, name: &str) -> String {
    let word = match kind {
        stream::POSITIONS => "the points",
        stream::FACE_OFFSETS | stream::CORNER_POINTS => "the polygons",
        stream::FACE_MATERIAL => "the materials",
        stream::FACE_PART => "the parts",
        stream::FACE_KIND => "the polygon kinds",
        stream::FACE_FLAGS => "the smooth switches",
        stream::CREASE_EDGES | stream::CREASE_WEIGHTS => "the edge weights",
        stream::ROTATIONS => "the replica rotations",
        stream::SCALES => "the replica scales",
        stream::MEMBERS => "the replica members",
        stream::MAP_UV => return format!("UV map “{name}”"),
        stream::MAP_WEIGHT => return format!("weight map “{name}”"),
        stream::MAP_COLOR => return format!("colour map “{name}”"),
        stream::MAP_MORPH => return format!("morph map “{name}”"),
        _ => return format!("stream {kind}"),
    };
    word.into()
}
