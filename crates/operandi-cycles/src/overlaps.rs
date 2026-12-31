//! Faces that lie in exactly the same place, kept apart for the render.
//!
//! Where two faces share a plane and overlap (two boxes crossing like a
//! plus sign, a decal laid straight on a wall), a light ray leaving one of
//! them hits the other at once, so Cycles renders the overlap dark or
//! black. [`separate_overlaps`] finds those faces and moves one of each
//! pair out by a few millionths of its distance from the origin: 4 to 8
//! thousandths of a millimetre one metre out. Only the render's own copy of
//! the points moves, never the scene.
//!
//! Which face shows: of two that face the same way, the later one (a light
//! first, then the later item, then the later polygon), as the 3D view
//! draws them. Of two that face opposite ways, each shows on its own side.
//!
//! How it finds them: every triangle's plane goes into one list sorted by
//! direction and distance, so only triangles in (nearly) the same plane
//! are ever compared, and those through a grid laid over the plane. A mesh
//! found to have no overlaps of its own is remembered: until it changes,
//! only its triangles where another item's box reaches are looked at.
use crate::RenderMesh;
use glam::{DMat3, DMat4, DVec2, DVec3};
use operandi_core::Shared;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// One step of a 32-bit float at 1.0: the precision points are kept in.
const ULP: f64 = f32::EPSILON as f64;
/// Faces closer than this many float steps count as in the same plane.
const SAME_PLANE: f64 = 8.0 * ULP;
/// How far a face moves, in float steps (rounded up to a power of two, so
/// an item sliding along a floor keeps the same points from frame to frame).
/// Measured with Cycles: 16 steps clear the dark patch wherever the boxes
/// stand and however they are turned, 1 or 2 leave it.
const APART: f64 = 32.0 * ULP;
/// Triangles must overlap by more than this many float steps: neighbours
/// that only share an edge don't.
const TOUCHING: f64 = 16.0 * ULP;
/// Layers stacked in one place rise one step each up to here; a longer
/// chain (a row of overlapping planks) reuses the steps below, so its end
/// never drifts visibly.
const LAYERS: f64 = 16.0;
/// Of many copies lying in exactly the same place only this many, the top
/// ones, are kept apart; nobody sees the ones buried under them. Without
/// this the pairs grow with the square of the copies.
const TOP_LAYERS: usize = 4;
/// The same for faces that aren't exact copies: a face looks no further up
/// once the faces over it add up to this many times its own area.
const COVERED: f64 = 8.0;
/// Cells along one side of a plane's grid, at most.
const MOST_CELLS: f64 = 1e9;
/// Directions are sorted into cells this many to a unit.
const DIRECTION_CELLS: f64 = 512.0;
/// Triangles looked at in one go; a bigger scene takes several, so the
/// list never holds more than this many (20 bytes each).
const BATCH: usize = 8_000_000;
/// Triangles a worker thread takes at a time.
const CHUNK: usize = 16_384;
/// Meshes remembered as having no overlaps of their own; past this many
/// the list starts again.
const REMEMBERED: usize = 100_000;
/// An item in reach of more others than this treats their boxes as one.
const NEIGHBOURS: usize = 8;
/// Groups up to this size compare every pair instead of making a grid.
const SMALL_GROUP: usize = 16;

/// Triangle `tri` of mesh `mesh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct TriRef {
    mesh: u32,
    tri: u32,
}

/// A mesh as the search reads it.
struct Placed<'a> {
    mesh: &'a RenderMesh,
    world: DMat4,
    /// The largest stretch of `world`.
    scale: f64,
    /// Mirrored by `world`: its triangles wind the other way round.
    mirrored: bool,
    /// The item it belongs to (an item has a mesh per surface).
    unit: u32,
}

/// The meshes of one item.
struct Unit {
    /// Its geometry is shared with other items (copies, instances), so it
    /// moves as a whole and Cycles keeps one mesh for all.
    shared: bool,
    /// The first of the items that share its geometry finds the overlaps
    /// inside it for all.
    first: bool,
    /// How much further apart the faces inside it must go than its own
    /// place asks for: another copy may lie further out.
    stretch: f64,
    triangles: usize,
    light: bool,
    /// Under [`TOP_LAYERS`] items with its geometry in its very place.
    buried: bool,
    /// Its geometry (`RenderMesh::shared_geometry`) and the size of its
    /// coordinates, when known: what [`CLEAN`] remembers it by.
    key: Option<(u64, i32)>,
}

/// The meshes that had no overlaps of their own. The app hands the whole
/// scene to Cycles again after every edit; most of it is the same as before.
static CLEAN: Mutex<Option<HashSet<(u64, i32)>>> = Mutex::new(None);

/// A box in the world.
#[derive(Clone, Copy)]
struct Bounds {
    low: DVec3,
    high: DVec3,
}

impl Bounds {
    const NONE: Bounds = Bounds {
        low: DVec3::INFINITY,
        high: DVec3::NEG_INFINITY,
    };

    fn of(points: &[DVec3]) -> Bounds {
        points.iter().fold(Bounds::NONE, |b, &p| Bounds {
            low: b.low.min(p),
            high: b.high.max(p),
        })
    }

    fn with(self, other: Bounds) -> Bounds {
        Bounds {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    /// Grown by what still counts as the same plane.
    fn grown(self) -> Bounds {
        let size = self.low.abs().max(self.high.abs()).max_element();
        let margin = DVec3::splat(TOUCHING * size);
        Bounds {
            low: self.low - margin,
            high: self.high + margin,
        }
    }

    fn meets(&self, other: &Bounds) -> bool {
        self.low.cmple(other.high).all() && other.low.cmple(self.high).all()
    }
}

/// A triangle's plane in the sorted list.
#[derive(Clone, Copy)]
struct Entry {
    cell: u32,
    /// The range of distances its plane may have.
    low: f32,
    high: f32,
    at: TriRef,
}

/// Two overlapping triangles in one plane; `over` shows.
#[derive(Clone, Copy)]
struct Contact {
    under: TriRef,
    over: TriRef,
    same_way: bool,
    apart: f64,
}

/// A triangle in the world.
struct Corners {
    points: [DVec3; 3],
    /// Out of the surface, unit length.
    normal: DVec3,
    /// The largest coordinate it is computed from.
    size: f64,
    /// How far `normal` may be off.
    slack: f64,
}

/// What moves: a triangle, or a whole item that shares its geometry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Node {
    Triangle(TriRef),
    Unit(u32),
}

/// Moves one of every two faces that overlap in the same plane a hair
/// outwards, so that Cycles sees one of them and lights it normally.
/// Returns how many triangles overlapped.
pub fn separate_overlaps(meshes: &mut [RenderMesh]) -> usize {
    let (contacts, units, unit_of) = {
        let (placed, units) = place(meshes);
        let contacts = find_contacts(&placed, &units);
        if contacts.is_empty() {
            return 0;
        }
        let unit_of: Vec<u32> = placed.iter().map(|p| p.unit).collect();
        (contacts, units, unit_of)
    };
    // Overlaps inside an item that shares its geometry move its points, the
    // same for every copy. All others move points or, for those items,
    // the whole item.
    let (inside, rest): (Vec<Contact>, Vec<Contact>) = contacts.iter().partition(|c| {
        let unit = unit_of[c.over.mesh as usize];
        unit == unit_of[c.under.mesh as usize] && units[unit as usize].shared
    });
    let moves = {
        let (placed, _) = place(meshes);
        let mut moves = Moves::default();
        moves.add(&placed, &units, &inside, Node::Triangle);
        moves.add(&placed, &units, &rest, |t| {
            let unit = unit_of[t.mesh as usize];
            match units[unit as usize].shared {
                true => Node::Unit(unit),
                false => Node::Triangle(t),
            }
        });
        moves
    };
    moves.apply(meshes, &units, &unit_of);
    contacts.len()
}

/// Reads where every mesh stands, and which meshes make up one item.
fn place(meshes: &[RenderMesh]) -> (Vec<Placed<'_>>, Vec<Unit>) {
    let mut placed: Vec<Placed> = Vec::with_capacity(meshes.len());
    let mut units: Vec<Unit> = Vec::new();
    // Per unit: how large its coordinates are, next to its scale.
    let mut reach: Vec<f64> = Vec::new();
    let mut groups: HashMap<u64, Vec<usize>> = HashMap::new();
    for mesh in meshes {
        let world = mesh.transform.map_or(DMat4::IDENTITY, crate::rows_matrix);
        let linear = DMat3::from_mat4(world);
        let scale = (linear.x_axis.length())
            .max(linear.y_axis.length())
            .max(linear.z_axis.length());
        let last = placed.last().filter(|p| {
            p.mesh.item_id == mesh.item_id
                && p.mesh.transform == mesh.transform
                && p.mesh.light_membership.is_some() == mesh.light_membership.is_some()
        });
        if last.is_none() {
            if let Some(key) = mesh.shared_geometry {
                groups.entry(key).or_default().push(units.len());
            }
            units.push(Unit {
                shared: false,
                first: true,
                stretch: 1.0,
                triangles: 0,
                light: mesh.light_membership.is_some(),
                buried: false,
                key: None,
            });
            reach.push(world.w_axis.truncate().abs().max_element() / scale.max(f64::MIN_POSITIVE));
        }
        let unit = units.len() - 1;
        units[unit].triangles += mesh.triangles.len();
        placed.push(Placed {
            mesh,
            world,
            scale,
            mirrored: linear.determinant() < 0.0,
            unit: unit as u32,
        });
    }
    for (&key, members) in &groups {
        for &u in members {
            let size = (reach[u] + 1.0).log2().ceil() as i32;
            units[u].key = Some((key, size));
        }
    }
    let mut place_of = vec![[0; 12]; units.len()];
    for p in &placed {
        let place = p.mesh.transform.unwrap_or_default();
        place_of[p.unit as usize] = place.map(f32::to_bits);
    }
    for members in groups.values().filter(|m| m.len() > 1) {
        let mut above: HashMap<[u32; 12], usize> = HashMap::new();
        for &u in members.iter().rev() {
            let layers = above.entry(place_of[u]).or_default();
            units[u].buried = *layers >= TOP_LAYERS;
            *layers += 1;
        }
        let shown = members.iter().copied().find(|&u| !units[u].buried);
        let first = shown.unwrap_or(members[0]);
        let furthest = members.iter().map(|&u| reach[u]).fold(0.0, f64::max);
        for &u in members {
            units[u].shared = true;
            units[u].first = u == first;
        }
        // 1: the geometry's own size, about 1 or more in its own units.
        units[first].stretch = (1.0 + furthest) / (1.0 + reach[first]);
    }
    (placed, units)
}

impl Placed<'_> {
    /// Triangle `tri`'s points in the world.
    fn points(&self, tri: u32) -> [DVec3; 3] {
        self.mesh.triangles[tri as usize].map(|p| self.point(p as usize))
    }

    fn point(&self, p: usize) -> DVec3 {
        let local = DVec3::from(self.mesh.positions[p].map(f64::from));
        self.world.transform_point3(local)
    }

    fn bounds(&self) -> Bounds {
        (0..self.mesh.positions.len())
            .into_par_iter()
            .with_min_len(CHUNK)
            .map(|p| Bounds::of(&[self.point(p)]))
            .reduce(|| Bounds::NONE, Bounds::with)
    }

    /// Triangle `tri` in the world; `None` when it has no area.
    fn corners(&self, tri: u32) -> Option<Corners> {
        let local = self.mesh.triangles[tri as usize]
            .map(|p| DVec3::from(self.mesh.positions[p as usize].map(f64::from)));
        let points = self.points(tri);
        let edges = [
            points[1] - points[0],
            points[2] - points[0],
            points[2] - points[1],
        ];
        let cross = edges[0].cross(edges[1]);
        let area = cross.length();
        let longest = edges.map(DVec3::length_squared).into_iter();
        let longest = longest.fold(0.0, f64::max).sqrt();
        let height = area / longest;
        let largest = |points: &[DVec3; 3]| {
            points
                .iter()
                .map(|p| p.abs().max_element())
                .fold(0.0, f64::max)
        };
        let local_size = largest(&local) * self.scale;
        let size = largest(&points).max(local_size);
        // A sliver only as high as the float steps has no direction (this
        // also drops NaN and infinite points).
        if !(height > TOUCHING * size && size.is_finite()) {
            return None;
        }
        let flip = if self.mirrored { -1.0 } else { 1.0 };
        Some(Corners {
            points,
            normal: cross * (flip / area),
            size,
            slack: (2.0 * ULP * local_size / height).min(0.4 / DIRECTION_CELLS),
        })
    }
}

/// Calls `add` with the list entries of a triangle: its direction's cell
/// and, when it lies on a border between cells, the neighbours'.
fn entries(c: &Corners, at: TriRef, mut add: impl FnMut(Entry)) {
    // A plane has two directions; both faces of it take the one whose first
    // component of some size is positive.
    const SOME: f64 = 0.1234;
    let n = c.normal;
    let (sign, unsure) = if n.x.abs() > SOME {
        (n.x, n.x.abs() < SOME + c.slack)
    } else if n.y.abs() > SOME {
        (
            n.y,
            n.y.abs() < SOME + c.slack || n.x.abs() > SOME - c.slack,
        )
    } else {
        (
            n.z,
            n.y.abs() > SOME - c.slack || n.x.abs() > SOME - c.slack,
        )
    };
    let centre = (c.points[0] + c.points[1] + c.points[2]) / 3.0;
    let margin = SAME_PLANE * c.size + c.slack * centre.length();
    let mut one = |n: DVec3| {
        let cell = |v: f64| ((v + 1.0) * DIRECTION_CELLS).round() as u32;
        let ends = [n.x, n.y, n.z].map(|v| [cell(v - c.slack), cell(v + c.slack)]);
        let d = n.dot(centre);
        for corner in 0..8 {
            let side = [corner & 1, corner >> 1 & 1, corner >> 2];
            // Only one cell along this axis: once is enough.
            if (0..3).any(|a| side[a] == 1 && ends[a][0] == ends[a][1]) {
                continue;
            }
            let [x, y, z] = std::array::from_fn(|a| ends[a][side[a]]);
            let across = 2 * DIRECTION_CELLS as u32 + 3;
            add(Entry {
                cell: (x * across + y) * across + z,
                low: (d - margin) as f32,
                high: (d + margin) as f32,
                at,
            });
        }
    };
    one(if sign < 0.0 { -n } else { n });
    if unsure {
        one(if sign < 0.0 { n } else { -n });
    }
}

/// Where a unit's triangles must lie to be looked at.
enum Look {
    Everywhere,
    /// Nothing to find inside it: only where other items' boxes reach.
    Near(Vec<Bounds>),
}

/// Every unit's `Look`: a unit known to be clean, or a copy whose first one
/// is searched, only meets other items.
fn looks(placed: &[Placed], units: &[Unit]) -> Vec<Look> {
    let searched: Vec<bool> = {
        let clean = CLEAN.lock().unwrap_or_else(|e| e.into_inner());
        let known = |u: &Unit| {
            let seen = clean.as_ref().zip(u.key);
            seen.is_some_and(|(clean, key)| clean.contains(&key))
        };
        units.iter().map(|u| u.first && !known(u)).collect()
    };
    let mut bounds = vec![Bounds::NONE; units.len()];
    let of_meshes: Vec<Bounds> = placed.par_iter().map(Placed::bounds).collect();
    for (p, b) in placed.iter().zip(of_meshes) {
        let unit = &mut bounds[p.unit as usize];
        *unit = unit.with(b);
    }
    let bounds: Vec<Bounds> = bounds.into_iter().map(Bounds::grown).collect();
    // From left to right, so that a unit only looks at those that start
    // before it ends.
    let mut order: Vec<u32> = (0..units.len() as u32).collect();
    order.sort_unstable_by(|&a, &b| {
        let left = |u: u32| bounds[u as usize].low.x;
        left(a).total_cmp(&left(b)).then(a.cmp(&b))
    });
    let pairs: Vec<(u32, u32)> = order
        .par_iter()
        .enumerate()
        .flat_map_iter(|(i, &a)| {
            let own = bounds[a as usize];
            let bounds = &bounds;
            order[i + 1..]
                .iter()
                .take_while(move |&&b| bounds[b as usize].low.x <= own.high.x)
                .filter(move |&&b| own.meets(&bounds[b as usize]))
                .map(move |&b| (a, b))
        })
        .collect();
    let mut looks: Vec<Look> = searched
        .iter()
        .map(|&all| match all {
            true => Look::Everywhere,
            false => Look::Near(Vec::new()),
        })
        .collect();
    for (a, b) in pairs {
        for (unit, other) in [(a, b), (b, a)] {
            if units[unit as usize].buried {
                continue;
            }
            if let Look::Near(near) = &mut looks[unit as usize] {
                let other = bounds[other as usize];
                if near.len() < NEIGHBOURS {
                    near.push(other);
                } else {
                    let all = near.iter().fold(other, |all, &b| all.with(b));
                    *near = vec![all; NEIGHBOURS];
                }
            }
        }
    }
    looks
}

/// Remembers the units searched this time that had no overlaps inside.
fn remember_clean(placed: &[Placed], units: &[Unit], looks: &[Look], contacts: &[Contact]) {
    let unit_of = |t: TriRef| placed[t.mesh as usize].unit;
    let dirty: HashSet<u32> = contacts
        .iter()
        .filter(|c| unit_of(c.under) == unit_of(c.over))
        .map(|c| unit_of(c.over))
        .collect();
    let mut clean = CLEAN.lock().unwrap_or_else(|e| e.into_inner());
    let clean = clean.get_or_insert_default();
    if clean.len() > REMEMBERED {
        clean.clear();
    }
    clean.extend(
        (units.iter().zip(looks).enumerate())
            .filter(|(u, (_, look))| {
                matches!(look, Look::Everywhere) && !dirty.contains(&(*u as u32))
            })
            .filter_map(|(_, (unit, _))| unit.key),
    );
}

/// Every overlap in the scene, in a fixed order.
fn find_contacts(placed: &[Placed], units: &[Unit]) -> Vec<Contact> {
    let looks = looks(placed, units);
    let work: Vec<(u32, std::ops::Range<usize>)> = placed
        .iter()
        .enumerate()
        .filter(|(_, p)| match &looks[p.unit as usize] {
            Look::Everywhere => true,
            Look::Near(near) => !near.is_empty(),
        })
        .flat_map(|(m, p)| {
            let count = p.mesh.triangles.len();
            (0..count)
                .step_by(CHUNK)
                .map(move |from| (m as u32, from..(from + CHUNK).min(count)))
        })
        .collect();
    let total: usize = work.iter().map(|w| w.1.len()).sum();
    let batches = total.div_ceil(BATCH) as u32;
    let mut contacts: Vec<Contact> = Vec::new();
    for batch in 0..batches {
        let mut list: Vec<Entry> = work
            .par_iter()
            .flat_map_iter(|(m, range)| {
                let p = &placed[*m as usize];
                let look = &looks[p.unit as usize];
                let mut found = Vec::new();
                for tri in range.clone() {
                    let at = TriRef {
                        mesh: *m,
                        tri: tri as u32,
                    };
                    if let Look::Near(near) = look {
                        let own = Bounds::of(&p.points(at.tri));
                        if !near.iter().any(|b| b.meets(&own)) {
                            continue;
                        }
                    }
                    if let Some(c) = p.corners(at.tri) {
                        entries(&c, at, |e| {
                            if e.cell % batches == batch {
                                found.push(e);
                            }
                        });
                    }
                }
                found
            })
            .collect();
        list.par_sort_unstable_by(|a, b| {
            (a.cell.cmp(&b.cell))
                .then(a.low.total_cmp(&b.low))
                .then(a.at.cmp(&b.at))
        });
        let groups = plane_groups(&list);
        contacts.par_extend(
            groups
                .par_iter()
                .flat_map(|g| group_contacts(placed, units, &list[g.clone()])),
        );
    }
    // A triangle on a border between cells is listed twice.
    contacts.par_sort_unstable_by_key(|c| (c.over, c.under));
    contacts.dedup_by_key(|c| (c.over, c.under));
    remember_clean(placed, units, &looks, &contacts);
    contacts
}

/// The runs of the sorted list whose planes may be the same.
fn plane_groups(list: &[Entry]) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut from = 0;
    let mut high = f32::NEG_INFINITY;
    for (i, e) in list.iter().enumerate() {
        if i > from && (e.cell != list[from].cell || e.low > high) {
            if i - from > 1 {
                groups.push(from..i);
            }
            from = i;
            high = e.high;
        }
        high = high.max(e.high);
    }
    if list.len() - from > 1 {
        groups.push(from..list.len());
    }
    groups
}

/// A triangle laid flat on its group's plane.
struct Flat {
    at: TriRef,
    points: [DVec2; 3],
    low: DVec2,
    high: DVec2,
    size: f64,
    rank: Rank,
}

/// The overlaps among the triangles of one group.
fn group_contacts(placed: &[Placed], units: &[Unit], group: &[Entry]) -> Vec<Contact> {
    // Seen along the axis the plane faces most.
    let first = placed[group[0].at.mesh as usize].corners(group[0].at.tri);
    let n = first.map_or(DVec3::Z, |c| c.normal.abs());
    let axis = if n.x > n.y && n.x > n.z {
        0
    } else if n.y > n.z {
        1
    } else {
        2
    };
    let mut flat: Vec<Flat> = group
        .par_iter()
        .with_min_len(CHUNK)
        .filter_map(|e| {
            let c = placed[e.at.mesh as usize].corners(e.at.tri)?;
            let points = c.points.map(|p| match axis {
                0 => DVec2::new(p.y, p.z),
                1 => DVec2::new(p.z, p.x),
                _ => DVec2::new(p.x, p.y),
            });
            Some(Flat {
                at: e.at,
                points,
                low: points[0].min(points[1]).min(points[2]),
                high: points[0].max(points[1]).max(points[2]),
                size: c.size,
                rank: rank(placed, units, e.at),
            })
        })
        .collect();
    // The top one first. A triangle on a border is listed twice.
    flat.par_sort_unstable_by_key(|f| std::cmp::Reverse(f.rank));
    flat.dedup_by_key(|f| f.at);
    if flat.len() <= SMALL_GROUP {
        let all: Vec<&Flat> = flat.iter().collect();
        return stacked(placed, units, &all, |_, _| true);
    }
    // A grid with cells of about a triangle's size, so that a pile of dense
    // meshes puts few in each and a big triangle still fills few cells.
    let low = flat.iter().fold(DVec2::INFINITY, |v, f| v.min(f.low));
    let high = flat.iter().fold(DVec2::NEG_INFINITY, |v, f| v.max(f.high));
    let mean = |of: fn(DVec2) -> f64| {
        flat.iter().map(|f| of(f.high - f.low)).sum::<f64>() / flat.len() as f64
    };
    let step = mean(|size| size.x * size.y)
        .sqrt()
        .max(mean(|size| size.max_element()))
        .max((high - low).max_element() / MOST_CELLS)
        .max(f64::MIN_POSITIVE);
    let cell = |p: DVec2| ((p - low) / step).floor().as_u64vec2();
    let across = cell(high).x + 1;
    let mut cells: Vec<(u64, u32)> = flat
        .par_iter()
        .with_min_len(CHUNK)
        .enumerate()
        .flat_map_iter(|(i, f)| {
            let (from, to) = (cell(f.low), cell(f.high));
            (from.y..=to.y)
                .flat_map(move |y| (from.x..=to.x).map(move |x| (y * across + x, i as u32)))
        })
        .collect();
    cells.par_sort_unstable();
    let in_cell = |run: &[(u64, u32)]| {
        let id = run[0].0;
        let all: Vec<&Flat> = run.iter().map(|r| &flat[r.1 as usize]).collect();
        // A pair can meet in several cells; the first of them has it.
        stacked(placed, units, &all, |a, b| {
            let both = cell(a.low.max(b.low));
            both.y * across + both.x == id
        })
    };
    cells
        .par_chunk_by(|a, b| a.0 == b.0)
        .flat_map_iter(in_cell)
        .collect()
}

/// The overlaps among `all`, the top one first; `here` says whether a pair
/// is this caller's to report.
fn stacked(
    placed: &[Placed],
    units: &[Unit],
    all: &[&Flat],
    here: impl Fn(&Flat, &Flat) -> bool,
) -> Vec<Contact> {
    let mut found = Vec::new();
    for (i, under) in all.iter().enumerate() {
        let area = triangle_area(&under.points);
        let mut above = 0.0;
        for over in &all[..i] {
            if !boxes_overlap(under, over) || !triangles_overlap(under, over) {
                continue;
            }
            let Some(c) = contact(placed, units, under, over) else {
                continue;
            };
            if c.same_way {
                above += shared_area(under, over);
            }
            if here(under, over) {
                found.push(c);
            }
            if above > COVERED * area {
                break;
            }
        }
    }
    found
}

/// The area two triangles have in common: `a` cut by each side of `b`.
fn shared_area(a: &Flat, b: &Flat) -> f64 {
    let turn = (b.points[1] - b.points[0]).perp_dot(b.points[2] - b.points[0]);
    // Three points and at most one more for each side.
    let mut shape = [DVec2::ZERO; 6];
    shape[..3].copy_from_slice(&a.points);
    let mut n = 3;
    for i in 0..3 {
        let from = b.points[i];
        let side = (b.points[(i + 1) % 3] - from) * turn.signum();
        let inside = |p: DVec2| side.perp_dot(p - from);
        let (old, count) = (shape, n);
        n = 0;
        for j in 0..count {
            let (p, q) = (old[j], old[(j + 1) % count]);
            let (at_p, at_q) = (inside(p), inside(q));
            if at_p >= 0.0 {
                shape[n] = p;
                n += 1;
            }
            if (at_p >= 0.0) != (at_q >= 0.0) && n < shape.len() {
                shape[n] = p.lerp(q, at_p / (at_p - at_q));
                n += 1;
            }
        }
    }
    (2..n)
        .map(|i| triangle_area(&[shape[0], shape[i - 1], shape[i]]))
        .sum()
}

fn triangle_area(p: &[DVec2; 3]) -> f64 {
    (p[1] - p[0]).perp_dot(p[2] - p[0]).abs() / 2.0
}

fn boxes_overlap(a: &Flat, b: &Flat) -> bool {
    let slack = DVec2::splat(TOUCHING * a.size.min(b.size));
    (a.low + slack).cmplt(b.high).all() && (b.low + slack).cmplt(a.high).all()
}

/// Whether two flat triangles overlap by more than the float steps: no
/// side of either has the other one beyond it.
fn triangles_overlap(a: &Flat, b: &Flat) -> bool {
    let slack = TOUCHING * a.size.min(b.size);
    let apart = |a: &[DVec2; 3], b: &[DVec2; 3]| {
        (0..3).any(|i| {
            let (from, to, third) = (a[i], a[(i + 1) % 3], a[(i + 2) % 3]);
            let mut out = (to - from).perp().normalize_or_zero();
            if out.dot(third - from) > 0.0 {
                out = -out;
            }
            b.iter().all(|&p| out.dot(p - from) > -slack)
        })
    };
    !apart(&a.points, &b.points) && !apart(&b.points, &a.points)
}

/// The overlap of two triangles that meet when seen straight on, if they
/// lie in the same plane.
fn contact(placed: &[Placed], units: &[Unit], a: &Flat, b: &Flat) -> Option<Contact> {
    let [pa, pb] = [a, b].map(|f| &placed[f.at.mesh as usize]);
    let unit = (pa.unit == pb.unit).then(|| &units[pa.unit as usize]);
    if unit.is_some_and(|u| !u.first) {
        return None;
    }
    let [ca, cb] = [pa.corners(a.at.tri)?, pb.corners(b.at.tri)?];
    // The smaller triangle's points against the larger one's plane, whose
    // direction is the more exact.
    let (plane, other) = if ca.slack < cb.slack {
        (&ca, &cb)
    } else {
        (&cb, &ca)
    };
    let size = ca.size.min(cb.size);
    let near = |p: &DVec3| (*p - plane.points[0]).dot(plane.normal).abs() <= SAME_PLANE * size;
    if !other.points.iter().all(near) {
        return None;
    }
    let (under, over) = if a.rank < b.rank {
        (a.at, b.at)
    } else {
        (b.at, a.at)
    };
    let stretch = unit.map_or(1.0, |u| u.stretch);
    Some(Contact {
        under,
        over,
        same_way: ca.normal.dot(cb.normal) > 0.0,
        apart: (APART * size * stretch).log2().ceil().exp2(),
    })
}

/// Light or not, item, polygon and triangle.
type Rank = (bool, u32, u32, TriRef);

/// The later of two overlapping faces shows; lights over everything.
fn rank(placed: &[Placed], units: &[Unit], t: TriRef) -> Rank {
    let p = &placed[t.mesh as usize];
    let polygon = p.mesh.polygon_order.get(t.tri as usize).copied();
    (
        units[p.unit as usize].light,
        p.unit,
        polygon.unwrap_or(0),
        t,
    )
}

/// How far everything moves.
#[derive(Default)]
struct Moves {
    /// Per point: the directions (times distances) its faces move in.
    points: HashMap<(u32, u32), Vec<DVec3>>,
    /// Faces that share points with the face they lie on, and take points
    /// of their own.
    split: HashMap<TriRef, DVec3>,
    /// Per item that moves as a whole.
    units: HashMap<u32, Fit>,
}

impl Moves {
    /// Adds the moves that separate `contacts`; `node` says what moves for
    /// a triangle.
    fn add(
        &mut self,
        placed: &[Placed],
        units: &[Unit],
        contacts: &[Contact],
        node: impl Fn(TriRef) -> Node,
    ) {
        let heights = heights(placed, units, contacts, &node);
        let mut seen = HashSet::new();
        for c in contacts {
            for t in [c.under, c.over] {
                let height = heights.get(&node(t)).copied().unwrap_or(0.0);
                if height == 0.0 || !seen.insert(t) {
                    continue;
                }
                let p = &placed[t.mesh as usize];
                let Some(corners) = p.corners(t.tri) else {
                    continue;
                };
                let out = corners.normal * height;
                match node(t) {
                    Node::Unit(unit) => {
                        let [a, b, c] = corners.points;
                        let fit = self.units.entry(unit).or_default();
                        fit.wants.push(((a + b + c) / 3.0, out));
                    }
                    Node::Triangle(_) => {
                        for point in p.mesh.triangles[t.tri as usize] {
                            self.points.entry((t.mesh, point)).or_default().push(out);
                        }
                    }
                }
            }
            // One mesh's faces can share points (a polygon and its
            // flipped twin): moving those would move both.
            let [under, over] = [c.under, c.over].map(|t| {
                let points = placed[t.mesh as usize].mesh.triangles[t.tri as usize];
                (t.mesh, points)
            });
            if under.0 == over.0 && under.1.iter().any(|p| over.1.contains(p)) {
                let higher = |t: TriRef| heights.get(&node(t)).copied().unwrap_or(0.0);
                let top = if higher(c.over) > 0.0 {
                    c.over
                } else {
                    c.under
                };
                if let Some(corners) = placed[top.mesh as usize].corners(top.tri) {
                    self.split.insert(top, corners.normal * higher(top));
                }
            }
        }
    }

    fn apply(self, meshes: &mut [RenderMesh], units: &[Unit], unit_of: &[u32]) {
        // The same geometry in every copy: what the first one got.
        let mut followers: HashMap<u64, Vec<usize>> = HashMap::new();
        for (m, mesh) in meshes.iter().enumerate() {
            let unit = &units[unit_of[m] as usize];
            if let Some(key) = mesh.shared_geometry.filter(|_| unit.shared && !unit.first) {
                followers.entry(key).or_default().push(m);
            }
        }
        // Per mesh: how its points move, in its own space.
        let mut own: HashMap<u32, PointMoves> = HashMap::new();
        for (&(mesh, point), wants) in &self.points {
            let inverse = into_mesh(&meshes[mesh as usize]);
            let by = inverse * together(wants);
            own.entry(mesh).or_default().moved.push((point, by));
        }
        for (t, &out) in &self.split {
            let inverse = into_mesh(&meshes[t.mesh as usize]);
            let split = &mut own.entry(t.mesh).or_default().split;
            split.push((t.tri, inverse * out));
        }
        for (mesh, mut moves) in own {
            // The hash maps' order must not reach the render.
            moves.moved.sort_unstable_by_key(|m| m.0);
            moves.split.sort_unstable_by_key(|m| m.0);
            let first = &meshes[mesh as usize];
            let same: Vec<usize> = first
                .shared_geometry
                .and_then(|key| followers.get(&key))
                .into_iter()
                .flatten()
                .copied()
                .collect();
            // Only held for copies: holding it makes the move below copy.
            let before =
                (!same.is_empty()).then(|| (first.positions.clone(), first.triangles.clone()));
            moves.apply(&mut meshes[mesh as usize]);
            for m in same {
                let as_first = meshes[m].motion.positions.is_empty()
                    && before.as_ref().is_some_and(|(positions, triangles)| {
                        Shared::same(&meshes[m].positions, positions)
                            && Shared::same(&meshes[m].triangles, triangles)
                    });
                if as_first {
                    // It keeps sharing the first one's buffers.
                    let moved = &meshes[mesh as usize];
                    let moved = (moved.positions.clone(), moved.triangles.clone());
                    (meshes[m].positions, meshes[m].triangles) = moved;
                } else {
                    moves.apply(&mut meshes[m]);
                }
            }
        }
        let fits: HashMap<u32, Stretch> = (self.units.iter())
            .map(|(&unit, fit)| (unit, fit.solve()))
            .collect();
        for (m, mesh) in meshes.iter_mut().enumerate() {
            if let Some(stretch) = fits.get(&unit_of[m]) {
                stretch.apply(mesh);
            }
        }
    }
}

/// Where the faces of an item that moves as a whole want to go: a point of
/// each, and its direction out times the distance.
#[derive(Default)]
struct Fit {
    wants: Vec<(DVec3, DVec3)>,
}

/// A hair's move and stretch along the world's axes: the front of a box
/// moves forward and its back backward.
struct Stretch {
    centre: DVec3,
    by: DVec3,
    /// Growth per metre from `centre`.
    grow: DVec3,
}

impl Fit {
    /// The move and stretch closest to what every face wants (least
    /// squares over the three moves and three stretches).
    fn solve(&self) -> Stretch {
        let count = self.wants.len() as f64;
        let centre = self.wants.iter().map(|w| w.0).sum::<DVec3>() / count;
        let furthest = |r: f64, w: &(DVec3, DVec3)| r.max((w.0 - centre).length());
        let radius = self.wants.iter().fold(f64::MIN_POSITIVE, furthest);
        let mut system = [[0.0; 7]; 6];
        for &(point, want) in &self.wants {
            let height = want.length();
            let out = want / height;
            let lever = out * ((point - centre) / radius);
            let row = [out.x, out.y, out.z, lever.x, lever.y, lever.z, height];
            for (i, line) in system.iter_mut().enumerate() {
                for (sum, value) in line.iter_mut().zip(row) {
                    *sum += row[i] * value / count;
                }
            }
        }
        // Directions no face asks for stay still.
        for (i, line) in system.iter_mut().enumerate() {
            line[i] += 1e-6;
        }
        let x = eliminate(system);
        Stretch {
            centre,
            by: DVec3::new(x[0], x[1], x[2]),
            grow: DVec3::new(x[3], x[4], x[5]) / radius,
        }
    }
}

impl Stretch {
    fn apply(&self, mesh: &mut RenderMesh) {
        let Some(place) = mesh.transform else {
            return;
        };
        let origin = DVec3::new(place[3].into(), place[7].into(), place[11].into());
        let by = (self.by + self.grow * (origin - self.centre)).to_array();
        let places = mesh.transform.iter_mut();
        for place in places.chain(&mut mesh.motion.transforms) {
            for (row, line) in place.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                for v in &mut line[..3] {
                    *v += (f64::from(*v) * self.grow[row]) as f32;
                }
                line[3] += by[row] as f32;
            }
        }
    }
}

/// Solves six equations (each: six factors, then the result). Every one
/// has a positive factor on the diagonal, as a least-squares fit gives.
fn eliminate(mut m: [[f64; 7]; 6]) -> [f64; 6] {
    for i in 0..6 {
        let pivot = m[i];
        for (j, line) in m.iter_mut().enumerate() {
            if j != i {
                let factor = line[i] / pivot[i];
                for (v, p) in line.iter_mut().zip(pivot) {
                    *v -= factor * p;
                }
            }
        }
    }
    std::array::from_fn(|i| m[i][6] / m[i][i])
}

/// How the points of one mesh move, in its own space.
#[derive(Default)]
struct PointMoves {
    moved: Vec<(u32, DVec3)>,
    /// Triangles that take points of their own first.
    split: Vec<(u32, DVec3)>,
}

impl PointMoves {
    fn apply(&self, mesh: &mut RenderMesh) {
        let split: HashSet<u32> = self.split.iter().map(|s| s.0).collect();
        let mut sets: Vec<&mut Vec<[f32; 3]>> = vec![&mut mesh.positions];
        sets.extend(&mut mesh.motion.positions);
        // Split triangles in one plane keep sharing their points.
        let mut copies: HashMap<(u32, [u64; 3]), u32> = HashMap::new();
        for &(tri, by) in &self.split {
            for corner in &mut mesh.triangles[tri as usize] {
                let old = *corner;
                *corner = *copies
                    .entry((old, by.to_array().map(f64::to_bits)))
                    .or_insert_with(|| {
                        for set in &mut sets {
                            let p = moved(set[old as usize], by);
                            set.push(p);
                        }
                        sets[0].len() as u32 - 1
                    });
            }
        }
        // Points only split triangles asked to move stay for the others.
        let stays: HashSet<u32> = copies.keys().map(|k| k.0).collect();
        for &(point, by) in &self.moved {
            if split.is_empty() || !stays.contains(&point) {
                for set in &mut sets {
                    set[point as usize] = moved(set[point as usize], by);
                }
            }
        }
    }
}

fn moved(p: [f32; 3], by: DVec3) -> [f32; 3] {
    (DVec3::from(p.map(f64::from)) + by).as_vec3().to_array()
}

/// World directions into the mesh's own space.
fn into_mesh(mesh: &RenderMesh) -> DMat3 {
    let world = mesh.transform.map_or(DMat4::IDENTITY, crate::rows_matrix);
    let linear = DMat3::from_mat4(world);
    match linear.determinant() {
        0.0 => DMat3::ZERO,
        _ => linear.inverse(),
    }
}

/// One move that takes a point as far out of each of its faces as they
/// ask: a box's corner moves out of all three sides.
fn together(wants: &[DVec3]) -> DVec3 {
    let mut by = DVec3::ZERO;
    for _ in 0..3 {
        for want in wants {
            let height = want.length();
            let out = *want / height;
            let has = by.dot(out);
            // A point both sides of a thin sheet share can't move out of
            // both.
            if has < height && has > -0.5 * height {
                by += out * (height - has);
            }
        }
    }
    let furthest = wants.iter().map(|w| w.length()).fold(0.0, f64::max);
    by.clamp_length_max(8.0 * furthest)
}

/// How far out each face (or item) goes: faces that look opposite ways
/// each move out on their own side, those that look the same way stack in
/// order.
fn heights(
    placed: &[Placed],
    units: &[Unit],
    contacts: &[Contact],
    node: &impl Fn(TriRef) -> Node,
) -> HashMap<Node, f64> {
    let mut heights: HashMap<Node, f64> = HashMap::new();
    for c in contacts.iter().filter(|c| !c.same_way) {
        let height = |t| heights.get(&node(t)).copied().unwrap_or(0.0);
        if height(c.under) > 0.0 || height(c.over) > 0.0 {
            continue;
        }
        // One moving is enough: the smaller item, so that sliding it over
        // a heavy one leaves the heavy one's points alone.
        let weight = |t: TriRef| units[placed[t.mesh as usize].unit as usize].triangles;
        let moves = if weight(c.under) < weight(c.over) {
            c.under
        } else {
            c.over
        };
        heights.insert(node(moves), c.apart);
    }
    let mut same: Vec<&Contact> = contacts.iter().filter(|c| c.same_way).collect();
    same.sort_by_cached_key(|c| match node(c.over) {
        Node::Unit(unit) => (units[unit as usize].light, unit, 0, c.over),
        Node::Triangle(t) => rank(placed, units, t),
    });
    for stack in same.chunk_by(|a, b| node(a.over) == node(b.over)) {
        let over = node(stack[0].over);
        let step = stack.iter().map(|c| c.apart).fold(0.0, f64::max);
        let below: Vec<f64> = stack
            .iter()
            .filter(|c| node(c.under) != over)
            .map(|c| heights.get(&node(c.under)).copied().unwrap_or(0.0))
            .collect();
        let top = below.iter().copied().fold(0.0, f64::max) + step;
        let own = heights.get(&over).copied().unwrap_or(0.0);
        let mut height = own.max(top);
        if height > LAYERS * step {
            let free = |h: f64| below.iter().all(|b| (b - h).abs() > 0.5 * step);
            height = (1..)
                .map(|k| k as f64 * step)
                .find(|&h| free(h))
                .unwrap_or(height);
        }
        heights.insert(over, height);
    }
    heights
}
