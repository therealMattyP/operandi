//! Builds a [`PackedMesh`] directly, one polygon at a time, without ever
//! holding the mesh in its full form.
//!
//! An importer that reads tens of millions of polygons used to make one
//! heap object per polygon (`Mesh`), then pack that. The builder writes the
//! packed arrays as the polygons arrive, so the full form is never made.
//!
//! The result is the mesh `PackedMesh::from_mesh` would give for the same
//! polygons in the same order (`==`, and it opens to an equal `Mesh`); the
//! name table comes out in the same order too. One layout difference is
//! allowed: a UV map handed over already indexed
//! ([`PackedBuilder::uv_map_indexed`]) keeps the caller's value table
//! instead of matching values by their bits, which is the slowest part of
//! packing a big mesh.
use super::{Bits, CornerUvs, Indices, PackedMesh, PolygonTags, UNSET};
use crate::fxhash::FxHashMap;
use crate::{MeshAttributes, Result};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Said when a mesh has more corners than the packed form can count.
const TOO_MANY_CORNERS: &str = "Mesh has too many polygon corners to pack";

/// Names in first-use order, each once, with the index of each.
#[derive(Default)]
struct NameTable {
    names: Vec<String>,
    index: FxHashMap<String, u32>,
    /// The name asked for last: a run of polygons nearly always repeats it,
    /// and comparing with it skips the hash lookup.
    last: Option<u32>,
}
impl NameTable {
    fn intern(&mut self, name: &str) -> u32 {
        if let Some(last) = self.last
            && self.names[last as usize] == name
        {
            return last;
        }
        let id = match self.index.get(name) {
            Some(&id) => id,
            None => {
                let id = self.names.len() as u32;
                self.names.push(name.to_owned());
                self.index.insert(name.to_owned(), id);
                id
            }
        };
        self.last = Some(id);
        id
    }
}

/// See the module notes. Fill it with [`Self::push_polygon`], then
/// [`Self::finish`].
#[derive(Default)]
pub struct PackedBuilder {
    points: Vec<DVec3>,
    /// Empty until the first polygon; then `polygons + 1` offsets.
    starts: Vec<u32>,
    corners: Vec<u32>,
    materials: NameTable,
    material: Vec<u32>,
    parts: NameTable,
    /// Per polygon, 0 = no part and `i + 1` = `parts.names[i]`. Stays empty
    /// until the first polygon with a part.
    part: Vec<u32>,
    smooth: Vec<u64>,
    uv_maps: BTreeMap<String, Arc<CornerUvs>>,
    attributes: MeshAttributes,
}

impl PackedBuilder {
    /// A builder with room for `polygons` polygons and `corners` corners,
    /// so filling it never moves its arrays.
    pub fn with_capacity(polygons: usize, corners: usize) -> Self {
        let mut starts = Vec::with_capacity(polygons + 1);
        starts.push(0);
        Self {
            starts,
            corners: Vec::with_capacity(corners),
            material: Vec::with_capacity(polygons),
            smooth: Vec::with_capacity(polygons.div_ceil(64)),
            ..Self::default()
        }
    }

    /// The mesh's points. Polygons name them by index.
    pub fn set_points(&mut self, points: Vec<DVec3>) {
        self.points = points;
    }

    pub fn polygon_count(&self) -> usize {
        self.material.len()
    }

    pub fn corner_count(&self) -> usize {
        self.corners.len()
    }

    /// Adds one polygon after those already added. Nothing about it is
    /// checked here except the corner count the packed form can hold; the
    /// finished mesh is checked like any other (`PackedMesh::validate_plain`).
    pub fn push_polygon(
        &mut self,
        corners: &[u32],
        material: &str,
        smooth: bool,
        part: Option<&str>,
    ) -> Result<()> {
        let end = u32::try_from(self.corners.len() + corners.len())
            .map_err(|_| TOO_MANY_CORNERS.to_string())?;
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        let polygon = self.material.len();
        self.corners.extend_from_slice(corners);
        self.starts.push(end);
        let material = self.materials.intern(material);
        self.material.push(material);
        if let Some(part) = part {
            let id = self.parts.intern(part) + 1;
            // The first part: every polygon before it has none.
            self.part.resize(polygon, 0);
            self.part.push(id);
        } else if !self.part.is_empty() {
            self.part.push(0);
        }
        if polygon.is_multiple_of(64) {
            self.smooth.push(0);
        }
        if smooth {
            self.smooth[polygon / 64] |= 1 << (polygon % 64);
        }
        Ok(())
    }

    /// A UV map given as one value (or none) per corner, in the order the
    /// corners were pushed. Call it once every polygon is in. Equal values
    /// are stored once, exactly as `PackedMesh::from_mesh` stores them.
    pub fn uv_map(
        &mut self,
        name: &str,
        corners: impl Iterator<Item = Option<DVec2>> + Clone,
    ) -> Result<()> {
        if corners.clone().count() != self.corners.len() {
            return Err(format!("UV map {name} does not match the mesh's polygons"));
        }
        let uvs = CornerUvs::new(corners, self.corners.len());
        self.uv_maps.insert(name.to_owned(), Arc::new(uvs));
        Ok(())
    }

    /// A UV map given the way files hold one: a table of values and, per
    /// corner, the index of its value (`None` for a corner with no UV).
    /// Nothing is matched or hashed. Values no corner uses are dropped;
    /// equal values the file wrote twice stay twice. When a value per
    /// corner would be smaller than the table plus the indices, the map is
    /// stored that way instead (the rule `from_mesh` uses).
    pub fn uv_map_indexed(
        &mut self,
        name: &str,
        values: &[DVec2],
        corners: impl Iterator<Item = Option<u32>>,
    ) -> Result<()> {
        let count = self.corners.len();
        let mismatch = || format!("UV map {name} does not match the mesh's polygons");
        // New index of each value some corner uses, in table order.
        let mut remap = vec![UNSET; values.len()];
        let mut index: Vec<u32> = Vec::with_capacity(count);
        for corner in corners {
            if let Some(v) = corner {
                *remap
                    .get_mut(v as usize)
                    .ok_or_else(|| format!("UV map {name} names a value it does not have"))? = 0;
            }
            index.push(corner.unwrap_or(UNSET));
        }
        if index.len() != count {
            return Err(mismatch());
        }
        let mut kept = Vec::new();
        for (value, slot) in values.iter().zip(&mut remap) {
            if *slot == 0 {
                *slot = kept.len() as u32;
                kept.push(*value);
            }
        }
        for corner in &mut index {
            if *corner != UNSET {
                *corner = remap[*corner as usize];
            }
        }
        drop(remap);
        let shared_bytes = kept.len() * 16 + count * 4;
        let per_corner_bytes = count * 16 + count.div_ceil(64) * 8;
        let uvs = if kept.len() < UNSET as usize && shared_bytes <= per_corner_bytes {
            CornerUvs::Shared {
                values: kept.into_boxed_slice(),
                corners: index.into_boxed_slice(),
            }
        } else {
            let set = Bits::from_iter(count, index.iter().map(|&c| c != UNSET));
            CornerUvs::PerCorner {
                values: index
                    .iter()
                    .map(|&c| kept.get(c as usize).copied().unwrap_or(DVec2::ZERO))
                    .collect(),
                set: (!set.all()).then_some(set),
            }
        };
        self.uv_maps.insert(name.to_owned(), Arc::new(uvs));
        Ok(())
    }

    /// The mesh's other data (normal maps, degenerate polygons, edge
    /// exceptions ...), empty until the caller fills it.
    pub fn attributes_mut(&mut self) -> &mut MeshAttributes {
        &mut self.attributes
    }

    /// The packed mesh. Fails only when a UV map was added before the last
    /// polygon and no longer has a value for every corner.
    pub fn finish(mut self) -> Result<PackedMesh> {
        let polygons = self.material.len();
        let corners = self.corners.len();
        if let Some(name) = self.uv_maps.iter().find_map(|(name, uvs)| {
            let held = match &**uvs {
                CornerUvs::Shared { corners, .. } => corners.len(),
                CornerUvs::PerCorner { values, .. } => values.len(),
            };
            (held != corners).then_some(name)
        }) {
            return Err(format!("UV map {name} does not match the mesh's polygons"));
        }
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        Ok(PackedMesh {
            points: self.points.into(),
            starts: self.starts.into(),
            corners: self.corners.into(),
            tags: Arc::new(join_tags(
                self.materials.names,
                self.material,
                self.parts.names,
                self.part,
                Bits {
                    words: self.smooth.into_boxed_slice(),
                    len: polygons,
                },
            )),
            face_uvs: None,
            uv_maps: self.uv_maps,
            attributes: Arc::new(self.attributes),
        })
    }
}

/// One name table from the builder's two, in the order `pack_tags` makes
/// it: every material in first-use order, then each part name no material
/// already has. `part` holds 0 for no part, else a `parts` index plus one.
fn join_tags(
    mut names: Vec<String>,
    material: Vec<u32>,
    parts: Vec<String>,
    mut part: Vec<u32>,
    smooth: Bits,
) -> PolygonTags {
    if !parts.is_empty() {
        let known: FxHashMap<&str, u32> = names
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i as u32))
            .collect();
        // Where each part name lands in the joined table, plus one.
        let mut next = names.len() as u32;
        let place: Vec<u32> = parts
            .iter()
            .map(|name| match known.get(name.as_str()) {
                Some(&at) => at + 1,
                None => {
                    next += 1;
                    next
                }
            })
            .collect();
        let added: Vec<String> = parts
            .into_iter()
            .filter(|name| !known.contains_key(name.as_str()))
            .collect();
        drop(known);
        names.extend(added);
        for slot in &mut part {
            if *slot != 0 {
                *slot = place[*slot as usize - 1];
            }
        }
    }
    // Optional indices are shifted by one, so they need one more slot.
    let table = names.len() + 1;
    PolygonTags {
        material: Indices::new(material, table),
        part: (!part.is_empty()).then(|| Indices::new(part, table)),
        label: None,
        smooth,
        names: names.into_boxed_slice(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Face, Mesh};

    /// The name table and every per-polygon index come out exactly as
    /// `pack_tags` makes them, including a part named like a material, a
    /// part met before the material of the same name, and no-part polygons
    /// before the first part.
    #[test]
    fn tags_match_packing_a_full_mesh() {
        let tags = [
            ("Steel", None, true),
            ("Lid", Some("Rim"), false),
            ("Steel", Some("Lid"), true),
            ("", Some(""), false),
            ("Rim", Some("Glass"), true),
            ("Glass", None, true),
        ];
        let mut mesh = Mesh::default();
        let mut builder = PackedBuilder::default();
        // Past one word of smooth bits.
        for i in 0..200 {
            let (material, part, smooth) = tags[i % tags.len()];
            mesh.faces.push(Face {
                vertices: vec![0, 1, 2],
                uv: None,
                material: material.into(),
                smooth,
                part: part.map(Into::into),
                material_label: None,
            });
            builder
                .push_polygon(&[0, 1, 2], material, smooth, part)
                .unwrap();
        }
        let packed = PackedMesh::from_mesh(&mesh).unwrap();
        let built = builder.finish().unwrap();
        assert_eq!(*built.tags, *packed.tags);
        assert_eq!(built.starts, packed.starts);
        assert_eq!(built.corners, packed.corners);
    }
}
