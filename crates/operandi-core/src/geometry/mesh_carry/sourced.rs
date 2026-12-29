//! A mesh somebody else built (a kit's `mesh_packet.rs` reply), with a list
//! of which old point and polygon each of its elements came from.
//!
//! `rebuilt.rs` is for Operandi's own tools, which know a donor for every
//! corner and refuse what they can't place. A kit may add, drop, weld and
//! reorder anything, so here an element with no source is simply new:
//!
//! * A point takes every record of its source point.
//! * A polygon takes its source polygon's tags, sets and labels. A corner
//!   takes the records of the corner of that polygon that sits on the same
//!   source point; a corner on any other point has none.
//! * An edge takes the crease and edge sets of the old edge between its two
//!   source points.
//! * A record that names one element (a UV assignment's id) stays with the
//!   first one that has it.
use crate::topology::edge_key;
use crate::{Face, Mesh, MeshAttributes, NormalRow, TypedMap};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A point, polygon or corner with no source.
const NEW: u32 = u32::MAX;

type Rows<T> = Vec<Vec<Option<T>>>;

/// Where each element of a new mesh came from.
pub(crate) struct Lineage {
    /// The old point of each new one.
    points: Vec<Option<u32>>,
    /// Every old point kept its number.
    same_points: bool,
    /// The old polygon of each new one.
    polygons: Vec<Option<u32>>,
    /// Per polygon, which corner of its source each corner is ([`NEW`] for
    /// none); empty for a polygon with no source.
    corners: Vec<Vec<u32>>,
}

impl Lineage {
    /// `points` and `polygons` name elements of `source`. With no
    /// `polygons`, a new polygon comes from the old one that goes round the
    /// same points in the same direction.
    pub(crate) fn new(
        source: &Mesh,
        points: Vec<Option<u32>>,
        polygons: Option<Vec<Option<u32>>>,
        loops: &[Vec<u32>],
    ) -> Self {
        let old = source.vertices.len();
        let same_points = points.len() >= old
            && points
                .iter()
                .enumerate()
                .all(|(i, &p)| p == (i < old).then_some(i as u32));
        let polygons = polygons.unwrap_or_else(|| matched(source, &points, loops));
        let corners = loops
            .iter()
            .zip(&polygons)
            .map(|(corners, polygon)| {
                polygon.map_or_else(Vec::new, |polygon| {
                    let old = &source.faces[polygon as usize].vertices;
                    corners
                        .iter()
                        .enumerate()
                        .map(|(c, &p)| corner_of(old, c, points[p as usize]))
                        .collect()
                })
            })
            .collect();
        Self {
            points,
            same_points,
            polygons,
            corners,
        }
    }

    /// The old polygon that new polygon `f` came from.
    pub(crate) fn polygon(&self, f: usize) -> Option<usize> {
        self.polygons[f].map(|old| old as usize)
    }

    /// New points whose source is in `set`, in order.
    pub(crate) fn points_from(&self, set: &BTreeSet<u32>) -> Vec<u32> {
        (0..self.points.len() as u32)
            .filter(|&p| self.points[p as usize].is_some_and(|old| set.contains(&old)))
            .collect()
    }

    /// The old edge, or gap, between the sources of an edge's two points.
    pub(crate) fn edge(&self, (a, b): (u32, u32)) -> Option<(u32, u32)> {
        Some(edge_key(self.points[a as usize]?, self.points[b as usize]?))
    }

    /// Whether nothing came from the old mesh.
    pub(crate) fn unrelated(&self) -> bool {
        self.points.iter().all(Option::is_none) && self.polygons.iter().all(Option::is_none)
    }

    fn point_map<T: Clone>(&self, map: &BTreeMap<u32, T>) -> BTreeMap<u32, T> {
        if self.same_points || map.is_empty() {
            return map.clone();
        }
        // Looked up once per point, so by position rather than by search.
        let last = map.keys().next_back().map_or(0, |&p| p as usize + 1);
        let mut values = vec![None; last];
        for (&p, value) in map {
            values[p as usize] = Some(value);
        }
        self.points
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let value = values.get((*p)? as usize).copied().flatten()?;
                Some((i as u32, value.clone()))
            })
            .collect()
    }

    fn point_maps<T: Clone>(
        &self,
        maps: &BTreeMap<String, BTreeMap<u32, T>>,
    ) -> BTreeMap<String, BTreeMap<u32, T>> {
        maps.iter()
            .map(|(name, map)| (name.clone(), self.point_map(map)))
            .collect()
    }

    fn rows<T: Clone>(&self, rows: &Rows<T>, loops: &[Vec<u32>]) -> Rows<T> {
        (0..loops.len())
            .map(|f| match self.polygon(f) {
                None => vec![None; loops[f].len()],
                Some(old) => self.corners[f]
                    .iter()
                    .map(|&c| rows.get(old)?.get(c as usize)?.clone())
                    .collect(),
            })
            .collect()
    }

    fn row_maps<T: Clone>(
        &self,
        maps: &BTreeMap<String, Rows<T>>,
        loops: &[Vec<u32>],
    ) -> BTreeMap<String, Rows<T>> {
        maps.iter()
            .map(|(name, rows)| (name.clone(), self.rows(rows, loops)))
            .collect()
    }

    /// New polygons whose source is in `set`.
    pub(crate) fn polygon_set(&self, set: &BTreeSet<u32>) -> BTreeSet<u32> {
        self.polygons
            .iter()
            .enumerate()
            .filter(|(_, old)| old.is_some_and(|old| set.contains(&old)))
            .map(|(f, _)| f as u32)
            .collect()
    }

    /// A per-polygon list; an empty one stays empty.
    fn per_polygon<T: Clone>(&self, items: &[T], new: &T) -> Vec<T> {
        if items.is_empty() {
            return Vec::new();
        }
        (0..self.polygons.len())
            .map(|f| match self.polygon(f) {
                Some(old) => items[old].clone(),
                None => new.clone(),
            })
            .collect()
    }

    /// The new edges that lie on an old edge: (new, old).
    fn edges(&self, mesh: &Mesh) -> Vec<((u32, u32), (u32, u32))> {
        mesh.edges()
            .into_iter()
            .filter_map(|(a, b)| {
                let old = edge_key(self.points[a as usize]?, self.points[b as usize]?);
                Some(((a, b), old))
            })
            .collect()
    }
}

/// The corner of the old polygon `old` on point `source`: corner `c` first,
/// which it is when the polygon didn't change.
fn corner_of(old: &[u32], c: usize, source: Option<u32>) -> u32 {
    let Some(source) = source else {
        return NEW;
    };
    if old.get(c) == Some(&source) {
        return c as u32;
    }
    old.iter()
        .position(|&p| p == source)
        .map_or(NEW, |c| c as u32)
}

/// Each new polygon's old one, found by its loop of source points.
fn matched(source: &Mesh, points: &[Option<u32>], loops: &[Vec<u32>]) -> Vec<Option<u32>> {
    // Most kits leave most polygons where they were, so the search table is
    // made only when one moved.
    let mut table: Option<HashMap<Vec<u32>, u32>> = None;
    loops
        .iter()
        .enumerate()
        .map(|(f, corners)| {
            let loop_: Vec<u32> = corners
                .iter()
                .map(|&p| points[p as usize])
                .collect::<Option<_>>()?;
            if source.faces.get(f).is_some_and(|old| old.vertices == loop_) {
                return Some(f as u32);
            }
            table
                .get_or_insert_with(|| {
                    let mut table = HashMap::with_capacity(source.faces.len());
                    for (f, face) in source.faces.iter().enumerate() {
                        table.entry(from_lowest(&face.vertices)).or_insert(f as u32);
                    }
                    table
                })
                .get(&from_lowest(&loop_))
                .copied()
        })
        .collect()
}

/// The same loop started at its lowest point.
fn from_lowest(corners: &[u32]) -> Vec<u32> {
    let mut out = corners.to_vec();
    let lowest = (0..out.len()).min_by_key(|&c| out[c]).unwrap_or(0);
    out.rotate_left(lowest);
    out
}

/// The mesh of `vertices` and `loops`, with `source`'s data carried along
/// `lineage`. A polygon with no source gets `new`'s tags. Finish with
/// [`carry_edges_and_flags`].
pub(crate) fn sourced(
    source: &Mesh,
    vertices: Vec<DVec3>,
    loops: Vec<Vec<u32>>,
    lineage: &Lineage,
    new: &Face,
) -> Mesh {
    let uv_maps = if lineage.unrelated() {
        BTreeMap::new()
    } else {
        lineage.row_maps(&source.uv_maps, &loops)
    };
    let attributes = if lineage.unrelated() {
        MeshAttributes::default()
    } else {
        carried(source, lineage, &loops)
    };
    let faces: Vec<Face> = loops
        .into_iter()
        .enumerate()
        .map(|(f, vertices)| match lineage.polygon(f) {
            Some(old) => carried_face(&source.faces[old], vertices, &lineage.corners[f]),
            None => Face {
                vertices,
                ..new.clone()
            },
        })
        .collect();
    Mesh {
        attributes: crate::Shared::new(attributes),
        vertices,
        faces: crate::Shared::new(faces),
        uv_maps: crate::Shared::new(uv_maps),
    }
}

/// The data that depends on what kind of polygon each one is, so it comes
/// after [`sourced`] and any change of kind: edge data (a line has other
/// edges than a face) and the flags of polygons with no area.
pub(crate) fn carry_edges_and_flags(source: &Mesh, lineage: &Lineage, out: &mut Mesh) {
    carry_edges(source, lineage, out);
    // A flag for a polygon with no area goes once it has one.
    let flat: BTreeSet<u32> = lineage
        .polygon_set(&source.attributes.degenerate_faces)
        .into_iter()
        .filter(|&f| out.normal(f as usize) == DVec3::ZERO)
        .collect();
    if !flat.is_empty() {
        out.attributes.degenerate_faces = flat;
    }
}

fn carried_face(old: &Face, vertices: Vec<u32>, corners: &[u32]) -> Face {
    let Face {
        vertices: _,
        uv,
        material,
        smooth,
        part,
        material_label,
    } = old;
    Face {
        vertices,
        // One value for every corner or none at all.
        uv: uv.as_ref().and_then(|uv| {
            corners
                .iter()
                .map(|&c| uv.get(c as usize).copied())
                .collect::<Option<Vec<DVec2>>>()
        }),
        material: *material,
        smooth: *smooth,
        part: *part,
        material_label: *material_label,
    }
}

/// Every attribute but the ones [`carry_edges_and_flags`] does, field by
/// field.
fn carried(source: &Mesh, lineage: &Lineage, loops: &[Vec<u32>]) -> MeshAttributes {
    let MeshAttributes {
        typed_maps,
        vertex_sets,
        polygon_sets,
        // `carry_edges_and_flags`.
        edge_sets: _,
        creases: _,
        vertex_weights,
        set_groups,
        point_uvs,
        corner_weights,
        corner_colors,
        // Edges with more than two polygons, recorded for one exact set of
        // polygons. `Mesh::validate` refuses a new one like it.
        extrude_edge_uses: _,
        relative_morphs,
        absolute_morphs,
        rgba_colors,
        smoothing_labels,
        representations,
        uv_records,
        normal_map_order,
        corner_normals,
        point_weights,
        point_colors,
        // `carry_edges_and_flags`.
        degenerate_faces: _,
        // The sketch's nodes name the polygons it made.
        solid_sketch: _,
        current_uv_map,
        map_order,
    } = &*source.attributes;
    MeshAttributes {
        typed_maps: typed_maps
            .iter()
            .map(|(name, map)| (name.clone(), carried_typed_map(map, lineage, loops)))
            .collect(),
        vertex_sets: vertex_sets
            .iter()
            .map(|(name, set)| (name.clone(), carried_points(set, lineage)))
            .collect(),
        polygon_sets: polygon_sets
            .iter()
            .map(|(name, set)| (name.clone(), lineage.polygon_set(set)))
            .collect(),
        edge_sets: BTreeMap::new(),
        creases: Vec::new(),
        vertex_weights: lineage.point_map(vertex_weights),
        set_groups: set_groups.clone(),
        point_uvs: lineage.point_maps(point_uvs),
        corner_weights: lineage.row_maps(corner_weights, loops),
        corner_colors: lineage.row_maps(corner_colors, loops),
        extrude_edge_uses: BTreeMap::new(),
        relative_morphs: lineage.point_maps(relative_morphs),
        absolute_morphs: absolute_morphs.clone(),
        rgba_colors: rgba_colors.clone(),
        smoothing_labels: lineage.per_polygon(smoothing_labels, &None),
        representations: lineage.per_polygon(representations, &crate::PolygonRepresentation::Face),
        uv_records: uv_records
            .iter()
            .map(|(name, rows)| (name.clone(), carried_records(rows, lineage, loops)))
            .collect(),
        normal_map_order: normal_map_order.clone(),
        corner_normals: corner_normals
            .iter()
            .map(|(name, rows)| (name.clone(), carried_normals(rows, lineage, loops)))
            .collect(),
        point_weights: lineage.point_maps(point_weights),
        point_colors: lineage.point_maps(point_colors),
        degenerate_faces: BTreeSet::new(),
        solid_sketch: None,
        current_uv_map: current_uv_map.clone(),
        map_order: map_order.clone(),
    }
}

fn carried_points(set: &BTreeSet<u32>, lineage: &Lineage) -> BTreeSet<u32> {
    if lineage.same_points {
        return set.clone();
    }
    lineage
        .points
        .iter()
        .enumerate()
        .filter(|(_, old)| old.is_some_and(|old| set.contains(&old)))
        .map(|(i, _)| i as u32)
        .collect()
}

fn carried_typed_map(map: &TypedMap, lineage: &Lineage, loops: &[Vec<u32>]) -> TypedMap {
    let TypedMap {
        kind,
        dimension,
        zero_default,
        points,
        corners,
    } = map;
    TypedMap {
        kind: kind.clone(),
        dimension: *dimension,
        zero_default: *zero_default,
        points: lineage.point_map(points),
        corners: if corners.is_empty() {
            Vec::new()
        } else {
            lineage.rows(corners, loops)
        },
    }
}

/// UV assignment ids. One id names one point's value, so when an old point
/// became several the first keeps it.
fn carried_records(rows: &Rows<u32>, lineage: &Lineage, loops: &[Vec<u32>]) -> Rows<u32> {
    let mut out = lineage.rows(rows, loops);
    let mut owner = HashMap::new();
    for (row, corners) in out.iter_mut().zip(loops) {
        for (id, &point) in row.iter_mut().zip(corners) {
            if let Some(record) = *id
                && *owner.entry(record).or_insert(point) != point
            {
                *id = None;
            }
        }
    }
    out
}

fn carried_normals(rows: &[NormalRow], lineage: &Lineage, loops: &[Vec<u32>]) -> Vec<NormalRow> {
    loops
        .iter()
        .enumerate()
        .map(|(f, corners)| {
            let mut row = NormalRow::absent(corners.len());
            if let Some(old) = lineage.polygon(f).and_then(|old| rows.get(old)) {
                for (normal, &c) in row.iter_mut().zip(&lineage.corners[f]) {
                    if let Some(&kept) = old.get(c as usize) {
                        *normal = kept;
                    }
                }
            }
            row
        })
        .collect()
}

/// Creases and edge sets.
fn carry_edges(source: &Mesh, lineage: &Lineage, out: &mut Mesh) {
    let old = &source.attributes;
    if (old.creases.is_empty() && old.edge_sets.is_empty()) || lineage.unrelated() {
        return;
    }
    let edges = lineage.edges(out);
    let weights: HashMap<(u32, u32), f64> = old
        .creases
        .iter()
        .map(|c| (edge_key(c.a, c.b), c.weight))
        .collect();
    out.attributes.creases = edges
        .iter()
        .filter_map(|(new, old)| {
            let &weight = weights.get(old)?;
            Some(crate::MeshCrease {
                a: new.0,
                b: new.1,
                weight,
            })
        })
        .collect();
    out.attributes.edge_sets = old
        .edge_sets
        .iter()
        .map(|(name, set)| {
            let set = edges
                .iter()
                .filter(|(_, old)| set.contains(old))
                .map(|(new, _)| *new)
                .collect();
            (name.clone(), set)
        })
        .collect();
}
