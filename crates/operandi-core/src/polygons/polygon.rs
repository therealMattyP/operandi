//! M17: independently implemented boundary-region edits (legacy polygon
//! Bevel/Extrude and `cap_edit`; filed with the polygon tools, not the mesh). Face IDs and corner
//! ownership survive source replacement; triangulation never enters topology.
use crate::polygons::bevel_hinge::Hinges;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Per-operation allocation guards, not reference-product limits. Existing mesh
/// limits still apply. Bounds are checked before allocating generated geometry.
const GENERATED_VERTICES: usize = 1_000_000;
const GENERATED_FACES: usize = 1_000_000;
/// Marks a polygon outside every region in `polygon_regions_with`.
const NO_REGION: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub enum PolygonEdit {
    Bevel {
        shift: f64,
        inset: f64,
        grouped: bool,
    },
    Extrude {
        extent: DVec3,
        sides: u32,
    },
}
#[derive(Clone, Copy)]
pub(crate) struct Boundary {
    pub(crate) face: usize,
    pub(crate) corner: usize,
    pub(crate) a: u32,
    pub(crate) b: u32,
}
pub(crate) struct Region {
    pub(crate) faces: Vec<usize>,
    pub(crate) vertices: BTreeSet<u32>,
    pub(crate) boundary: Vec<Boundary>,
    /// Where the region folds round an edge three polygons share.
    pub(crate) hinges: Hinges,
}

impl Mesh {
    pub(crate) fn polygon_regions(&self, selected: &[u32], grouped: bool) -> Result<Vec<Region>> {
        self.polygon_regions_with(selected, grouped, false)
    }
    /// As [`Mesh::polygon_regions`], with Polygon Bevel's two allowances.
    /// A grouped region may be a whole closed surface with no border
    /// (GitHub #85): it has no walls to build and only shifts. And grouped
    /// regions may touch at only a corner point (PB-CT-01): they stay
    /// separate regions, as with Group Polygons off.
    pub(crate) fn polygon_regions_allowing_closed(
        &self,
        selected: &[u32],
        grouped: bool,
    ) -> Result<Vec<Region>> {
        self.polygon_regions_with(selected, grouped, true)
    }
    fn polygon_regions_with(
        &self,
        selected: &[u32],
        grouped: bool,
        for_bevel: bool,
    ) -> Result<Vec<Region>> {
        self.validate()?;
        self.require_no_curves_in(selected)?;
        if selected.is_empty() {
            return Err("Select one or more polygons explicitly in Polygon mode".into());
        }
        let selection: BTreeSet<_> = selected.iter().copied().collect();
        if selection.len() != selected.len() {
            return Err("Duplicate selected polygon".into());
        }
        // Looked up by key only (the regions below don't depend on the
        // order the edges are walked in), so a hash map does.
        let mut edges: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
        for &fi in selected {
            let f = self
                .faces
                .get(fi as usize)
                .ok_or("Invalid selected polygon")?;
            self.surface_triangles(fi as usize)
                .map_err(|e| format!("Polygon {fi}: {e}"))?;
            for (ci, &a) in f.vertices.iter().enumerate() {
                let b = f.vertices[(ci + 1) % f.vertices.len()];
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((fi as usize, ci));
            }
        }
        let hinges = if grouped && for_bevel {
            Hinges::find(self, &edges)?
        } else {
            BTreeMap::new()
        };
        // Only grouped regions grow across shared edges.
        let mut adjacency: HashMap<usize, Vec<usize>> = HashMap::new();
        for uses in edges.values().filter(|_| grouped) {
            for pair in uses.windows(2) {
                adjacency.entry(pair[0].0).or_default().push(pair[1].0);
                adjacency.entry(pair[1].0).or_default().push(pair[0].0);
            }
        }
        // Which region each selected polygon is in, numbered in the order
        // the selection first reaches them. One pass over the selection
        // then lists every region's polygons in the selection's order
        // (a walk of the whole selection per region is quadratic when
        // each polygon is its own region).
        let mut region_of: Vec<u32> = vec![NO_REGION; self.faces.len()];
        let mut count = 0u32;
        for &start in selected {
            if region_of[start as usize] != NO_REGION {
                continue;
            }
            region_of[start as usize] = count;
            let mut stack = vec![start as usize];
            if grouped {
                while let Some(f) = stack.pop() {
                    for &next in adjacency.get(&f).into_iter().flatten() {
                        if region_of[next] == NO_REGION {
                            region_of[next] = count;
                            stack.push(next);
                        }
                    }
                }
            }
            count += 1;
        }
        let mut region_faces: Vec<Vec<usize>> = vec![Vec::new(); count as usize];
        for &f in selected {
            region_faces[region_of[f as usize] as usize].push(f as usize);
        }
        let mut regions = Vec::new();
        let mut region_vertices: BTreeSet<u32> = BTreeSet::new();
        for (region, faces) in region_faces.into_iter().enumerate() {
            let in_region = |f: &usize| region_of[*f] == region as u32;
            let vertices: BTreeSet<_> = faces
                .iter()
                .flat_map(|&f| self.faces[f].vertices.iter().copied())
                .collect();
            // PB-CT-01: Polygon Bevel takes regions that touch at only a
            // corner point and bevels each on its own.
            if grouped && !for_bevel && vertices.iter().any(|v| region_vertices.contains(v)) {
                return Err(
                    "Selected islands touch only at a vertex; choose separate valid regions".into(),
                );
            }
            region_vertices.extend(&vertices);
            let mut boundary = Vec::new();
            for &fi in &faces {
                let f = &self.faces[fi];
                for (ci, &a) in f.vertices.iter().enumerate() {
                    let b = f.vertices[(ci + 1) % f.vertices.len()];
                    if edges[&(a.min(b), a.max(b))]
                        .iter()
                        .filter(|(f, _)| in_region(f))
                        .count()
                        == 1
                    {
                        boundary.push(Boundary {
                            face: fi,
                            corner: ci,
                            a,
                            b,
                        });
                    }
                }
            }
            let hinges = Hinges::of_region(&hinges, in_region);
            let mut incoming = BTreeSet::new();
            let mut outgoing = BTreeSet::new();
            // The outline branches at a hinge's ends.
            let hinge = |v: u32| hinges.points.contains(&v);
            for e in &boundary {
                if (!incoming.insert(e.b) && !hinge(e.b)) || (!outgoing.insert(e.a) && !hinge(e.a))
                {
                    return Err(
                        "Branched/nonmanifold selected boundary; select a simple region".into(),
                    );
                }
            }
            incoming.extend(&hinges.points);
            outgoing.extend(&hinges.points);
            let closed_ok = for_bevel && grouped && boundary.is_empty() && faces.len() > 1;
            if incoming != outgoing || (boundary.is_empty() && !closed_ok) {
                return Err("Selected region needs closed, unbranched boundary loops".into());
            }
            regions.push(Region {
                faces,
                vertices,
                boundary,
                hinges,
            });
        }
        Ok(regions)
    }

    pub fn validate_polygon_selection(&self, selected: &[u32], grouped: bool) -> Result<()> {
        self.require_no_curves_in(selected)?;
        self.polygon_regions(selected, grouped).map(|_| ())
    }
    /// Polygon Bevel's check: as `validate_polygon_selection`, and a whole
    /// closed surface grouped as one region is fine (GitHub #85).
    pub fn validate_bevel_selection(&self, selected: &[u32], grouped: bool) -> Result<()> {
        self.require_no_curves_in(selected)?;
        self.polygon_regions_allowing_closed(selected, grouped)
            .map(|_| ())
    }

    pub fn edit_polygons(&self, selected: &[u32], edit: PolygonEdit) -> Result<Self> {
        self.require_no_curves_in(selected)?;
        if let PolygonEdit::Bevel {
            shift,
            inset,
            grouped,
        } = edit
        {
            return crate::bevel_geometry(
                self,
                selected,
                shift,
                inset,
                grouped,
                &crate::BevelOptions::default(),
                None,
            )
            .map(|r| r.mesh);
        }

        if self.attributes.has_typed_data() {
            return Err("This tool cannot yet remap typed maps/named sets; source retained".into());
        }
        self.require_disjoint_exception_component(selected)?;
        if !self.attributes.point_uvs.is_empty()
            || !self.attributes.corner_weights.is_empty()
            || !self.attributes.corner_colors.is_empty()
        {
            return Err("Bevel on extended Extrude attributes is outside its current remapping domain; source retained".into());
        }
        if !self.attributes.smoothing_labels.is_empty() {
            return Err(
                "Bevel/Extrude remapping of smoothing groups is not implemented; source retained"
                    .into(),
            );
        }

        let PolygonEdit::Extrude { extent, sides } = edit else {
            return Err("Invalid legacy polygon operation".into());
        };
        self.extrude_polygon_regions(selected, extent, sides)
    }

    /// Legacy Extrude: each selected region moves by `extent`, joined to
    /// where it was by `sides` rings of walls.
    fn extrude_polygon_regions(&self, selected: &[u32], extent: DVec3, sides: u32) -> Result<Self> {
        if !extent.is_finite() || sides == 0 {
            return Err("Extent must be finite; Sides must be a positive integer".into());
        }
        let neutral = extent == DVec3::ZERO;
        let sides = sides as usize;
        let regions = self.polygon_regions(selected, true)?;
        self.check_extrude_budget(&regions, sides)?;
        if neutral {
            return Ok(self.clone());
        }
        let mut out = self.clone();
        for region in regions {
            self.extrude_region(&mut out, &region, extent, sides)?;
        }
        // Walls must have area; degenerate tangential extrusion is refused.
        for fi in self.faces.len()..out.faces.len() {
            out.surface_triangles(fi)
                .map_err(|e| format!("Invalid wall: {e}; change displacement"))?;
        }
        out.validate()?;
        Ok(out)
    }

    /// Refuses an Extrude whose new points, walls or wall corners would
    /// pass the allocation guards, before anything is allocated.
    fn check_extrude_budget(&self, regions: &[Region], sides: usize) -> Result<()> {
        let mut generated_vertices = 0usize;
        let mut generated_faces = 0usize;
        for region in regions {
            generated_faces = generated_faces
                .checked_add(
                    region
                        .boundary
                        .len()
                        .checked_mul(sides)
                        .ok_or("Wall budget")?,
                )
                .ok_or("Wall budget")?;
            generated_vertices = generated_vertices
                .checked_add(region.vertices.len())
                .and_then(|n| n.checked_add(region.boundary.len().checked_mul(sides - 1)?))
                .ok_or("Vertex budget")?;
        }
        if generated_faces
            .saturating_mul(4)
            .saturating_mul(self.uv_maps.len() + 1)
            > 8_000_000
        {
            return Err("Generated corner attributes exceed 8,000,000-entry budget; reduce Sides/selection/maps".into());
        }
        if generated_vertices > GENERATED_VERTICES
            || generated_faces > GENERATED_FACES
            || self.vertices.len().saturating_add(generated_vertices) > crate::MAX_MESH_ELEMENTS
            || self.faces.len().saturating_add(generated_faces) > crate::MAX_MESH_ELEMENTS
        {
            return Err("Polygon operation exceeds 1,000,000 generated vertices/faces or mesh budget; reduce Sides/selection".into());
        }
        Ok(())
    }

    /// Extrudes one region into `out`: rings of walls along its boundary,
    /// then the region's own polygons become the moved cap.
    fn extrude_region(
        &self,
        out: &mut Self,
        region: &Region,
        extent: DVec3,
        sides: usize,
    ) -> Result<()> {
        let boundary_vertices: BTreeSet<_> = region.boundary.iter().map(|e| e.a).collect();
        let interior_vertices: BTreeSet<_> = region
            .vertices
            .difference(&boundary_vertices)
            .copied()
            .collect();
        if !interior_vertices.is_empty() {
            let members: BTreeSet<_> = region.faces.iter().copied().collect();
            if self.faces.iter().enumerate().any(|(fi, f)| {
                !members.contains(&fi) && f.vertices.iter().any(|v| interior_vertices.contains(v))
            }) {
                return Err(
                    "Nonmanifold selected interior vertex touches an unselected face".into(),
                );
            }
        }
        let mut cap_positions = BTreeMap::new();
        for &v in &region.vertices {
            cap_positions.insert(v, self.vertices[v as usize] + extent);
        }
        let mut previous: BTreeMap<u32, u32> = region.vertices.iter().map(|&v| (v, v)).collect();
        for level in 1..=sides {
            let final_level = level == sides;
            let vertices: BTreeSet<_> = if final_level {
                region.vertices.clone()
            } else {
                region.boundary.iter().map(|e| e.a).collect()
            };
            let mut current = BTreeMap::new();
            for v in vertices {
                let source = self.vertices[v as usize];
                let position = if final_level {
                    cap_positions[&v]
                } else {
                    source + (cap_positions[&v] - source) * (level as f64 / sides as f64)
                };
                let interior = final_level && interior_vertices.contains(&v);
                let id = if interior {
                    // All faces incident to an interior vertex must belong to
                    // this region. Reuse its identity rather than leaving a
                    // persistent orphan/ghost pick at the old position.
                    out.vertices[v as usize] = position;
                    v
                } else {
                    let id =
                        u32::try_from(out.vertices.len()).map_err(|_| "Vertex identity budget")?;
                    out.vertices.push(position);
                    // MRF-40: a copied point keeps its source's morph values.
                    for map in out.attributes.relative_morphs.values_mut() {
                        if let Some(&value) = map.get(&v) {
                            map.insert(id, value);
                        }
                    }
                    id
                };
                current.insert(v, id);
            }
            self.push_extrude_walls(out, region, &previous, &current);
            if final_level {
                for &fi in &region.faces {
                    out.faces[fi].vertices =
                        self.faces[fi].vertices.iter().map(|v| current[v]).collect();
                    out.surface_triangles(fi)
                        .map_err(|e| format!("Invalid cap: {e}; reduce displacement"))?;
                }
            }
            previous = current;
        }
        Ok(())
    }

    /// One ring of walls between the `previous` and `current` copies of a
    /// region's boundary, with the source polygon's UVs on each wall.
    fn push_extrude_walls(
        &self,
        out: &mut Self,
        region: &Region,
        previous: &BTreeMap<u32, u32>,
        current: &BTreeMap<u32, u32>,
    ) {
        for e in &region.boundary {
            let source = &self.faces[e.face];
            let i = e.corner;
            let j = (i + 1) % source.vertices.len();
            let mut wall = source.clone();
            wall.vertices = vec![previous[&e.a], previous[&e.b], current[&e.b], current[&e.a]];
            wall.uv = source.uv.as_ref().map(|u| vec![u[i], u[j], u[j], u[i]]);
            out.faces.push(wall);
            for values in out.uv_maps.values_mut() {
                let u = &values[e.face];
                let wall = vec![u[i], u[j], u[j], u[i]];
                values.push(wall);
            }
        }
    }
}

/// Stop Before Fold's test for one polygon ring (Inset and Bevel, an
/// optional guard; without it an Inset past the centre is kept as asked,
/// PB-C-01/04). True when `moved` has turned over against `original` in the
/// plane of `normal`: its area changed sign, a corner that turned one way
/// now turns the other, an edge shrank to nothing or runs backwards, or (rings of up to 64
/// corners) two of its edges cross.
pub(crate) fn ring_folds(original: &[DVec3], moved: &[DVec3], normal: DVec3) -> bool {
    let n = original.len();
    if n < 3 || moved.len() != n {
        return false;
    }
    let span = (0..n)
        .map(|i| original[i].distance(original[(i + 1) % n]))
        .fold(0., f64::max);
    if span <= 0. {
        return false;
    }
    let eps = span * 1e-9;
    let turn = |r: &[DVec3], i: usize| {
        let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
        (b - a).cross(c - b).dot(normal)
    };
    let area = |r: &[DVec3]| {
        (1..n - 1)
            .map(|i| (r[i] - r[0]).cross(r[i + 1] - r[0]).dot(normal))
            .sum::<f64>()
    };
    let before = area(original);
    if before.abs() > eps * span && area(moved) * before.signum() <= 0. {
        return true;
    }
    for i in 0..n {
        let j = (i + 1) % n;
        // An edge that shrank to nothing or now runs backwards: the copy
        // has passed through itself (a square inset past its middle is
        // turned half round, not inside out).
        let (was, now) = (original[j] - original[i], moved[j] - moved[i]);
        // Kept well above the zero-length edge test (Mesh::surface_triangles).
        if now.length() < span * 1e-5 || now.dot(was) <= 0. {
            return true;
        }
        // A straight corner (points along an edge) has no turn to lose.
        let t0 = turn(original, i);
        if t0.abs() > eps * span && turn(moved, i) * t0.signum() <= 0. {
            return true;
        }
    }
    if n <= 64 {
        let flat = |p: DVec3| p - normal * p.dot(normal);
        let side = |a: DVec3, b: DVec3, c: DVec3| (b - a).cross(c - a).dot(normal);
        for i in 0..n {
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (a, b) = (flat(moved[i]), flat(moved[(i + 1) % n]));
                let (c, d) = (flat(moved[j]), flat(moved[(j + 1) % n]));
                if side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0. {
                    return true;
                }
            }
        }
    }
    false
}

/// Stop Before Fold: the largest share of the asked move (0..=1) that
/// `folds` still accepts, found by halving. 1 when the whole move is fine
/// or when even the start fails (nothing to protect).
pub(crate) fn fold_free_share(folds: impl Fn(f64) -> bool) -> f64 {
    if !folds(1.) || folds(0.) {
        return 1.;
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if folds(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    lo
}

pub(crate) fn validate_cap_edges(
    mesh: &Mesh,
    region: &Region,
    cap: &BTreeMap<u32, DVec3>,
    normal: DVec3,
    span: f64,
) -> Result<()> {
    let cap: BTreeMap<_, _> = cap
        .iter()
        .map(|(&v, &p)| (v, p - normal * p.dot(normal)))
        .collect();
    let mut edges = BTreeSet::new();
    for &f in &region.faces {
        let vs = &mesh.faces[f].vertices;
        for i in 0..vs.len() {
            let (a, b) = (vs[i], vs[(i + 1) % vs.len()]);
            edges.insert((a.min(b), a.max(b)));
        }
    }
    let edges: Vec<_> = edges.into_iter().collect();
    let eps = span * span * 1e-12;
    let reach = DVec3::splat(span * 1e-12);
    let crosses = |i: usize, j: usize| {
        let ((a, b), (c, d)) = (edges[i], edges[j]);
        if [a, b].contains(&c) || [a, b].contains(&d) {
            return false;
        }
        let (pa, pb, pc, pd) = (cap[&a], cap[&b], cap[&c], cap[&d]);
        let cross = |a: DVec3, b: DVec3, c: DVec3| (b - a).cross(c - a).dot(normal);
        cross(pa, pb, pc) * cross(pa, pb, pd) <= eps * eps
            && cross(pc, pd, pa) * cross(pc, pd, pb) <= eps * eps
            && pa.min(pb).cmple(pc.max(pd) + reach).all()
            && pc.min(pd).cmple(pa.max(pb) + reach).all()
    };
    // Two edges can only cross where their boxes overlap, so each edge is
    // tested against the edges sharing a grid cell with it, not against
    // every other edge (that was quadratic, and refused past 16 million
    // pairs).
    let boxes: Vec<(DVec3, DVec3)> = edges
        .iter()
        .map(|&(a, b)| (cap[&a].min(cap[&b]) - reach, cap[&a].max(cap[&b]) + reach))
        .collect();
    if any_overlapping_boxes(&boxes, crosses) {
        return Err(
            "Inset crosses cap edges or hole boundaries; reduce its magnitude (M17-Q04)".into(),
        );
    }
    Ok(())
}

/// An edge whose box spans more grid cells than this is kept out of the
/// grid and tested against every edge: one long edge among short ones
/// must not fill thousands of cells.
const MOST_CELLS_A_BOX: i64 = 64;

/// Whether `test(i, j)` holds for any two different boxes `(low, high)`
/// that overlap or touch. It may be asked about a pair more than once, in
/// either order, and about some pairs that don't overlap (boxes sharing a
/// grid cell). A box that isn't finite is tested against every other.
fn any_overlapping_boxes(
    boxes: &[(DVec3, DVec3)],
    mut test: impl FnMut(usize, usize) -> bool,
) -> bool {
    let finite = |b: &(DVec3, DVec3)| b.0.is_finite() && b.1.is_finite();
    let mut low = DVec3::INFINITY;
    let (mut sum, mut count) = (0., 0usize);
    for b in boxes.iter().filter(|b| finite(b)) {
        low = low.min(b.0);
        sum += (b.1 - b.0).max_element();
        count += 1;
    }
    // Cells about as wide as an average box, so a cell holds few of them.
    let size = if count > 0 { sum / count as f64 } else { 0. };
    let gridded = size > 0. && size.is_finite();
    let cell = |p: DVec3| ((p - low) / size).floor().to_array().map(|x| x as i64);
    let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut wide = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        if !gridded || !finite(b) {
            wide.push(i);
            continue;
        }
        let (from, to) = (cell(b.0), cell(b.1));
        let spans = (0..3).fold(1i64, |n, k| n.saturating_mul(to[k] - from[k] + 1));
        if spans > MOST_CELLS_A_BOX {
            wide.push(i);
            continue;
        }
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                for z in from[2]..=to[2] {
                    cells.entry([x, y, z]).or_default().push(i);
                }
            }
        }
    }
    for together in cells.values() {
        for (k, &i) in together.iter().enumerate() {
            if together[k + 1..].iter().any(|&j| test(i, j)) {
                return true;
            }
        }
    }
    wide.iter()
        .any(|&i| (0..boxes.len()).any(|j| j != i && test(i, j)))
}

#[cfg(test)]
mod box_tests {
    use super::*;

    /// Every overlapping pair is asked about, whatever the mix of sizes.
    #[test]
    fn no_overlapping_pair_is_missed() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 1_000) as f64 / 100.
        };
        let mut boxes: Vec<(DVec3, DVec3)> = (0..300)
            .map(|k| {
                let low = DVec3::new(next(), next(), 0.);
                // Mostly small boxes, a few long ones, one not finite.
                let side = if k % 50 == 0 { 8. } else { 0.3 };
                (low, low + DVec3::new(next() * side / 10., side, 0.))
            })
            .collect();
        boxes.push((DVec3::NAN, DVec3::ONE));
        let mut asked = BTreeSet::new();
        assert!(!any_overlapping_boxes(&boxes, |i, j| {
            assert_ne!(i, j);
            asked.insert((i.min(j), i.max(j)));
            false
        }));
        for (i, a) in boxes.iter().enumerate() {
            for (j, b) in boxes.iter().enumerate().skip(i + 1) {
                if a.0.cmple(b.1).all() && b.0.cmple(a.1).all() {
                    assert!(asked.contains(&(i, j)), "missed boxes {i} and {j}");
                }
            }
        }
        // Far fewer questions than every pair.
        assert!(
            asked.len() < boxes.len() * boxes.len() / 8,
            "{}",
            asked.len()
        );
        assert!(any_overlapping_boxes(&boxes, |i, j| i + j > 0));
    }
}

impl Mesh {
    /// Compatibility entry point; source replacement now preserves arbitrary
    /// valid simple planar polygon boundaries, including concave n-gons.
    pub fn cap_edit(&self, face: usize, inset: f64, offset: DVec3) -> Result<Self> {
        // Legacy callers supply an explicit vector as well as a planar inset.
        let shifted = self.edit_polygons(
            &[u32::try_from(face).map_err(|_| "Face limit")?],
            PolygonEdit::Bevel {
                shift: 0.,
                inset,
                grouped: true,
            },
        )?;
        if offset == DVec3::ZERO {
            return Ok(shifted);
        }
        if !offset.is_finite() {
            return Err("Offset must be finite".into());
        }
        if inset == 0. {
            return self.edit_polygons(
                &[face as u32],
                PolygonEdit::Extrude {
                    extent: offset,
                    sides: 1,
                },
            );
        }
        let mut out = shifted;
        for &v in &out.faces[face].vertices {
            out.vertices[v as usize] += offset;
        }
        out.validate()?;
        Ok(out)
    }
}

#[cfg(test)]
mod region_order_tests {
    use super::*;
    use crate::Face;

    /// A flat `n` x `n` grid of quads.
    fn grid(n: u32) -> Mesh {
        let mut mesh = Mesh::default();
        for j in 0..=n {
            for i in 0..=n {
                mesh.vertices.push(DVec3::new(i as f64, 0., j as f64));
            }
        }
        for j in 0..n {
            for i in 0..n {
                let a = j * (n + 1) + i;
                mesh.faces.push(Face {
                    vertices: vec![a, a + n + 1, a + n + 2, a + 1],
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
        mesh
    }

    /// The regions the plain way: grow each from the first polygon of the
    /// selection not yet taken, across edges shared with other selected
    /// polygons, then list its polygons in the selection's order.
    fn plain(mesh: &Mesh, selected: &[u32], grouped: bool) -> Vec<Vec<usize>> {
        let shares_edge = |a: u32, b: u32| {
            let (a, b) = (
                &mesh.faces[a as usize].vertices,
                &mesh.faces[b as usize].vertices,
            );
            a.iter().filter(|v| b.contains(v)).count() == 2
        };
        let mut taken: Vec<u32> = Vec::new();
        let mut regions = Vec::new();
        for &start in selected {
            if taken.contains(&start) {
                continue;
            }
            let mut members = vec![start];
            let mut next = 0;
            while grouped && next < members.len() {
                let f = members[next];
                next += 1;
                for &g in selected {
                    if !members.contains(&g) && shares_edge(f, g) {
                        members.push(g);
                    }
                }
            }
            taken.extend(&members);
            regions.push(
                selected
                    .iter()
                    .filter(|f| members.contains(f))
                    .map(|&f| f as usize)
                    .collect(),
            );
        }
        regions
    }

    #[test]
    fn regions_keep_the_selection_order() {
        let mesh = grid(6);
        // Two islands and a lone polygon, picked out of order; an L that
        // touches itself only at a corner; everything, backwards.
        let selections: [Vec<u32>; 4] = [
            vec![14, 0, 35, 1, 7, 8, 13, 34],
            vec![21, 3, 9, 15, 20],
            vec![5, 10],
            (0..36).rev().collect(),
        ];
        for selected in &selections {
            for grouped in [false, true] {
                let faces: Vec<Vec<usize>> = mesh
                    .polygon_regions_allowing_closed(selected, grouped)
                    .unwrap()
                    .into_iter()
                    .map(|r| r.faces)
                    .collect();
                assert_eq!(
                    faces,
                    plain(&mesh, selected, grouped),
                    "{selected:?} {grouped}"
                );
            }
        }
    }
    /// The old fixed budget refused more than 100,000 selected corners
    /// (25,000 quads); the selection's size is no reason to refuse.
    #[test]
    fn a_selection_past_the_old_corner_budget_is_taken() {
        let side = 160;
        let mesh = grid(side);
        let selected: Vec<u32> = (0..side * side).collect();
        let regions = mesh.polygon_regions(&selected, false).unwrap();
        assert_eq!(regions.len(), selected.len());
        assert_eq!(mesh.polygon_regions(&selected, true).unwrap().len(), 1);
    }
}
