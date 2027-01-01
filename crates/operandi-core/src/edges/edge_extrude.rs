//! Edge Extrude (spec `extrude-2026-11-05`).
//!
//! Each selected edge is raised into a ridge. In every polygon on the edge,
//! the edge is replaced by a copy slid into that polygon by Width: each end
//! of the copy sits on the polygon's other edge at that corner, Width from
//! the corner. The original edge moves by Extrude along the normalized
//! average normal of its polygons and becomes the ridge; one quad per
//! polygon joins the slid copy to it. With nothing selected every edge is
//! processed; Width 0 changes nothing.
//!
//! Ends of the ridge:
//! * Where polygons without a selected edge meet the end (a cube corner),
//!   they take the slid end points in place of the corner, and one triangle
//!   per such polygon closes the gap to the ridge end (EE06). An edge there
//!   between two such polygons (a grid's interior end) slides too, so every
//!   one of them drops the corner (UVN-O-edge-extrude-cont). Where one
//!   still keeps the corner (it meets the mesh border there), a cap through
//!   the kept corner closes the gap instead (provisional).
//! * Where no such polygon is left (a mesh border), there is no cap and the
//!   original point is dropped.
//! * Connected selected edges in a line share their ridge point.
//!
//! Provisional readings (spec open questions):
//! * Border edges (one polygon) get one ridge quad, like one side of an
//!   interior edge (Q-EX-03, decided 2026-11-05: a proper ridge, not the
//!   reference's open cut).
//! * A polygon corner whose two edges are both selected moves to
//!   corner + Width along each of the two edges (the 2×2 grid's cross, EE07;
//!   other angles are Q-EX-05).
//! * Width reaching past a side edge is refused (Q-EX-04); edges with more
//!   than two polygons are refused (Q-EX-06).
//! * New polygons take their source polygon's tags (Q-EX-07); with Use
//!   Material only the ridge quads get the material (EE08).
//!
//! UV maps follow the shared rule in `corner_uv`: each new point's UV is
//! interpolated inside the polygon it serves. Meshes with other per-corner
//! data (corner weights, colours, normals, typed corner records) are
//! refused.
use crate::corner_uv::{UvRows, corner_uv, lerp, records_from_uvs};
use crate::edges::bad_edge_work::BadEdgeWork;
use crate::topology::edge_key;
use crate::{Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Where a new point comes from, for its UVs.
#[derive(Clone, Copy)]
enum Source {
    /// On edge `v`–`x`, a share `t` of the way from `v`.
    Slid { v: u32, x: u32, t: f64 },
    /// Corner `v` of polygon `face` moved `tu` toward `u` and `tx` toward `x`.
    Corner {
        face: usize,
        v: u32,
        u: u32,
        tu: f64,
        x: u32,
        tx: f64,
    },
    /// The ridge point standing on `v`.
    Ridge(u32),
}

fn push(out: &mut Mesh, sources: &mut BTreeMap<u32, Source>, q: DVec3, s: Source) -> Result<u32> {
    let i = u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
    out.vertices.push(q);
    sources.insert(i, s);
    Ok(i)
}

/// Extrude the selected edges of `mesh` by `extrude` with `width`. Returns
/// the mesh and the ridge edges. See [`edge_extrude_with`] for Use Material.
pub fn edge_extrude_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    extrude: f64,
    width: f64,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    edge_extrude_with(mesh, edges, extrude, width, None, None)
}

type Edge = (u32, u32);
/// The polygons on each edge.
type Uses = BTreeMap<Edge, Vec<usize>>;
/// A new polygon: its points, the polygon it copies its settings from, and
/// whether it is a ridge quad (rather than an end cap).
type NewFace = (Vec<u32>, usize, bool);

/// Checks the amounts and returns the edges to extrude: the selected ones,
/// or every edge when nothing is selected (EE07).
fn selected_edges(mesh: &Mesh, edges: &[Edge], extrude: f64, width: f64) -> Result<BTreeSet<Edge>> {
    mesh.validate()?;
    if !extrude.is_finite() || !width.is_finite() || width < 0. {
        return Err("Edge Extrude needs a finite Extrude and a nonnegative Width".into());
    }
    // Nothing selected: every edge (EE07).
    let selected: BTreeSet<(u32, u32)> = if edges.is_empty() {
        mesh.edges().into_iter().collect()
    } else {
        edges.iter().map(|&(a, b)| edge_key(a, b)).collect()
    };
    if selected.is_empty() {
        return Err("Edge Extrude needs a mesh with edges".into());
    }
    Ok(selected)
}

/// The polygons on each edge, refusing meshes and selections Edge Extrude
/// can't work on.
fn edge_uses(mesh: &Mesh, selected: &BTreeSet<Edge>) -> Result<Uses> {
    if crate::corner_uv::has_uncarried_corner_data(mesh) {
        return Err(
            "Edge Extrude cannot yet remap corner weights, colors or normals; nothing changed"
                .into(),
        );
    }
    let mut uses: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            let (x, y) = (f.vertices[i], f.vertices[(i + 1) % n]);
            uses.entry(edge_key(x, y)).or_default().push(fi);
        }
    }
    for e in selected {
        match uses.get(e).map(Vec::len) {
            None => return Err("A selected edge no longer exists".into()),
            Some(1 | 2) => {}
            Some(_) => {
                return Err("Edge Extrude needs edges with one or two polygons".into());
            }
        }
    }
    Ok(uses)
}

/// Where the corners at the ridge went.
struct Moves {
    /// Slid points on unselected edges, keyed by (near end, far end).
    slid: BTreeMap<Edge, u32>,
    /// Replacement of each polygon corner at a ridge end.
    replace: BTreeMap<(usize, usize), Vec<u32>>,
    /// The one point a selected-edge corner becomes (for the ridge quads).
    moved: BTreeMap<(usize, u32), u32>,
    /// The other polygons at each ridge end.
    others: BTreeMap<u32, Vec<usize>>,
}

/// Moves the corners beside the selected edges inward by `width` (per
/// end point, so a falloff can scale it), adding the slid points to `out`.
fn move_corners(
    mesh: &Mesh,
    selected: &BTreeSet<Edge>,
    uses: &Uses,
    ends: &BTreeSet<u32>,
    width: &dyn Fn(u32) -> f64,
    out: &mut Mesh,
    sources: &mut BTreeMap<u32, Source>,
) -> Result<Moves> {
    let p = |v: u32| mesh.vertices[v as usize];
    let dir = |from: u32, to: u32| (p(to) - p(from)).normalize_or_zero();
    let ring = |f: usize| &mesh.faces[f].vertices;
    let corner = |f: usize, i: usize| {
        let r = ring(f);
        let n = r.len();
        (r[(i + n - 1) % n], r[i], r[(i + 1) % n])
    };
    // Slid points on unselected edges, keyed by (near end, far end).
    let mut slid: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    // Replacement of each polygon corner at a ridge end.
    let mut replace: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
    // The one point a selected-edge corner becomes (for the ridge quads).
    let mut moved: BTreeMap<(usize, u32), u32> = BTreeMap::new();
    let slide = |out: &mut Mesh,
                 sources: &mut BTreeMap<u32, Source>,
                 slid: &mut BTreeMap<(u32, u32), u32>,
                 v: u32,
                 x: u32|
     -> Result<u32> {
        if let Some(&q) = slid.get(&(v, x)) {
            return Ok(q);
        }
        // BF-04: a zero-weight end keeps the original point.
        if width(v) == 0. {
            slid.insert((v, x), v);
            return Ok(v);
        }
        let (length, width) = (p(v).distance(p(x)), width(v));
        if width >= length - 1e-9 {
            return Err("Edge Extrude Width reaches the far end of a side edge; reduce it".into());
        }
        let q = push(
            out,
            sources,
            p(v) + dir(v, x) * width,
            Source::Slid {
                v,
                x,
                t: width / length,
            },
        )?;
        slid.insert((v, x), q);
        Ok(q)
    };
    // Pass 1: corners with a selected edge.
    for f in 0..mesh.faces.len() {
        for i in 0..ring(f).len() {
            let (u, v, x) = corner(f, i);
            let (incoming, outgoing) = (
                selected.contains(&edge_key(u, v)),
                selected.contains(&edge_key(v, x)),
            );
            let q = match (incoming, outgoing) {
                (false, false) => continue,
                (true, false) => slide(out, sources, &mut slid, v, x)?,
                (false, true) => slide(out, sources, &mut slid, v, u)?,
                (true, true) if width(v) == 0. => v,
                (true, true) => {
                    let (lu, lx) = (p(v).distance(p(u)), p(v).distance(p(x)));
                    let width = width(v);
                    if width >= lu - 1e-9 || width >= lx - 1e-9 {
                        return Err(
                            "Edge Extrude Width reaches the far end of a side edge; reduce it"
                                .into(),
                        );
                    }
                    push(
                        out,
                        sources,
                        p(v) + (dir(v, u) + dir(v, x)) * width,
                        Source::Corner {
                            face: f,
                            v,
                            u,
                            tu: width / lu,
                            x,
                            tx: width / lx,
                        },
                    )?
                }
            };
            replace.insert((f, i), vec![q]);
            moved.insert((f, v), q);
        }
    }
    // Both ends slid along one edge: they must not cross.
    for &(v, x) in slid.keys() {
        if slid.contains_key(&(x, v))
            && width(v) + width(x) > 0.
            && width(v) + width(x) >= p(v).distance(p(x)) - 1e-9
        {
            return Err("Edge Extrude edges are too close together for this Width".into());
        }
    }
    // An edge at a ridge end between two other polygons (the grid's far
    // side of an interior end) slides too, so each of those polygons drops
    // the corner and gets its own end triangle (EE06's rule, one triangle
    // per other polygon; UVN-O-edge-extrude-cont).
    for f in 0..mesh.faces.len() {
        for i in 0..ring(f).len() {
            let (_, v, x) = corner(f, i);
            if !ends.contains(&v) || replace.contains_key(&(f, i)) || slid.contains_key(&(v, x)) {
                continue;
            }
            let between_others = uses[&edge_key(v, x)].len() == 2
                && uses[&edge_key(v, x)].iter().all(|&g| {
                    (0..ring(g).len()).all(|j| ring(g)[j] != v || !replace.contains_key(&(g, j)))
                });
            if between_others && !selected.contains(&edge_key(v, x)) {
                slide(out, sources, &mut slid, v, x)?;
            }
        }
    }
    // Pass 2: other polygons at a ridge end take the slid points on their
    // edges there, and drop the corner when both of its edges carry one.
    let mut others: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for f in 0..mesh.faces.len() {
        for i in 0..ring(f).len() {
            let (u, v, x) = corner(f, i);
            if !ends.contains(&v) || replace.contains_key(&(f, i)) {
                continue;
            }
            let (before, after) = (slid.get(&(v, u)).copied(), slid.get(&(v, x)).copied());
            let mut run: Vec<u32> = before.into_iter().collect();
            if before.is_none() || after.is_none() {
                run.push(v);
            }
            run.extend(after);
            replace.insert((f, i), run);
            others.entry(v).or_default().push(f);
        }
    }
    Ok(Moves {
        slid,
        replace,
        moved,
        others,
    })
}

/// Ridge points: each end moves along the average normal of its polygons
/// that hold a selected edge there, by `extrude` at that end. An end that
/// `stays` (falloff weight 0, BF-04) is its own ridge point.
fn ridge_points(
    mesh: &Mesh,
    ends: &BTreeSet<u32>,
    moved: &BTreeMap<(usize, u32), u32>,
    extrude: &dyn Fn(u32) -> f64,
    stays: &dyn Fn(u32) -> bool,
    out: &mut Mesh,
    sources: &mut BTreeMap<u32, Source>,
) -> Result<BTreeMap<u32, u32>> {
    let p = |v: u32| mesh.vertices[v as usize];
    let mut ridge: BTreeMap<u32, u32> = BTreeMap::new();
    // Each end's polygons, gathered in one pass (in rising polygon order,
    // as `moved` is sorted by polygon first) instead of once per end.
    let mut faces_at: HashMap<u32, Vec<usize>> = HashMap::new();
    for &(f, w) in moved.keys() {
        faces_at.entry(w).or_default().push(f);
    }
    for &v in ends {
        if stays(v) {
            ridge.insert(v, v);
            continue;
        }
        let n = faces_at
            .get(&v)
            .into_iter()
            .flatten()
            .map(|&f| mesh.normal(f))
            .sum::<DVec3>()
            .normalize_or_zero();
        if n == DVec3::ZERO && extrude(v) != 0. {
            return Err("Edge Extrude needs neighbours that do not fold back on each other".into());
        }
        ridge.insert(
            v,
            push(out, sources, p(v) + n * extrude(v), Source::Ridge(v))?,
        );
    }
    Ok(ridge)
}

/// Ridge quads: one per polygon on each selected edge, facing its side.
/// Returns them with each quad's selected edge (by its index) and the
/// raised edges.
fn ridge_quads(
    mesh: &Mesh,
    selected: &BTreeSet<Edge>,
    uses: &Uses,
    moved: &BTreeMap<(usize, u32), u32>,
    ridge: &BTreeMap<u32, u32>,
) -> (Vec<NewFace>, BTreeMap<usize, Edge>, Vec<Edge>) {
    let ring = |f: usize| &mesh.faces[f].vertices;
    let mut new_faces: Vec<(Vec<u32>, usize, bool)> = Vec::new();
    // Each ridge quad's selected edge, by its index in `new_faces`.
    let mut wall_edges: BTreeMap<usize, (u32, u32)> = BTreeMap::new();
    let mut raised = Vec::new();
    for &(a, b) in selected {
        for &f in &uses[&(a, b)] {
            let r = ring(f);
            let n = r.len();
            let i = r.iter().position(|&x| x == a).unwrap();
            // Orient along the polygon: `from` → `to`.
            let (from, to) = if r[(i + 1) % n] == b { (a, b) } else { (b, a) };
            wall_edges.insert(new_faces.len(), (a, b));
            new_faces.push((
                vec![moved[&(f, to)], moved[&(f, from)], ridge[&from], ridge[&to]],
                f,
                true,
            ));
        }
        raised.push(edge_key(ridge[&a], ridge[&b]));
    }
    (new_faces, wall_edges, raised)
}

/// Caps: at each end with other polygons, close the hole between the ridge
/// quads and those polygons. Its edges are the half-edges near the end that
/// have no twin, reversed.
fn end_caps(
    out: &Mesh,
    others: &BTreeMap<u32, Vec<usize>>,
    slid: &BTreeMap<Edge, u32>,
    ridge: &BTreeMap<u32, u32>,
    new_faces: &mut Vec<NewFace>,
) -> Result<()> {
    let mut half: BTreeSet<(u32, u32)> = BTreeSet::new();
    let add_half = |vertices: &[u32], half: &mut BTreeSet<(u32, u32)>| {
        for i in 0..vertices.len() {
            half.insert((vertices[i], vertices[(i + 1) % vertices.len()]));
        }
    };
    for f in &out.faces {
        add_half(&f.vertices, &mut half);
    }
    for (vertices, ..) in new_faces.iter() {
        add_half(vertices, &mut half);
    }
    for (&v, polygons) in others {
        let mut near: BTreeSet<u32> = slid
            .iter()
            .filter(|&(&(w, _), _)| w == v)
            .map(|(_, &q)| q)
            .collect();
        near.insert(v);
        near.insert(ridge[&v]);
        let mut next: BTreeMap<u32, u32> = BTreeMap::new();
        for &(a, b) in &half {
            if near.contains(&a) && near.contains(&b) && !half.contains(&(b, a)) {
                // The cap runs the other way.
                if next.insert(b, a).is_some() {
                    return Err("Edge Extrude can't close the end of this ridge".into());
                }
            }
        }
        let mut seen = BTreeSet::new();
        let starts: Vec<u32> = {
            let targets: BTreeSet<u32> = next.values().copied().collect();
            let open: Vec<u32> = next
                .keys()
                .copied()
                .filter(|k| !targets.contains(k))
                .collect();
            if open.is_empty() {
                next.keys().copied().collect()
            } else {
                open
            }
        };
        for s in starts {
            if seen.contains(&s) {
                continue;
            }
            let mut cap = vec![s];
            seen.insert(s);
            let mut at = s;
            while let Some(&n) = next.get(&at) {
                if n == s || !seen.insert(n) {
                    break;
                }
                cap.push(n);
                at = n;
            }
            let r = ridge[&v];
            if cap.len() > 3 && !cap.contains(&v) && cap.contains(&r) {
                // The corner was dropped everywhere: one triangle per other
                // polygon, each joining its two slid points to the ridge end.
                let k = cap.iter().position(|&x| x == r).unwrap();
                cap.rotate_left(k);
                for w in cap[1..].windows(2) {
                    let home = polygons
                        .iter()
                        .copied()
                        .find(|&g| w.iter().all(|q| out.faces[g].vertices.contains(q)))
                        .unwrap_or(polygons[0]);
                    new_faces.push((vec![w[0], w[1], r], home, false));
                }
            } else if cap.len() >= 3 {
                new_faces.push((cap, polygons[0], false));
            }
        }
    }
    Ok(())
}

/// `cycle` without a point repeated next to itself (around the end too):
/// a zero-weight end reuses one point where two new ones would sit
/// (BF-04).
fn without_repeats(mut cycle: Vec<u32>) -> Vec<u32> {
    cycle.dedup();
    while cycle.len() > 1 && cycle.first() == cycle.last() {
        cycle.pop();
    }
    cycle
}

/// The new polygons with repeats taken out, leaving out any that collapse
/// below three points; ridge quads keep their selected edge.
fn drop_collapsed(
    new_faces: Vec<NewFace>,
    wall_edges: BTreeMap<usize, Edge>,
) -> (Vec<NewFace>, BTreeMap<usize, Edge>) {
    let mut faces = Vec::with_capacity(new_faces.len());
    let mut walls = BTreeMap::new();
    for (i, (vertices, template, is_ridge)) in new_faces.into_iter().enumerate() {
        let vertices = without_repeats(vertices);
        if vertices.len() < 3 {
            continue;
        }
        if let Some(&e) = wall_edges.get(&i) {
            walls.insert(faces.len(), e);
        }
        faces.push((vertices, template, is_ridge));
    }
    (faces, walls)
}

/// Adds the ridge quads and caps to `out`, each with its template
/// polygon's settings; ridge quads take the Use Material name.
fn push_new_faces(mesh: &Mesh, material: Option<&str>, new_faces: &[NewFace], out: &mut Mesh) {
    for (vertices, template, is_ridge) in new_faces {
        let mut face = Face {
            vertices: vertices.clone(),
            uv: None,
            ..mesh.faces[*template].clone()
        };
        if let (true, Some(name)) = (*is_ridge, material) {
            face.material = name.to_string().into();
            face.material_label = Some(name.to_string().into());
        }
        out.faces.push(face);
        if !mesh.attributes.smoothing_labels.is_empty() {
            let l = mesh.attributes.smoothing_labels[*template].clone();
            out.attributes.smoothing_labels.push(l);
        }
        if !mesh.attributes.representations.is_empty() {
            let r = mesh.attributes.representations[*template];
            out.attributes.representations.push(r);
        }
    }
}

/// UVs: each corner's UV inside its home polygon (the rebuilt polygon
/// itself, a ridge quad's source polygon, a cap's first other polygon).
fn remap_uvs(
    mesh: &Mesh,
    sources: &BTreeMap<u32, Source>,
    uses: &Uses,
    wall_edges: &BTreeMap<usize, Edge>,
    new_faces: &[NewFace],
    out: &mut Mesh,
) {
    let homes: Vec<usize> = (0..mesh.faces.len())
        .chain(new_faces.iter().map(|&(_, t, _)| t))
        .collect();
    let containing = |vs: &[u32]| {
        (0..mesh.faces.len()).find(|&f| vs.iter().all(|v| mesh.faces[f].vertices.contains(v)))
    };
    let uv_of = |rows: &UvRows, home: usize, id: u32| -> Option<DVec2> {
        let at = |vs: &[u32]| {
            if vs.iter().all(|v| mesh.faces[home].vertices.contains(v)) {
                Some(home)
            } else {
                containing(vs)
            }
        };
        match sources.get(&id) {
            None => corner_uv(mesh, rows, at(&[id])?, id),
            Some(&Source::Ridge(v)) => corner_uv(mesh, rows, at(&[v])?, v),
            Some(&Source::Slid { v, x, t }) => {
                let f = at(&[v, x])?;
                lerp(corner_uv(mesh, rows, f, v), corner_uv(mesh, rows, f, x), t)
            }
            Some(&Source::Corner {
                face,
                v,
                u,
                tu,
                x,
                tx,
            }) => {
                let c = corner_uv(mesh, rows, face, v)?;
                let cu = corner_uv(mesh, rows, face, u)?;
                let cx = corner_uv(mesh, rows, face, x)?;
                Some(c + (cu - c) * tu + (cx - c) * tx)
            }
        }
    };
    // UVN-O-edge-extrude-seam (provisional): on a flat selected edge where
    // the two polygons' UVs differ by one constant shift (a seam between a
    // lower- and a higher-numbered polygon's islands), both ridge quads take
    // the higher-numbered side's island, so the lower one's wall is shifted
    // across.
    let wall_shift = |rows: &UvRows, k: usize| -> Option<DVec2> {
        let &(a, b) = wall_edges.get(&k)?;
        let f = new_faces[k].1;
        let g = *uses[&(a, b)].iter().find(|&&g| g > f)?;
        if !crate::corner_uv::flat(mesh, [f, g]) {
            return None;
        }
        let sa = corner_uv(mesh, rows, g, a)? - corner_uv(mesh, rows, f, a)?;
        let sb = corner_uv(mesh, rows, g, b)? - corner_uv(mesh, rows, f, b)?;
        (sa.distance(sb) <= 1e-9 && sa.length() > 1e-9).then_some(sa)
    };
    let base = mesh.faces.len();
    for (name, map) in out.uv_maps.iter_mut() {
        let rows = &mesh.uv_maps[name];
        *map = out
            .faces
            .iter()
            .zip(&homes)
            .enumerate()
            .map(|(i, (face, &home))| {
                let shift = i
                    .checked_sub(base)
                    .and_then(|k| wall_shift(rows, k))
                    .unwrap_or(DVec2::ZERO);
                face.vertices
                    .iter()
                    .map(|&id| uv_of(rows, home, id).map(|uv| uv + shift))
                    .collect()
            })
            .collect();
    }
}

/// Rebuilds the UV records and empties the corner maps to the new shape.
fn reset_corner_maps(out: &mut Mesh) {
    let rows: Vec<usize> = out.faces.iter().map(|f| f.vertices.len()).collect();
    let at = &mut out.attributes;
    for (name, map) in at.uv_records.iter_mut() {
        *map = records_from_uvs(&out.faces, &out.uv_maps[name]);
    }
    for map in at.corner_weights.values_mut() {
        *map = rows.iter().map(|&n| vec![None; n]).collect();
    }
    for map in at.corner_colors.values_mut() {
        *map = rows.iter().map(|&n| vec![None; n]).collect();
    }
    for map in at.corner_normals.values_mut() {
        *map = rows.iter().map(|&n| crate::NormalRow::absent(n)).collect();
    }
    for map in at.typed_maps.values_mut() {
        if !map.corners.is_empty() {
            map.corners = rows.iter().map(|&n| vec![None; n]).collect();
        }
    }
}

/// Edge Extrude with an optional Use Material name for the ridge quads.
/// With falloff `weights`, each end point's Width and Extrude are scaled
/// by its weight (FAL-B3-01); at a zero-weight end the new polygons use the
/// original point itself, so no zero-length side or zero-area polygon is
/// made (BF-04, FAL-O-F3-edge-extrude-border-linear). The caller leaves
/// out edges with two zero-weight ends.
pub fn edge_extrude_with(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    extrude: f64,
    width: f64,
    material: Option<&str>,
    weights: Option<&[f64]>,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let selected = selected_edges(mesh, edges, extrude, width)?;
    // Width creates the geometry; Width 0 changes nothing (EE01, EE02).
    if width == 0. {
        return Ok((mesh.clone(), selected.into_iter().collect()));
    }
    let weight = |v: u32| weights.map_or(1., |w| w[v as usize]);
    let ends: BTreeSet<u32> = selected.iter().flat_map(|&(a, b)| [a, b]).collect();
    let inset = |v: u32| width * weight(v);
    if let Some(ready) = BadEdgeWork::start(mesh, &ends, &selected, &inset, "Edge Extrude")? {
        let edges: Vec<Edge> = selected.iter().copied().collect();
        let padded = ready.weights(weights);
        let (mesh, padded) = (&ready.mesh, padded.as_deref());
        let (out, raised) = edge_extrude_with(mesh, &edges, extrude, width, material, padded)?;
        return ready.finish_edge_extrude(out, raised, &|v| extrude * weight(v));
    }
    let uses = edge_uses(mesh, &selected)?;
    let mut out = mesh.clone();
    let mut sources: BTreeMap<u32, Source> = BTreeMap::new();
    let Moves {
        slid,
        replace,
        moved,
        others,
    } = move_corners(
        mesh,
        &selected,
        &uses,
        &ends,
        &inset,
        &mut out,
        &mut sources,
    )?;
    let ridge = ridge_points(
        mesh,
        &ends,
        &moved,
        &|v| extrude * weight(v),
        &|v| weight(v) == 0.,
        &mut out,
        &mut sources,
    )?;
    // Rebuild every polygon.
    for (f, face) in mesh.faces.iter().enumerate() {
        let mut cycle = Vec::with_capacity(face.vertices.len() + 2);
        for (i, &v) in face.vertices.iter().enumerate() {
            match replace.get(&(f, i)) {
                Some(run) => cycle.extend(run),
                None => cycle.push(v),
            }
        }
        out.faces[f].vertices = without_repeats(cycle);
    }
    let (mut new_faces, wall_edges, raised) = ridge_quads(mesh, &selected, &uses, &moved, &ridge);
    end_caps(&out, &others, &slid, &ridge, &mut new_faces)?;
    let (new_faces, wall_edges) = drop_collapsed(new_faces, wall_edges);
    push_new_faces(mesh, material, &new_faces, &mut out);
    remap_uvs(mesh, &sources, &uses, &wall_edges, &new_faces, &mut out);
    reset_corner_maps(&mut out);
    // The extruded edges no longer exist; creases on them are dropped.
    let kept: BTreeSet<(u32, u32)> = out.edges().into_iter().collect();
    out.attributes
        .creases
        .retain(|c| kept.contains(&edge_key(c.a, c.b)));
    // Ends with nothing left around them drop their old point.
    let id = crate::smooth_shift::compact(mesh, &mut out);
    let id = |v: u32| id[v as usize].ok_or("Edge Extrude lost a ridge point");
    let raised = raised
        .into_iter()
        .map(|(a, b)| Ok(edge_key(id(a)?, id(b)?)))
        .collect::<Result<Vec<_>>>()?;
    out.validate()
        .map_err(|e| format!("Edge Extrude produced an invalid mesh ({e}); nothing changed"))?;
    Ok((out, raised))
}
