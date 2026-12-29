//! One glTF mesh from an Operandi mesh: unique corners (point, normal,
//! every UV set, colour), one primitive per surface, and the mesh's morph
//! maps as morph targets (morph_io.rs, GLM-01).
use super::Writer;
use crate::interchange::gltf_io::{
    ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER, FLOAT, UNSIGNED_INT, UNSIGNED_SHORT, floats,
    vertex_tangents,
};
use crate::interchange::gltf_scene::COLOR_MAP;
use crate::interchange::{UV_MAP, WorldMesh, morph_io};
use crate::shader_eval::Context;
use crate::{Item, Mesh, Result};
use glam::{DVec2, DVec3, DVec4};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// Which UV maps become TEXCOORD_n, in order.
struct UvLayout {
    /// The Texture map (else the first), then the rest by name.
    names: Vec<String>,
    /// No map, but polygons with their own UVs: one set from them.
    face_uvs: bool,
    sets: usize,
}

impl UvLayout {
    fn of(mesh: &Mesh) -> Self {
        let mut names: Vec<String> = Vec::new();
        if mesh.uv_maps.contains_key(UV_MAP) {
            names.push(UV_MAP.into());
        }
        names.extend(
            mesh.uv_maps
                .keys()
                .filter(|k| k.as_str() != UV_MAP)
                .cloned(),
        );
        let face_uvs = names.is_empty() && mesh.faces.iter().any(|f| f.uv.is_some());
        let sets = if face_uvs { 1 } else { names.len() };
        Self {
            names,
            face_uvs,
            sets,
        }
    }
}

/// The glTF vertices of one mesh and its triangles by material.
#[derive(Default)]
struct Vertices {
    pos: Vec<DVec3>,
    nrm: Vec<DVec3>,
    tex: Vec<Vec<DVec2>>,
    col: Vec<DVec4>,
    /// Each vertex's mesh point (for morph targets).
    points: Vec<u32>,
    by_material: BTreeMap<Option<usize>, Vec<u32>>,
}

/// The accessors every primitive of the mesh shares.
struct Shared {
    position: usize,
    normal: usize,
    texcoords: Vec<usize>,
    colour: Option<usize>,
    tangent: Option<usize>,
    /// One POSITION offset accessor per morph target (GLM-01).
    targets: Vec<usize>,
}

/// A polygon's surface context: (tag, part, selection sets).
type FaceContext<'k> = (crate::Tag, Option<crate::Tag>, Vec<&'k str>);

/// A glTF vertex: (point, normal, every UV, colour), as bits.
type Key = (u32, [u64; 3], Vec<[u64; 2]>, Option<[u64; 4]>);

impl Writer<'_> {
    /// One mesh: unique corners (point, normal, every UV set, colour), one
    /// primitive per surface.
    pub(super) fn write_mesh(&mut self, item: &Item, owner: &Item) -> Result<Option<Value>> {
        let source = &owner.mesh;
        let polyline: Vec<bool> = (0..source.faces.len())
            .map(|f| source.is_polyline(f))
            .collect();
        let wm = WorldMesh {
            name: item.name.clone(),
            mesh: (**source).clone(),
            polyline,
            uvs: None,
            smoothing: self.scene.smoothing.clone(),
            materials: self.scene.materials.to_owned_value(),
            morph_strengths: morph_io::strengths(self.scene, owner.id),
        };
        self.lines += wm.polyline.iter().filter(|&&p| p).count();
        let layout = UvLayout::of(&wm.mesh);
        self.pics.uv_list = if layout.face_uvs {
            vec![UV_MAP.into()]
        } else {
            layout.names.clone()
        };
        let v = self.surface_vertices(&wm, owner, &layout);
        if v.pos.is_empty() {
            return Ok(None);
        }
        let mut shared = self.shared_accessors(&v);
        let morphs = morph_io::exported(&wm.mesh);
        let left_out = morph_io::not_exported(&wm.mesh).len();
        if left_out > 0 {
            *self
                .skipped
                .entry("morph map(s) from other formats (only morph maps made in Operandi are written)")
                .or_default() += left_out;
        }
        shared.targets = morphs.iter().map(|m| self.target(&v, m)).collect();
        let primitives = self.primitives(v.by_material, v.pos.len(), &shared);
        let mut out = json!({"name": owner.name, "primitives": primitives});
        if !morphs.is_empty() {
            // Each map's Morph Influence strength now, 0 with none (GLM-01).
            let weights: Vec<f64> = (morphs.iter())
                .map(|m| wm.morph_strengths.get(&m.name).copied().unwrap_or(0.0))
                .collect();
            out["weights"] = json!(weights);
            let names: Vec<&str> = morphs.iter().map(|m| m.name.as_str()).collect();
            out["extras"] = json!({"targetNames": names});
        }
        Ok(Some(out))
    }

    /// Every surface polygon's triangles as glTF vertices, one per unique
    /// corner.
    fn surface_vertices(&mut self, wm: &WorldMesh, owner: &Item, layout: &UvLayout) -> Vertices {
        let normals = crate::interchange::surface_normals::corner_normals(wm);
        let mesh = &wm.mesh;
        let colours = ColourMap::of(mesh);
        let mut set_names: Vec<Vec<&str>> = vec![Vec::new(); mesh.faces.len()];
        for (name, faces) in &mesh.attributes.polygon_sets {
            for &f in faces {
                if let Some(list) = set_names.get_mut(f as usize) {
                    list.push(name.as_str());
                }
            }
        }
        let mut seen: HashMap<FaceContext, Option<usize>> = HashMap::new();
        let mut key_of: HashMap<Key, u32> = HashMap::new();
        let mut v = Vertices {
            tex: vec![Vec::new(); layout.sets],
            ..Default::default()
        };
        for f in wm.surface_faces() {
            let face = &mesh.faces[f];
            let key = (face.material, face.part, set_names[f].clone());
            let material = match seen.get(&key) {
                Some(m) => *m,
                None => {
                    let m = self.face_material(owner, &key);
                    seen.insert(key, m);
                    m
                }
            };
            let mut corner = |c: usize| {
                let point = face.vertices[c];
                let n = normals[f][c];
                let uvs: Vec<DVec2> = (0..layout.sets)
                    .map(|s| {
                        let uv = if layout.face_uvs {
                            face.uv.as_ref().and_then(|u| u.get(c).copied())
                        } else {
                            mesh.uv_maps[&layout.names[s]]
                                .get(f)
                                .and_then(|row| row.get(c).copied().flatten())
                        };
                        uv.unwrap_or_default()
                    })
                    .collect();
                let colour = colours.as_ref().map(|map| map.at(f, c, point));
                let k = (
                    point,
                    n.to_array().map(f64::to_bits),
                    uvs.iter().map(|u| u.to_array().map(f64::to_bits)).collect(),
                    colour.map(|c| c.to_array().map(f64::to_bits)),
                );
                *key_of.entry(k).or_insert_with(|| {
                    v.pos.push(mesh.vertices[point as usize]);
                    v.points.push(point);
                    v.nrm.push(n);
                    for (s, uv) in uvs.iter().enumerate() {
                        // V turned over to glTF's top-left origin.
                        v.tex[s].push(DVec2::new(uv.x, 1.0 - uv.y));
                    }
                    if let Some(c) = colour {
                        v.col.push(c);
                    }
                    v.pos.len() as u32 - 1
                })
            };
            let mut tris: Vec<u32> = Vec::new();
            for [x, y, z] in wm.triangles(f) {
                tris.extend([corner(x), corner(y), corner(z)]);
            }
            v.by_material.entry(material).or_default().extend(tris);
        }
        v
    }

    /// The glTF material for polygons in surface context `key`, `None`
    /// when materials aren't exported.
    fn face_material(&mut self, owner: &Item, key: &FaceContext) -> Option<usize> {
        if !self.options.gltf_materials {
            return None;
        }
        let ancestors = self.scene.item_ancestors(owner.id);
        let locators = self.scene.locator_frames(owner.id);
        let ctx = Context {
            item: owner.id,
            ancestors: &ancestors,
            material: &key.0,
            part: key.1.as_deref(),
            sets: &key.2,
            locators: &locators,
        };
        let surface = self.tree.evaluate(&ctx).principled();
        Some(self.material(surface, &key.0))
    }

    /// The position, normal, UV, colour and tangent accessors.
    fn shared_accessors(&mut self, v: &Vertices) -> Shared {
        let b = &mut self.b;
        let (lo, hi) = v.pos.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let bounds = |v: DVec3| v.to_array().map(|c| c as f32).to_vec();
        let position = b.accessor(
            &floats(v.pos.iter().flat_map(|p| p.to_array())),
            v.pos.len(),
            "VEC3",
            FLOAT,
            ARRAY_BUFFER,
            json!({"min": bounds(lo), "max": bounds(hi)}),
        );
        let normal = b.accessor(
            &floats(v.nrm.iter().flat_map(|n| n.to_array())),
            v.nrm.len(),
            "VEC3",
            FLOAT,
            ARRAY_BUFFER,
            json!({}),
        );
        let texcoords: Vec<usize> = v
            .tex
            .iter()
            .map(|t| {
                b.accessor(
                    &floats(t.iter().flat_map(|t| t.to_array())),
                    t.len(),
                    "VEC2",
                    FLOAT,
                    ARRAY_BUFFER,
                    json!({}),
                )
            })
            .collect();
        let colour = (!v.col.is_empty()).then(|| {
            b.accessor(
                &floats(v.col.iter().flat_map(|c| c.to_array())),
                v.col.len(),
                "VEC4",
                FLOAT,
                ARRAY_BUFFER,
                json!({}),
            )
        });
        // Save Tangent Basis (provisional, not MikkTSpace).
        let tangent = (self.options.gltf_tangents && !v.tex.is_empty()).then(|| {
            let tangents =
                vertex_tangents(&v.pos, &v.nrm, &v.tex[0], v.by_material.values().flatten());
            b.accessor(
                &floats(tangents.iter().flat_map(|t| t.to_array())),
                tangents.len(),
                "VEC4",
                FLOAT,
                ARRAY_BUFFER,
                json!({}),
            )
        });
        Shared {
            position,
            normal,
            texcoords,
            colour,
            tangent,
            targets: Vec::new(),
        }
    }

    /// A morph target's POSITION accessor: every vertex's offset, zero
    /// where the map doesn't move its point (GLM-01).
    fn target(&mut self, v: &Vertices, morph: &morph_io::ExportMorph) -> usize {
        let offsets: Vec<DVec3> = (v.points.iter())
            .map(|p| morph.offsets.get(p).copied().unwrap_or(DVec3::ZERO))
            .collect();
        let (lo, hi) = offsets.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), d| (lo.min(*d), hi.max(*d)),
        );
        let bounds = |v: DVec3| v.to_array().map(|c| c as f32).to_vec();
        self.b.accessor(
            &floats(offsets.iter().flat_map(|d| d.to_array())),
            offsets.len(),
            "VEC3",
            FLOAT,
            ARRAY_BUFFER,
            json!({"min": bounds(lo), "max": bounds(hi)}),
        )
    }

    /// One primitive per material, each with its own index accessor.
    fn primitives(
        &mut self,
        by_material: BTreeMap<Option<usize>, Vec<u32>>,
        vertices: usize,
        shared: &Shared,
    ) -> Vec<Value> {
        let short = self.options.gltf_short_indices && vertices < 65_536;
        let mut primitives = Vec::new();
        for (material, indices) in by_material {
            let data: Vec<u8> = if short {
                indices
                    .iter()
                    .flat_map(|&i| (i as u16).to_le_bytes())
                    .collect()
            } else {
                indices.iter().flat_map(|i| i.to_le_bytes()).collect()
            };
            let accessor = self.b.accessor(
                &data,
                indices.len(),
                "SCALAR",
                if short { UNSIGNED_SHORT } else { UNSIGNED_INT },
                ELEMENT_ARRAY_BUFFER,
                json!({}),
            );
            let mut attributes = json!({"POSITION": shared.position, "NORMAL": shared.normal});
            for (s, t) in shared.texcoords.iter().enumerate() {
                attributes[format!("TEXCOORD_{s}")] = json!(t);
            }
            if let Some(c) = shared.colour {
                attributes["COLOR_0"] = json!(c);
            }
            if let Some(t) = shared.tangent {
                attributes["TANGENT"] = json!(t);
            }
            let mut primitive = json!({"attributes": attributes, "indices": accessor, "mode": 4});
            if !shared.targets.is_empty() {
                let targets: Vec<Value> = (shared.targets.iter())
                    .map(|t| json!({"POSITION": t}))
                    .collect();
                primitive["targets"] = json!(targets);
            }
            if let Some(m) = material {
                primitive["material"] = json!(m);
            }
            primitives.push(primitive);
        }
        primitives
    }
}

/// The colour map written as COLOR_0. Its values can sit on polygon
/// corners, on points, or both.
struct ColourMap<'m> {
    corners: Option<&'m Vec<Vec<Option<DVec4>>>>,
    points: Option<&'m BTreeMap<u32, DVec4>>,
}

impl<'m> ColourMap<'m> {
    /// The map named `Color`, else the first one.
    fn of(mesh: &'m crate::Mesh) -> Option<Self> {
        let a = &mesh.attributes;
        let named = |name: &str| ColourMap {
            corners: a.corner_colors.get(name),
            points: a.point_colors.get(name),
        };
        let has = |m: &ColourMap| m.corners.is_some() || m.points.is_some();
        let first = || a.corner_colors.keys().next();
        Some(named(COLOR_MAP)).filter(has).or_else(|| {
            first()
                .or_else(|| a.point_colors.keys().next())
                .map(|name| named(name))
        })
    }

    /// The colour at corner `c` of polygon `f`, on `point`: the corner's
    /// own, else the point's, else white.
    fn at(&self, f: usize, c: usize, point: u32) -> DVec4 {
        let corner = || self.corners?.get(f)?.get(c).copied().flatten();
        corner()
            .or_else(|| self.points?.get(&point).copied())
            .unwrap_or(DVec4::ONE)
    }
}
