//! Weights, colours, morphs and other point maps on a Boolean's cut points
//! (BOOL-13, BTY-50 to 53). The shared rebuild carries what belongs to a
//! corner; here the new points get their values.
//!
//! A new corner has the value its place had on the uncut side. A point on
//! the cut line then holds two: the target's, which the point itself keeps,
//! and the cutter's, which its own polygons' corners keep.
use crate::geometry::mesh_carry::rebuilt::{Blended, weighted, weighted_values};
use crate::geometry::mesh_carry::{CornerBlend, OutFace};
use crate::{Mesh, MeshAttributes};
use glam::{DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Values nearer than this are one: two polygons at an edge work its value
/// out apart, each to the last digit but one.
const SAME: f64 = 1e-9;

type PointMap<T> = BTreeMap<u32, T>;
type CornerRows<T> = Vec<Vec<Option<T>>>;

/// A result corner that isn't an input's point with that point's own data.
struct Cut {
    face: usize,
    corner: usize,
    point: u32,
    /// The input corners its place lies between.
    from: CornerBlend,
}

/// The [`Cut`] corners of a result, the target's first.
pub(crate) struct Cuts(Vec<Cut>);

impl Cuts {
    /// Those of `faces`, the polygons `old` is about to be rebuilt from;
    /// `cutter` lists the polygons whose values come second.
    pub(crate) fn of(faces: &[OutFace], old: &Mesh, cutter: &HashSet<usize>) -> Self {
        if !has_point_maps(&old.attributes) {
            return Self(Vec::new());
        }
        let mut cuts = Vec::new();
        for (face, f) in faces.iter().enumerate() {
            for (corner, (&point, donor)) in f.vertices.iter().zip(&f.donors).enumerate() {
                let from = match donor {
                    Some((f, c)) if old.faces[*f].vertices[*c] == point => continue,
                    Some(donor) => vec![(*donor, 1.)],
                    None => match f.blends.get(corner) {
                        Some(Some(blend)) => blend.clone(),
                        _ => continue,
                    },
                };
                cuts.push(Cut {
                    face,
                    corner,
                    point,
                    from,
                });
            }
        }
        cuts.sort_by_key(|c| cutter.contains(&faces[c.face].template));
        Self(cuts)
    }

    /// Gives the points of `mesh`, just rebuilt from `old`, their values.
    pub(crate) fn fill(&self, mesh: &mut Mesh, old: &Mesh) {
        if self.0.is_empty() {
            return;
        }
        let sides: Vec<usize> = mesh.faces.iter().map(|f| f.vertices.len()).collect();
        let a = &mut *mesh.attributes;
        let from = &*old.attributes;
        self.both(
            old,
            (&from.point_weights, &from.corner_weights),
            (&mut a.point_weights, &mut a.corner_weights),
            (&sides, |a: f64, b| (a - b).abs()),
        );
        self.both(
            old,
            (&from.point_colors, &from.corner_colors),
            (&mut a.point_colors, &mut a.corner_colors),
            (&sides, |a: DVec4, b| (a - b).abs().max_element()),
        );
        for (name, map) in &mut a.point_uvs {
            let before = &from.point_uvs[name];
            self.points(old, map, |(f, c)| before.get(&point(old, f, c)).copied());
        }
        for (name, map) in &mut a.typed_maps {
            let before = &from.typed_maps[name].points;
            let value = |&((f, c), w): &((usize, usize), f64)| {
                before.get(&point(old, f, c)).map(|v| (v, w))
            };
            for cut in self.new_points(old) {
                put(
                    map.points.entry(cut.point),
                    weighted_values(cut.from.iter().map(value)),
                );
            }
        }
        for (name, map) in &mut a.relative_morphs {
            let absolute = from.absolute_morphs.contains(name);
            self.morph(old, &from.relative_morphs[name], map, absolute);
        }
    }

    /// The first corner at each new point: the target's, if it has one.
    fn new_points<'a>(&'a self, old: &Mesh) -> impl Iterator<Item = &'a Cut> {
        let base = old.vertices.len() as u32;
        let mut seen = HashSet::new();
        (self.0.iter()).filter(move |c| c.point >= base && seen.insert(c.point))
    }

    /// Fills one point map from the value `at` each input corner.
    fn points<T: Blended>(
        &self,
        old: &Mesh,
        map: &mut PointMap<T>,
        at: impl Fn((usize, usize)) -> Option<T>,
    ) {
        for cut in self.new_points(old) {
            let value = weighted(cut.from.iter().map(|&(corner, w)| (at(corner), w)));
            put(map.entry(cut.point), value);
        }
    }

    /// Maps whose corners can have values of their own over their point's:
    /// the points as [`Self::points`], then each corner that differs.
    #[allow(clippy::type_complexity)]
    fn both<T: Blended>(
        &self,
        old: &Mesh,
        from: (
            &BTreeMap<String, PointMap<T>>,
            &BTreeMap<String, CornerRows<T>>,
        ),
        to: (
            &mut BTreeMap<String, PointMap<T>>,
            &mut BTreeMap<String, CornerRows<T>>,
        ),
        (sides, apart): (&[usize], impl Fn(T, T) -> f64),
    ) {
        let names: BTreeSet<&String> = from.0.keys().chain(from.1.keys()).collect();
        for name in names {
            let (points, corners) = (from.0.get(name), from.1.get(name));
            let at = |(f, c): (usize, usize)| {
                let own = corners.and_then(|rows| rows.get(f)?.get(c).copied().flatten());
                own.or_else(|| points?.get(&point(old, f, c)).copied())
            };
            // A map with corner values only stays one.
            let mut unused = PointMap::new();
            let map = to.0.get_mut(name).unwrap_or(&mut unused);
            if points.is_some() {
                self.points(old, map, at);
            }
            let differs = |cut: &Cut| {
                let value = weighted(cut.from.iter().map(|&(corner, w)| (at(corner), w)))?;
                let same = map
                    .get(&cut.point)
                    .is_some_and(|&p| apart(p, value) <= SAME);
                Some((cut.face, cut.corner, (!same).then_some(value)))
            };
            let own: Vec<(usize, usize, Option<T>)> = self.0.iter().filter_map(differs).collect();
            if corners.is_none() && own.iter().all(|o| o.2.is_none()) {
                continue;
            }
            let rows = to.1.entry(name.clone()).or_default();
            if rows.len() != sides.len() {
                *rows = sides.iter().map(|&n| vec![None; n]).collect();
            }
            for (face, corner, value) in own {
                rows[face][corner] = value;
            }
        }
    }

    /// A morph: where an input point has no value it doesn't move, and a
    /// new point that wouldn't move gets none (MRF-41, MRF-45).
    fn morph(
        &self,
        old: &Mesh,
        before: &PointMap<DVec3>,
        map: &mut PointMap<DVec3>,
        absolute: bool,
    ) {
        for cut in self.new_points(old) {
            let points = cut.from.iter().map(|&((f, c), w)| (point(old, f, c), w));
            if !points.clone().any(|(p, _)| before.contains_key(&p)) {
                put(map.entry(cut.point), None);
                continue;
            }
            let still = |p: u32| match absolute {
                true => old.vertices[p as usize],
                false => DVec3::ZERO,
            };
            let value = |p: u32| Some(before.get(&p).copied().unwrap_or(still(p)));
            put(
                map.entry(cut.point),
                weighted(points.map(|(p, w)| (value(p), w))),
            );
        }
    }
}

fn point(old: &Mesh, face: usize, corner: usize) -> u32 {
    old.faces[face].vertices[corner]
}

fn put<T>(entry: std::collections::btree_map::Entry<'_, u32, T>, value: Option<T>) {
    use std::collections::btree_map::Entry;
    match (entry, value) {
        (entry, Some(value)) => drop(entry.insert_entry(value)),
        (Entry::Occupied(had), None) => drop(had.remove()),
        (Entry::Vacant(_), None) => {}
    }
}

fn has_point_maps(a: &MeshAttributes) -> bool {
    !(a.point_weights.is_empty()
        && a.corner_weights.is_empty()
        && a.point_colors.is_empty()
        && a.corner_colors.is_empty()
        && a.point_uvs.is_empty()
        && a.relative_morphs.is_empty()
        && a.typed_maps.is_empty())
}
