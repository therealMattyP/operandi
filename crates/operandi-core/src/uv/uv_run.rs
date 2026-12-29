//! UV Unwrap and Pack UVs as commands, on every active mesh (UV-Q23), and
//! what they say when the result isn't what was asked for: nothing to cut
//! a closed shape at, a seam map that isn't there, pieces past the region's
//! edge. `uv_tools.rs` has the solving and packing of one mesh.
use crate::topology::edge_key;
use crate::uv_seams::{DEFAULT_SEAM_MAP, seam_maps};
use crate::uv_tools::{
    PackOptions, PackRegion, SeamSource, UnwrapOptions, UvPackPreset, UvUnwrapPreset, finish_map,
    pack_mesh, pack_mesh_with, target_uv_map, unwrap_mesh_counting,
};
use crate::{Mesh, Mode, Result};
use glam::DVec2;
use std::collections::BTreeSet;

/// How far past the region's edge counts as past it (rounding).
const SPILL_TOLERANCE: f64 = 1e-6;

/// Why `seams` cuts nothing on `mesh`: it names a seam map or selection
/// set the mesh doesn't have.
pub(crate) fn missing_seams(mesh: &Mesh, seams: &SeamSource) -> Option<String> {
    let (what, name, have) = match seams {
        SeamSource::SelectedEdges => return None,
        SeamSource::SeamMap(name) => {
            let name = if name.trim().is_empty() {
                DEFAULT_SEAM_MAP
            } else {
                name
            };
            ("seam map", name, seam_maps(mesh))
        }
        SeamSource::SelectionSet(name) => {
            let sets = mesh.attributes.edge_sets.keys();
            let sets = sets.filter(|k| !crate::selection_sets::is_reserved_edge_key(k));
            ("edge selection set", name.as_str(), sets.cloned().collect())
        }
    };
    if have.iter().any(|n| n == name) {
        return None;
    }
    let have = if have.is_empty() {
        "it has none".to_owned()
    } else {
        format!("it has {}", have.join(", "))
    };
    Some(format!("The mesh has no {what} called {name} ({have})"))
}

/// What Unwrap says when `torn` polygons had no seam to open their closed
/// shape and became islands of their own (UVW-10).
pub(crate) fn torn_note(torn: usize) -> Option<String> {
    (torn > 0).then(|| {
        format!(
            "A closed shape has no seam to open it, so its {torn} polygons became UV islands of \
             their own: give it seams and unwrap again"
        )
    })
}

/// What Pack says when `map`'s islands reach past the region they were
/// packed into.
pub(crate) fn spill_note<'a>(
    meshes: impl Iterator<Item = &'a Mesh>,
    map: &str,
    options: &PackOptions,
) -> Option<String> {
    let one_region = matches!(
        options.region,
        PackRegion::Normalized | PackRegion::Udim | PackRegion::Manual | PackRegion::Tiles
    );
    if !options.pack || !one_region {
        return None;
    }
    let (origin, size) = options.region_rect();
    let (lo, hi) = (origin - SPILL_TOLERANCE, origin + size + SPILL_TOLERANCE);
    let past = meshes
        .filter_map(|m| m.uv_maps.get(map))
        .flat_map(|rows| rows.iter().flatten().flatten())
        .any(|p| p.cmplt(lo).any() || p.cmpgt(hi).any());
    past.then(|| "The pieces don't all fit: some lie past the region's edge".into())
}

/// One mesh of a pack of several.
struct Part {
    item: u64,
    mesh: Mesh,
    hidden: Vec<bool>,
    selected: Vec<u32>,
}

/// Every part's polygons in one mesh, with the maps the packer reads. Each
/// keeps its own mesh's units: Stretch doesn't count an item's scale
/// (UVF-Q01).
fn joined(parts: &[Part], map: &str) -> (Mesh, Vec<bool>, Vec<u32>) {
    let mut all = Mesh::default();
    let (mut hidden, mut selected, mut rows) = (Vec::new(), Vec::new(), Vec::new());
    for part in parts {
        let first_point = all.vertices.len() as u32;
        let first_face = all.faces.len() as u32;
        all.vertices.extend(part.mesh.vertices.iter().copied());
        for f in part.mesh.faces.iter() {
            let mut f = f.clone();
            f.vertices.iter_mut().for_each(|v| *v += first_point);
            all.faces.push(f);
        }
        for (name, set) in &part.mesh.attributes.polygon_sets {
            let whole = all.attributes.polygon_sets.entry(name.clone()).or_default();
            whole.extend(set.iter().map(|f| f + first_face));
        }
        hidden.extend((0..part.mesh.faces.len()).map(|f| part.hidden.get(f) == Some(&true)));
        selected.extend(part.selected.iter().map(|f| f + first_face));
        rows.extend(part.mesh.uv_maps[map].iter().cloned());
    }
    all.uv_maps.insert(map.to_owned(), rows);
    (all, hidden, selected)
}

impl crate::Editor {
    /// The shown selected meshes, the active one first.
    fn uv_meshes(&self) -> Vec<u64> {
        let active = self.scene.active().map(|i| i.id);
        let others = self.scene.active_meshes_not_hidden().into_iter();
        active
            .into_iter()
            .chain(others.filter(|id| Some(*id) != active))
            .collect()
    }

    fn hidden_faces_of(&self, id: u64) -> Vec<bool> {
        self.scene
            .item(id)
            .and_then(|i| crate::Protection::of(&i.mesh, &i.elements))
            .map(|p| p.face_hidden)
            .unwrap_or_default()
    }

    /// Give the items their new meshes as one undo step.
    fn publish_uv_edits(&mut self, meshes: Vec<(u64, Mesh)>, label: &str) -> Result<()> {
        let before = self.scene.clone();
        for (id, mesh) in meshes {
            if let Some(item) = self.scene.item_mut(id) {
                item.mesh = mesh.into();
            }
        }
        if let Err(e) = self.scene.validate() {
            self.scene = before;
            return Err(e);
        }
        self.record(label.into(), before);
        Ok(())
    }

    /// UV Unwrap (UVW-01..13): every visible polygon of each active mesh,
    /// whatever polygons are selected (UVW-12).
    pub(crate) fn uv_unwrap(&mut self, options: UnwrapOptions) -> Result<()> {
        self.edge_insert_target("UV Unwrap")?;
        options.validate()?;
        let ids = self.uv_meshes();
        // No name: the seam map the Seams buttons use.
        let seams = match &options.seams {
            SeamSource::SeamMap(name) if name.trim().is_empty() => {
                SeamSource::SeamMap(self.uv_seam_name())
            }
            seams => seams.clone(),
        };
        let run = UnwrapOptions {
            seams,
            ..options.clone()
        };
        let missing = |id: &u64| missing_seams(&self.scene.item(*id)?.mesh, &run.seams);
        if let Some(why) = ids.first().and_then(missing)
            && ids.iter().all(|id| missing(id).is_some())
        {
            return Err(why);
        }
        *self.presets.get_mut::<UvUnwrapPreset>() = UnwrapOptions {
            uv_map: None,
            ..options
        };
        let by_edges = run.seams == SeamSource::SelectedEdges;
        let edge_mode = self.scene.selection.mode == Mode::Edge;
        let (mut torn, mut unused) = (0, 0);
        let mut out = Vec::new();
        for id in ids {
            let mesh = &self.scene.item(id).ok_or("Missing mesh")?.mesh;
            let edges = self.scene.selection.sole(id).edges;
            if by_edges && !edge_mode {
                unused += edges.len();
            }
            let edges: Vec<(u32, u32)> = if edge_mode {
                edges.iter().map(|&(a, b)| edge_key(a, b)).collect()
            } else {
                Vec::new()
            };
            let map = match &run.uv_map {
                Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
                _ => target_uv_map(mesh, None),
            };
            let hidden = self.hidden_faces_of(id);
            let (mesh, t) = unwrap_mesh_counting(mesh, &map, &hidden, &edges, &run)?;
            torn += t;
            out.push((id, mesh));
        }
        self.publish_uv_edits(out, "UV Unwrap")?;
        self.command_note = if unused > 0 {
            Some(format!(
                "{unused} selected edges weren't used as seams: switch to Edges mode first"
            ))
        } else {
            torn_note(torn)
        };
        Ok(())
    }

    /// Pack UVs (UVP-01..09): the selected polygons' islands, or all, of
    /// every active mesh together.
    pub(crate) fn pack_uvs(&mut self, options: PackOptions) -> Result<()> {
        self.edge_insert_target("Pack UVs")?;
        options.validate()?;
        *self.presets.get_mut::<UvPackPreset>() = options.clone();
        let mesh = &self.scene.active().ok_or("Select a mesh")?.mesh;
        if mesh.uv_maps.is_empty() {
            return Err("Select a UV map to pack".into());
        }
        let map = target_uv_map(mesh, None);
        if options.region == PackRegion::ByItem {
            self.command_note = None;
            return self.pack_by_item(&map, &options);
        }
        let ids = self.uv_meshes();
        let obstacles = if options.background {
            self.background_islands(&map, &ids)
        } else {
            Vec::new()
        };
        let by_polygon = self.scene.selection.mode == Mode::Polygon;
        let mut parts = Vec::new();
        let mut without = Vec::new();
        for id in ids {
            let item = self.scene.item(id).ok_or("Missing mesh")?;
            if !item.mesh.uv_maps.contains_key(&map) {
                without.push(item.name.clone());
                continue;
            }
            parts.push(Part {
                item: id,
                mesh: (*item.mesh).clone(),
                hidden: self.hidden_faces_of(id),
                selected: if by_polygon {
                    self.scene.selection.sole(id).faces.to_vec()
                } else {
                    Vec::new()
                },
            });
        }
        let packed = if let [part] = parts.as_slice() {
            let out = pack_mesh_with(
                &part.mesh,
                &map,
                &part.hidden,
                &part.selected,
                &options,
                &obstacles,
            )?;
            vec![(part.item, out)]
        } else {
            self.pack_together(parts, &map, &options, &obstacles)?
        };
        let target = match packed[0].1.attributes.current_uv_map.clone() {
            Some(new) if options.write_new => new,
            _ => map.clone(),
        };
        let mut note = spill_note(packed.iter().map(|(_, m)| m), &target, &options);
        if note.is_none() && !without.is_empty() {
            note = Some(format!(
                "Left out, no UV map called {map}: {}",
                without.join(", ")
            ));
        }
        self.publish_uv_edits(packed, "Pack UVs")?;
        self.command_note = note;
        Ok(())
    }

    /// Pack several meshes' islands into one region, sized against each
    /// other by their meshes' own sizes (UV-Q23, UVF-Q01).
    fn pack_together(
        &self,
        parts: Vec<Part>,
        map: &str,
        options: &PackOptions,
        obstacles: &[Vec<DVec2>],
    ) -> Result<Vec<(u64, Mesh)>> {
        let (all, hidden, selected) = joined(&parts, map);
        let in_place = PackOptions {
            write_new: false,
            ..options.clone()
        };
        let packed = pack_mesh_with(&all, map, &hidden, &selected, &in_place, obstacles)?;
        let target = if options.write_new {
            let ids: Vec<u64> = parts.iter().map(|p| p.item).collect();
            let name = options.new_name.trim();
            Some(if name.is_empty() {
                self.free_map_name(
                    &ids,
                    crate::statistics::MapKind::Uv,
                    &crate::user_defaults::texture_map(),
                )
            } else {
                name.to_owned()
            })
        } else {
            None
        };
        let mut rows = packed.uv_maps[map].iter();
        Ok(parts
            .into_iter()
            .map(|part| {
                let mut mesh = part.mesh;
                let own = rows.by_ref().take(mesh.faces.len()).cloned().collect();
                let name = target.as_deref().unwrap_or(map);
                mesh.uv_maps.insert(name.to_owned(), own);
                finish_map(&mut mesh, name);
                if target.is_some() {
                    mesh.attributes.current_uv_map = target.clone();
                }
                (part.item, mesh)
            })
            .collect())
    }

    /// Background Constraint: the other shown meshes' islands in a map of
    /// this name, which are packed round (UVP-P03).
    fn background_islands(&self, map: &str, packed: &[u64]) -> Vec<Vec<DVec2>> {
        self.scene
            .shown_active_meshes()
            .into_iter()
            .chain(self.scene.items.iter().map(|i| i.id))
            .collect::<BTreeSet<u64>>()
            .into_iter()
            .filter(|id| !packed.contains(id))
            .filter_map(|id| self.scene.item(id))
            .filter(|i| i.visible)
            .filter_map(|i| i.mesh.uv_maps.get(map))
            .flat_map(|rows| {
                rows.iter()
                    .filter_map(|r| r.iter().copied().collect::<Option<Vec<DVec2>>>())
            })
            .collect()
    }

    /// Pack Region By Item: each active mesh's islands to their own UDIM
    /// tile, from 1001 in the order the meshes are listed; with Pack UVs to
    /// New Map each mesh's new map is named after it. One undo step.
    fn pack_by_item(&mut self, map: &str, options: &PackOptions) -> Result<()> {
        let mut ids = self.scene.active_meshes_not_hidden();
        if ids.is_empty() {
            ids.extend(self.scene.active().map(|i| i.id));
        }
        let before = self.scene.clone();
        for (k, id) in ids.iter().enumerate() {
            let Some(item) = self.scene.item(*id) else {
                continue;
            };
            if !item.mesh.uv_maps.contains_key(map) {
                continue;
            }
            let hidden = crate::Protection::of(&item.mesh, &item.elements)
                .map(|p| p.face_hidden)
                .unwrap_or_default();
            let o = PackOptions {
                region: PackRegion::Udim,
                udim: 1001 + k as u32,
                new_name: if options.write_new && options.new_name.trim().is_empty() {
                    item.name.clone()
                } else {
                    options.new_name.clone()
                },
                ..options.clone()
            };
            let out = pack_mesh(&item.mesh, map, &hidden, &[], &o)?;
            self.scene.item_mut(*id).ok_or("Missing mesh")?.mesh = out.into();
        }
        if let Err(e) = self.scene.validate() {
            self.scene = before;
            return Err(e);
        }
        self.record("Pack UVs".into(), before);
        Ok(())
    }
}
