//! TypeOp tessellation: glyph outlines flattened to contours, sorted into
//! outer shapes and their holes, and filled with triangles.
//!
//! Ported from the TypeOp kit (`outlines.py`, `tessellate.py`): curves are
//! flattened adaptively (more steps for longer curves, by a chord tolerance
//! relative to the capital height), nesting decides outer or hole (even
//! depth outer, odd a hole), and every glyph is tessellated once in font
//! units and cached: a placed glyph only scales and moves the cached
//! points.
use crate::geometry::quad_fill::quad_fill_outlines;
use crate::typeop_fonts::FontFace;
use glam::DVec2;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A glyph's cap: points in font units, counter-clockwise triangles, its
/// contours (outer counter-clockwise, holes clockwise) and its border
/// edges as the triangles wind them (walls face outwards along them).
#[derive(Debug, Default)]
pub struct GlyphCap {
    pub points: Vec<DVec2>,
    pub triangles: Vec<[u32; 3]>,
    /// The fill as quads instead (`quad_cap`); `triangles` is empty then.
    pub quads: Vec<[u32; 4]>,
    pub loops: Vec<Vec<u32>>,
    pub border: Vec<[u32; 2]>,
}

struct Flatten {
    tolerance: f64,
    contours: Vec<Vec<DVec2>>,
    current: Vec<DVec2>,
}
impl Flatten {
    fn steps(&self, pts: &[DVec2]) -> usize {
        let len: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        (((len / self.tolerance).sqrt() as usize) + 2).clamp(2, 64)
    }
    fn last(&self) -> DVec2 {
        self.current.last().copied().unwrap_or_default()
    }
}
fn p(x: f32, y: f32) -> DVec2 {
    DVec2::new(f64::from(x), f64::from(y))
}
impl ttf_parser::OutlineBuilder for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.current.push(p(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.current.push(p(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, c, p1) = (self.last(), p(x1, y1), p(x, y));
        let n = self.steps(&[p0, c, p1]);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let s = 1. - t;
            self.current.push(p0 * s * s + c * 2. * s * t + p1 * t * t);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, c1, c2, p1) = (self.last(), p(x1, y1), p(x2, y2), p(x, y));
        let n = self.steps(&[p0, c1, c2, p1]);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let s = 1. - t;
            self.current
                .push(p0 * s * s * s + c1 * 3. * s * s * t + c2 * 3. * s * t * t + p1 * t * t * t);
        }
    }
    fn close(&mut self) {
        let mut c = std::mem::take(&mut self.current);
        c.dedup_by(|a, b| a.distance_squared(*b) < 1e-18);
        while c.len() > 1 && c[0].distance_squared(*c.last().expect("len > 1")) < 1e-18 {
            c.pop();
        }
        if c.len() >= 3 && signed_area(&c).abs() > 1e-12 {
            self.contours.push(c);
        }
    }
}

pub use crate::geometry::polygon_maths::signed_area;

fn inside(pt: DVec2, c: &[DVec2]) -> bool {
    let mut odd = false;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        if (a.y > pt.y) != (b.y > pt.y) {
            let t = (pt.y - a.y) / (b.y - a.y);
            if pt.x < a.x + t * (b.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

fn oriented(mut c: Vec<DVec2>, ccw: bool) -> Vec<DVec2> {
    if (signed_area(&c) > 0.) != ccw {
        c.reverse();
    }
    c
}

/// An outer contour and its holes.
pub struct Group {
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
}

/// Contours sorted into outer shapes and holes by nesting depth.
pub fn classify(contours: Vec<Vec<DVec2>>) -> Vec<Group> {
    let n = contours.len();
    let areas: Vec<f64> = contours.iter().map(|c| signed_area(c).abs()).collect();
    let containers: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| i != j && areas[j] >= areas[i] && inside(contours[i][0], &contours[j]))
                .collect()
        })
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]));
    let mut groups: Vec<Group> = Vec::new();
    let mut group_of: HashMap<usize, usize> = HashMap::new();
    let mut contours: Vec<Option<Vec<DVec2>>> = contours.into_iter().map(Some).collect();
    for i in order {
        let c = contours[i].take().expect("each contour once");
        if containers[i].len().is_multiple_of(2) {
            group_of.insert(i, groups.len());
            groups.push(Group {
                outer: oriented(c, true),
                holes: Vec::new(),
            });
            continue;
        }
        // The smallest container that is an outer shape owns the hole.
        let owner = containers[i]
            .iter()
            .filter(|j| group_of.contains_key(j))
            .min_by(|&&a, &&b| areas[a].total_cmp(&areas[b]));
        if let Some(j) = owner {
            groups[group_of[j]].holes.push(oriented(c, false));
        }
    }
    groups
}

impl GlyphCap {
    /// The fill's polygons, counter-clockwise.
    pub fn polygons(&self) -> impl Iterator<Item = &[u32]> {
        let triangles = self.triangles.iter().map(<[u32; 3]>::as_slice);
        triangles.chain(self.quads.iter().map(<[u32; 4]>::as_slice))
    }
}

/// Every edge used by exactly one triangle, as the triangle winds it.
fn border_edges(tris: &[[u32; 3]]) -> Vec<[u32; 2]> {
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if count[&(a.min(b), a.max(b))] == 1 {
                out.push([a, b]);
            }
        }
    }
    out
}

fn tessellate(contours: Vec<Vec<DVec2>>) -> GlyphCap {
    let mut cap = GlyphCap::default();
    for group in classify(contours) {
        let base = cap.points.len() as u32;
        let mut holes: Vec<u32> = Vec::new();
        let mut local: Vec<DVec2> = Vec::new();
        for (ri, ring) in std::iter::once(&group.outer)
            .chain(&group.holes)
            .enumerate()
        {
            if ri > 0 {
                holes.push(local.len() as u32);
            }
            let start = base + local.len() as u32;
            cap.loops.push((start..start + ring.len() as u32).collect());
            local.extend(ring);
        }
        let mut tris: Vec<u32> = Vec::new();
        earcut::Earcut::new().earcut(local.iter().map(|p| [p.x, p.y]), &holes, &mut tris);
        for t in tris.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| local[i as usize]);
            let area = (b - a).perp_dot(c - a);
            if area.abs() <= 1e-9 {
                continue;
            }
            let t = if area > 0. {
                [t[0], t[1], t[2]]
            } else {
                [t[0], t[2], t[1]]
            };
            cap.triangles.push(t.map(|i| base + i));
        }
        cap.points.extend(local);
    }
    cap.border = border_edges(&cap.triangles);
    cap
}

/// The cap filled with quads only. Its outline has the quads' new points,
/// so walls built on `border` share them. A glyph whose outline crosses
/// itself can't be filled that way and keeps its triangles.
fn quad_cap(contours: Vec<Vec<DVec2>>) -> GlyphCap {
    let Some(fill) = quad_fill_outlines(&contours) else {
        return tessellate(contours);
    };
    let border = (fill.loops.iter())
        .flat_map(|l| (0..l.len()).map(|i| [l[i], l[(i + 1) % l.len()]]))
        .collect();
    GlyphCap {
        points: fill.points,
        quads: fill.quads,
        loops: fill.loops,
        border,
        ..Default::default()
    }
}

/// A box for a glyph with no outline (a missing letter's tofu).
fn notdef_box(face: &FontFace) -> Vec<Vec<DVec2>> {
    let (w, h) = (face.units_per_em * 0.5, face.cap_height);
    vec![vec![
        DVec2::ZERO,
        DVec2::new(w, 0.),
        DVec2::new(w, h),
        DVec2::new(0., h),
    ]]
}

/// The glyph's cap in font units, cached per face, glyph, tolerance and
/// fill (`quads`: quads only, instead of triangles).
/// `tolerance_rel` is the chord error relative to the capital height.
pub fn glyph_cap(face: &FontFace, glyph: u16, tolerance_rel: f64, quads: bool) -> Arc<GlyphCap> {
    type Key = (String, u16, u64, bool);
    static CACHE: OnceLock<Mutex<HashMap<Key, Arc<GlyphCap>>>> = OnceLock::new();
    let tol = (face.cap_height * tolerance_rel).max(0.5);
    let key = (face.key.clone(), glyph, (tol * 1000.).round() as u64, quads);
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return hit;
    }
    let shaper = face.shaper();
    let mut pen = Flatten {
        tolerance: tol,
        contours: Vec::new(),
        current: Vec::new(),
    };
    let drawn = shaper.outline_glyph(ttf_parser::GlyphId(glyph), &mut pen);
    ttf_parser::OutlineBuilder::close(&mut pen);
    let contours = if drawn.is_none() && glyph == 0 {
        notdef_box(face)
    } else {
        pen.contours
    };
    let cap = Arc::new(if quads {
        quad_cap(contours)
    } else {
        tessellate(contours)
    });
    if let Ok(mut c) = cache.lock() {
        c.insert(key, cap.clone());
    }
    cap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeop_fonts::{DEFAULT_REGULAR, face};

    fn cap_of(ch: char) -> Arc<GlyphCap> {
        let f = face(DEFAULT_REGULAR).unwrap();
        let g = f.shaper().glyph_index(ch).unwrap().0;
        glyph_cap(&f, g, 0.003, false)
    }

    #[test]
    fn letters_with_holes_fill_around_them() {
        let o = cap_of('O');
        assert_eq!(o.loops.len(), 2, "outer and hole");
        // The filled area is the ring, not the whole disc.
        let tri_area: f64 = o
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| o.points[i as usize]);
                (b - a).perp_dot(c - a) / 2.
            })
            .sum();
        let outer = signed_area(
            &o.loops[0]
                .iter()
                .map(|&i| o.points[i as usize])
                .collect::<Vec<_>>(),
        );
        let hole = signed_area(
            &o.loops[1]
                .iter()
                .map(|&i| o.points[i as usize])
                .collect::<Vec<_>>(),
        );
        assert!(outer > 0. && hole < 0.);
        assert!((tri_area - (outer + hole)).abs() < outer * 1e-6);
        assert!(o.triangles.iter().all(|t| {
            let [a, b, c] = t.map(|i| o.points[i as usize]);
            (b - a).perp_dot(c - a) > 0.
        }));
        // The border is closed: every point on it is entered as often as left.
        assert!(!o.border.is_empty() && o.border.len() <= o.points.len());
        let mut degree = std::collections::HashMap::<u32, i32>::new();
        for [a, b] in &o.border {
            *degree.entry(*a).or_default() += 1;
            *degree.entry(*b).or_default() -= 1;
        }
        assert!(degree.values().all(|&d| d == 0));
    }

    #[test]
    fn finer_tolerance_gives_more_points_and_space_is_empty() {
        let f = face(DEFAULT_REGULAR).unwrap();
        let g = f.shaper().glyph_index('S').unwrap().0;
        assert!(
            glyph_cap(&f, g, 0.0005, false).points.len()
                > glyph_cap(&f, g, 0.01, false).points.len()
        );
        assert!(cap_of(' ').triangles.is_empty());
    }
}
