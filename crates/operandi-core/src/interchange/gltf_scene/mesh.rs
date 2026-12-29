//! A glTF mesh read into an Operandi mesh in its own space: welded points,
//! triangles with every texture coordinate set and the first colour set
//! per corner.
use super::{COLOR_MAP, Reader, uv_map_name};
use crate::Result;
use crate::interchange::{RawFace, RawMesh, build_mesh};
use glam::{DVec2, DVec3, DVec4};
use std::collections::{BTreeMap, HashMap};

/// What the primitives add up to before the mesh is built.
#[derive(Default)]
struct Gathered {
    raw: RawMesh,
    weld: HashMap<[u64; 3], u32>,
    /// Per face: texture sets 1.. and the colour, kept beside `raw`
    /// (build_mesh keeps every face whose three corners differ).
    more_uvs: BTreeMap<usize, Vec<Option<[DVec2; 3]>>>,
    colours: Vec<Option<[DVec4; 3]>>,
    /// Per morph target, in target order: each welded point's offset
    /// (the first vertex at a point gives it, GLM-02).
    morphs: Vec<BTreeMap<u32, DVec3>>,
    /// Whether any target also moves normals or tangents (GLM-03).
    target_normals: bool,
}

impl Reader<'_> {
    /// The mesh in its own space: welded points, triangles with every
    /// texture coordinate set and the first colour set per corner.
    pub(super) fn mesh(&mut self, mesh: &gltf::Mesh) -> Result<Option<crate::Mesh>> {
        let name = mesh
            .name()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} {}", self.stem, mesh.index() + 1));
        let mut g = Gathered {
            raw: RawMesh {
                name: name.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        for primitive in mesh.primitives() {
            use gltf::mesh::Mode;
            if !matches!(
                primitive.mode(),
                Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
            ) {
                self.skipped_primitives += 1;
                continue;
            }
            self.primitive(&primitive, &name, &mut g)?;
        }
        g.raw.morphs = self
            .target_names(mesh, g.morphs.len())
            .into_iter()
            .zip(std::mem::take(&mut g.morphs))
            .collect();
        if g.target_normals {
            self.notes.insert(format!(
                "{name}: morph target normal and tangent offsets not imported (Operandi works normals out itself)"
            ));
        }
        let faces = g.raw.faces.len();
        let mut notes = Vec::new();
        let built = build_mesh(g.raw, &mut notes)?;
        self.notes.extend(notes);
        let Some(mut built) = built else {
            return Ok(None);
        };
        if built.faces.len() != faces {
            // build_mesh dropped a face after all: leave the extra maps out
            // rather than put them on the wrong polygons.
            self.notes
                .insert(format!("{name}: extra UV and colour sets left out"));
            return Ok(Some(built));
        }
        self.extra_maps(&mut built, g.more_uvs, g.colours, faces, &name);
        built.validate().map_err(|e| format!("{name}: {e}"))?;
        Ok(Some(built))
    }

    /// One triangle primitive's points and triangles, added to `g`.
    fn primitive(
        &mut self,
        primitive: &gltf::Primitive,
        name: &str,
        g: &mut Gathered,
    ) -> Result<()> {
        let buffers = self.buffers;
        let reader = primitive.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
        let Some(positions) = reader.read_positions() else {
            return Ok(());
        };
        let points: Vec<u32> = positions
            .map(|p| {
                let w = DVec3::from_array(p.map(f64::from));
                let next = g.raw.points.len() as u32;
                *g.weld
                    .entry(w.to_array().map(f64::to_bits))
                    .or_insert_with(|| {
                        g.raw.points.push(w);
                        next
                    })
            })
            .collect();
        for (t, (offsets, normals, tangents)) in reader.read_morph_targets().enumerate() {
            g.target_normals |= normals.is_some() || tangents.is_some();
            if g.morphs.len() <= t {
                g.morphs.resize_with(t + 1, BTreeMap::new);
            }
            for (&p, d) in points.iter().zip(offsets.into_iter().flatten()) {
                let d = DVec3::from_array(d.map(f64::from));
                g.morphs[t].entry(p).or_insert(d);
            }
        }
        let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(Iterator::collect);
        let mut sets: Vec<Vec<[f32; 2]>> = Vec::new();
        while let Some(t) = reader.read_tex_coords(sets.len() as u32) {
            sets.push(t.into_f32().collect());
            if sets.len() >= 8 {
                break;
            }
        }
        let colour: Option<Vec<[f32; 4]>> =
            reader.read_colors(0).map(|c| c.into_rgba_f32().collect());
        let indices: Vec<u32> = match reader.read_indices() {
            Some(i) => i.into_u32().collect(),
            None => (0..points.len() as u32).collect(),
        };
        let material = self.tag(&primitive.material())?;
        let flip = |u: [f32; 2]| DVec2::new(f64::from(u[0]), 1.0 - f64::from(u[1]));
        for t in triangles(primitive.mode(), &indices) {
            if t.iter().any(|&i| i as usize >= points.len()) {
                return Err(format!("glTF mesh '{name}' has an index out of range"));
            }
            let corners = t.map(|i| points[i as usize]);
            // A triangle with a repeated (welded) point has no area to
            // keep; skipping it here keeps faces and maps in step.
            if corners[0] == corners[1] || corners[1] == corners[2] || corners[0] == corners[2] {
                continue;
            }
            let smooth = normals.as_ref().is_some_and(|n| {
                let get = |i: u32| n.get(i as usize).copied().unwrap_or_default();
                get(t[0]) != get(t[1]) || get(t[0]) != get(t[2])
            });
            let corner_uv = |set: &Vec<[f32; 2]>| -> Option<[DVec2; 3]> {
                let a = set.get(t[0] as usize)?;
                let b = set.get(t[1] as usize)?;
                let c = set.get(t[2] as usize)?;
                Some([flip(*a), flip(*b), flip(*c)])
            };
            let face = g.raw.faces.len();
            g.raw.faces.push(RawFace {
                vertices: corners.to_vec(),
                uv: sets.first().and_then(corner_uv).map(|u| u.to_vec()),
                material: material.clone(),
                smooth,
            });
            for (n, set) in sets.iter().enumerate().skip(1) {
                let rows = g.more_uvs.entry(n).or_default();
                rows.resize(face, None);
                rows.push(corner_uv(set));
            }
            if let Some(c) = &colour {
                g.colours.resize(face, None);
                let get = |i: u32| {
                    c.get(i as usize)
                        .map(|v| DVec4::from_array(v.map(f64::from)))
                };
                g.colours.push(match (get(t[0]), get(t[1]), get(t[2])) {
                    (Some(a), Some(b), Some(c)) => Some([a, b, c]),
                    _ => None,
                });
            }
        }
        Ok(())
    }

    /// The mesh's morph target names: `extras.targetNames`, else "Morph 1",
    /// "Morph 2"... in target order (GLM-02).
    fn target_names(&self, mesh: &gltf::Mesh, count: usize) -> Vec<String> {
        let names = self
            .root
            .pointer(&format!("/meshes/{}/extras/targetNames", mesh.index()))
            .and_then(serde_json::Value::as_array);
        (0..count)
            .map(|t| {
                names
                    .and_then(|n| n.get(t))
                    .and_then(serde_json::Value::as_str)
                    .filter(|n| !n.trim().is_empty())
                    .map_or_else(|| format!("Morph {}", t + 1), str::to_owned)
            })
            .collect()
    }

    /// Texture sets 2.. and the colour set onto the built mesh, whose
    /// polygons are `faces` triangles in the order they were read.
    fn extra_maps(
        &mut self,
        built: &mut crate::Mesh,
        more_uvs: BTreeMap<usize, Vec<Option<[DVec2; 3]>>>,
        mut colours: Vec<Option<[DVec4; 3]>>,
        faces: usize,
        name: &str,
    ) {
        for (n, mut rows) in more_uvs {
            rows.resize(faces, None);
            if rows.iter().any(Option::is_some) {
                built.uv_maps.insert(
                    uv_map_name(n),
                    rows.into_iter()
                        .map(|r| match r {
                            Some(c) => c.map(Some).to_vec(),
                            None => vec![None; 3],
                        })
                        .collect(),
                );
            }
        }
        if colours.iter().any(Option::is_some) {
            colours.resize(faces, None);
            built.attributes.corner_colors.insert(
                COLOR_MAP.into(),
                colours
                    .into_iter()
                    .map(|r| match r {
                        Some(c) => c.map(Some).to_vec(),
                        None => vec![None; 3],
                    })
                    .collect(),
            );
            self.notes.insert(format!(
                "{name}: vertex colours kept as the '{COLOR_MAP}' map (not yet multiplied into the material)"
            ));
        }
    }
}

/// A primitive's triangles as index triples, by its drawing mode.
fn triangles(mode: gltf::mesh::Mode, indices: &[u32]) -> Vec<[u32; 3]> {
    use gltf::mesh::Mode;
    match mode {
        Mode::Triangles => indices.as_chunks::<3>().0.to_vec(),
        Mode::TriangleStrip => (0..indices.len().saturating_sub(2))
            .map(|i| {
                if i % 2 == 0 {
                    [indices[i], indices[i + 1], indices[i + 2]]
                } else {
                    [indices[i + 1], indices[i], indices[i + 2]]
                }
            })
            .collect(),
        _ => (1..indices.len().saturating_sub(1))
            .map(|i| [indices[0], indices[i], indices[i + 1]])
            .collect(),
    }
}
