//! Fills a flat shape (an outline and its holes) with four-sided polygons
//! only, and as few of them as it can (#3108, Operandi's own extra).
//!
//! How it works:
//! 1. The shape is cut into triangles (`quad_fill_triangles.rs`).
//! 2. Small groups of neighbouring triangles are tried as "tiles": each is
//!    filled with quads on its own (`quad_fill_tile.rs`), if need be with a
//!    new point on the outline or one in the middle.
//! 3. The cheapest set of tiles that covers the shape is picked. Triangles
//!    of a shape without inner points form a tree once each hole is cut
//!    open, so this is exact for the cuts chosen, and no search by luck.
//! 4. Should a triangle be left over, the outline across from it gets new
//!    points (`quad_fill_outline.rs`) and the shape is tried again.
//! 5. Should even that fail, every polygon is split at the
//!    middle of its edges, which always works and makes about four times
//!    as many.
//!
//! The outline never changes shape: new outline points lie on its straight
//! pieces. They are listed in `loops`, so walls built along the outline
//! share them.
use crate::geometry::polygon_maths::signed_area;
use crate::geometry::quad_fill_outline as outline;
use crate::geometry::quad_fill_tile::{Corner, Edge, Ring, TileFill, fill_tile};
use crate::geometry::quad_fill_triangles::{OUTLINE, Triangles, triangulate};
use glam::DVec2;
use std::collections::HashMap;
use std::rc::Rc;

/// Most triangles in one tile. Bigger tiles find better fills but take
/// longer; the second number is only tried when the first leaves triangles.
const TILE_SIZES: [usize; 2] = [6, 8];
/// Cost of a triangle no tile covers: more than any real fill.
const LEFT_OVER: f64 = 1e4;
/// Times the outline is evened out when triangles are left over.
const MAX_EVENING: usize = 8;
/// Times the whole shape is solved again with a hole cut open elsewhere.
const MAX_CUT_TRIES: usize = 8;

/// A shape filled with quads, all counter-clockwise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuadFill {
    /// The given points and the new ones.
    pub points: Vec<DVec2>,
    pub quads: Vec<[u32; 4]>,
    /// The outline, then the holes, with the new points on them.
    pub loops: Vec<Vec<u32>>,
    /// Whether the last resort (step 5) was needed.
    pub split: bool,
}

/// Fills what a set of closed outlines draws, whichever way they run:
/// an outline inside an odd number of others is a hole. One that sticks out
/// of another isn't inside it: fonts draw some accents (the cedilla of Ç)
/// as a second shape over the letter. `None` when a shape can't be filled.
pub fn quad_fill_outlines(outlines: &[Vec<DVec2>]) -> Option<QuadFill> {
    let n = outlines.len();
    let size: Vec<f64> = outlines.iter().map(|o| signed_area(o).abs()).collect();
    // The outlines each one is inside of.
    let around: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| size[j] > size[i] && !outline::sticks_out(&outlines[i], &outlines[j]))
                .collect()
        })
        .collect();
    let running = |i: usize, left: bool| {
        let mut o = outlines[i].clone();
        if (signed_area(&o) > 0.) != left {
            o.reverse();
        }
        o
    };
    let mut fill = QuadFill::default();
    for i in (0..n).filter(|&i| around[i].len().is_multiple_of(2)) {
        let holes: Vec<Vec<DVec2>> = (0..n)
            .filter(|&j| around[j].len() == around[i].len() + 1 && around[j].contains(&i))
            .map(|j| running(j, false))
            .collect();
        fill.add(quad_fill(&running(i, true), &holes)?);
    }
    Some(fill)
}

impl QuadFill {
    /// Puts another fill beside this one.
    pub fn add(&mut self, other: QuadFill) {
        let base = self.points.len() as u32;
        self.points.extend(other.points);
        self.quads
            .extend(other.quads.iter().map(|q| q.map(|i| base + i)));
        self.loops.extend(
            other
                .loops
                .iter()
                .map(|l| l.iter().map(|i| base + i).collect::<Vec<u32>>()),
        );
        self.split |= other.split;
    }
}

/// Fills one shape. `outer` runs counter-clockwise and `holes` clockwise.
/// `None` when it can't be filled (an outline that crosses itself).
pub fn quad_fill(outer: &[DVec2], holes: &[Vec<DVec2>]) -> Option<QuadFill> {
    let mut rings: Vec<Vec<DVec2>> = std::iter::once(outer)
        .chain(holes.iter().map(Vec::as_slice))
        .map(<[DVec2]>::to_vec)
        .collect();
    let (triangles, solution) = solve(&mut rings)?;
    let fill = Builder::new(&triangles).build(&solution);
    let area: f64 = rings.iter().map(|r| signed_area(r)).sum();
    let filled: f64 = fill
        .quads
        .iter()
        .map(|q| signed_area(&q.map(|i| fill.points[i as usize])))
        .sum();
    ((area - filled).abs() <= area.abs() * 1e-6).then_some(fill)
}

/// Solves the shape, evening out its outline while triangles are left over.
/// `rings` ends up as the outline that was solved.
fn solve(rings: &mut Vec<Vec<DVec2>>) -> Option<(Triangles, Solution)> {
    let given = triangulate(rings)?;
    let first = Solver::new(&given, TILE_SIZES[0]).solve();
    if first.cost < LEFT_OVER {
        return Some((given, first));
    }
    let mut evened = rings.clone();
    let mut left = first.left_over(&given);
    for _ in 0..MAX_EVENING {
        if !outline::even_out(&mut evened, &left) {
            break;
        }
        let Some(triangles) = triangulate(&evened) else {
            break;
        };
        let solution = Solver::new(&triangles, TILE_SIZES[0]).solve();
        if solution.cost < LEFT_OVER {
            *rings = evened;
            return Some((triangles, solution));
        }
        left = solution.left_over(&triangles);
    }
    // Evening out didn't help, and would only add polygons to the last
    // resort.
    let bigger = Solver::new(&given, TILE_SIZES[1]).solve();
    Some((given, bigger))
}

/// The tiles picked: their triangles and how each is filled (`None` for a
/// triangle left over).
struct Solution {
    cost: f64,
    tiles: Vec<(u32, Option<Rc<TileFill>>)>,
}

impl Solution {
    /// The corners of the triangles left over.
    fn left_over(&self, mesh: &Triangles) -> Vec<u32> {
        self.tiles
            .iter()
            .filter(|(_, fill)| fill.is_none())
            .flat_map(|(t, _)| mesh.corners[*t as usize])
            .collect()
    }
}

struct Solver<'a> {
    mesh: &'a Triangles,
    size: usize,
    /// Tiles already filled, by their sorted triangles.
    known: HashMap<Vec<u32>, Option<Rc<TileFill>>>,
}

/// An inner edge: two triangles.
type Link = (u32, u32);

impl<'a> Solver<'a> {
    fn new(mesh: &'a Triangles, size: usize) -> Self {
        Self {
            mesh,
            size,
            known: HashMap::new(),
        }
    }

    /// The best solution found over where to cut each hole open.
    fn solve(mut self) -> Solution {
        let (mut tree, mut cuts) = self.spanning_tree();
        let mut best = self.cover(&tree);
        let mut tries = MAX_CUT_TRIES;
        for cut in 0..cuts.len() {
            let ring = path(&tree, self.mesh.corners.len(), cuts[cut]);
            // Evenly spread places along the ring when there are many.
            let step = ring.len().div_ceil((tries / (cuts.len() - cut)).max(1));
            for link in ring.into_iter().step_by(step.max(1)) {
                if tries == 0 {
                    break;
                }
                tries -= 1;
                let mut other: Vec<Link> = tree.iter().copied().filter(|l| *l != link).collect();
                other.push(cuts[cut]);
                let solved = self.cover(&other);
                if solved.cost < best.cost - 1e-9 {
                    best = solved;
                    tree = other;
                    cuts[cut] = link;
                    // The ring's other links stay on the same ring.
                }
            }
        }
        best
    }

    /// Every inner edge, split into a tree that reaches all triangles and
    /// the edges left out (one per hole), which are the shortest: a cut
    /// straight across a stroke is a good edge to keep.
    fn spanning_tree(&self) -> (Vec<Link>, Vec<Link>) {
        let m = self.mesh;
        let mut links: Vec<(f64, Link)> = Vec::new();
        for (t, near) in m.near.iter().enumerate() {
            for (k, &n) in near.iter().enumerate() {
                if n != OUTLINE && (t as u32) < n {
                    let [a, b] = m.edge(t as u32, k).map(|i| m.points[i as usize]);
                    links.push((a.distance_squared(b), (t as u32, n)));
                }
            }
        }
        links.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut root: Vec<u32> = (0..m.corners.len() as u32).collect();
        fn find(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        let (mut tree, mut cuts) = (Vec::new(), Vec::new());
        for (_, link) in links {
            let (a, b) = (find(&mut root, link.0), find(&mut root, link.1));
            if a == b {
                cuts.push(link);
            } else {
                root[a as usize] = b;
                tree.push(link);
            }
        }
        (tree, cuts)
    }

    /// The cheapest cover of a tree of triangles, from the leaves up.
    fn cover(&mut self, tree: &[Link]) -> Solution {
        let n = self.mesh.corners.len();
        let near = neighbours(tree, n);
        // Parents before children.
        let mut order = vec![0u32];
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut seen = vec![false; n];
        seen[0] = true;
        let mut i = 0;
        while i < order.len() {
            let t = order[i];
            i += 1;
            for &c in &near[t as usize] {
                if !seen[c as usize] {
                    seen[c as usize] = true;
                    children[t as usize].push(c);
                    order.push(c);
                }
            }
        }
        let mut cost = vec![0.; n];
        let mut pick: Vec<(Vec<u32>, Option<Rc<TileFill>>)> = vec![Default::default(); n];
        for &top in order.iter().rev() {
            let below: f64 = children[top as usize]
                .iter()
                .map(|&c| cost[c as usize])
                .sum();
            let mut best = (LEFT_OVER + below, (vec![top], None));
            let mut tiles = Vec::new();
            grow(
                &children,
                self.size,
                &mut vec![top],
                &children[top as usize],
                &mut tiles,
            );
            for tile in tiles {
                let hanging: f64 = tile
                    .iter()
                    .flat_map(|&t| &children[t as usize])
                    .filter(|c| !tile.contains(c))
                    .map(|&c| cost[c as usize])
                    .sum();
                if hanging >= best.0 {
                    continue;
                }
                if let Some(fill) = self.fill(&tile)
                    && fill.cost + hanging < best.0
                {
                    best = (fill.cost + hanging, (tile, Some(fill)));
                }
            }
            cost[top as usize] = best.0;
            pick[top as usize] = best.1;
        }
        let mut tiles = Vec::new();
        let mut open = vec![0u32];
        while let Some(top) = open.pop() {
            let (tile, fill) = std::mem::take(&mut pick[top as usize]);
            for &t in &tile {
                open.extend(children[t as usize].iter().filter(|c| !tile.contains(c)));
            }
            tiles.push((top, fill));
        }
        Solution {
            cost: cost[0],
            tiles,
        }
    }

    fn fill(&mut self, tile: &[u32]) -> Option<Rc<TileFill>> {
        let mut key = tile.to_vec();
        key.sort_unstable();
        if let Some(hit) = self.known.get(&key) {
            return hit.clone();
        }
        let fill = fill_tile(&self.ring(tile)).map(Rc::new);
        self.known.insert(key, fill.clone());
        fill
    }

    /// The tile's border, counter-clockwise. Its triangles hang together by
    /// shared edges, one fewer than there are triangles, unless the tile
    /// closes round a hole: then one shared edge is on the border twice.
    fn ring(&self, tile: &[u32]) -> Ring {
        let mut ring = Ring::default();
        let mut used = vec![tile[0]];
        for k in 0..3 {
            self.walk(tile, tile[0], k, &mut used, &mut ring);
        }
        ring
    }

    fn walk(&self, tile: &[u32], t: u32, k: usize, used: &mut Vec<u32>, ring: &mut Ring) {
        let n = self.mesh.near[t as usize][k];
        if n != OUTLINE && tile.contains(&n) && !used.contains(&n) {
            used.push(n);
            let back = (0..3)
                .find(|&j| self.mesh.near[n as usize][j] == t)
                .expect("neighbours know each other");
            self.walk(tile, n, (back + 1) % 3, used, ring);
            self.walk(tile, n, (back + 2) % 3, used, ring);
            return;
        }
        let [a, b] = self.mesh.edge(t, k);
        ring.points.push((a, self.mesh.points[a as usize]));
        ring.edges.push((n == OUTLINE).then_some([a, b]));
    }
}

fn neighbours(tree: &[Link], n: usize) -> Vec<Vec<u32>> {
    let mut near = vec![Vec::new(); n];
    for &(a, b) in tree {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    near
}

/// The tree's links from one end of `cut` to the other.
fn path(tree: &[Link], n: usize, cut: Link) -> Vec<Link> {
    let near = neighbours(tree, n);
    let mut from = vec![u32::MAX; n];
    from[cut.0 as usize] = cut.0;
    let mut open = vec![cut.0];
    while let Some(t) = open.pop() {
        for &c in &near[t as usize] {
            if from[c as usize] == u32::MAX {
                from[c as usize] = t;
                open.push(c);
            }
        }
    }
    let mut out = Vec::new();
    let mut t = cut.1;
    while t != cut.0 {
        let f = from[t as usize];
        out.push((t.min(f), t.max(f)));
        t = f;
    }
    out
}

/// Every connected group of up to `size` triangles that holds the ones in
/// `tile`, each once; `open` are the triangles that may be added.
fn grow(
    children: &[Vec<u32>],
    size: usize,
    tile: &mut Vec<u32>,
    open: &[u32],
    out: &mut Vec<Vec<u32>>,
) {
    out.push(tile.clone());
    if tile.len() == size {
        return;
    }
    for (i, &t) in open.iter().enumerate() {
        let mut next = open[i + 1..].to_vec();
        next.extend(&children[t as usize]);
        tile.push(t);
        grow(children, size, tile, &next, out);
        tile.pop();
    }
}

/// Puts the picked tiles together as one fill.
struct Builder<'a> {
    mesh: &'a Triangles,
    fill: QuadFill,
    /// The point after each outline point.
    next: Vec<u32>,
    /// New points on an outline edge: how far along it, and the point.
    on_edge: HashMap<Edge, Vec<(f64, u32)>>,
}

impl<'a> Builder<'a> {
    fn new(mesh: &'a Triangles) -> Self {
        let mut next = vec![0; mesh.points.len()];
        for l in &mesh.loops {
            for (i, &p) in l.iter().enumerate() {
                next[p as usize] = l[(i + 1) % l.len()];
            }
        }
        Self {
            mesh,
            fill: QuadFill {
                points: mesh.points.clone(),
                loops: mesh.loops.clone(),
                ..Default::default()
            },
            next,
            on_edge: HashMap::new(),
        }
    }

    fn build(mut self, solution: &Solution) -> QuadFill {
        let mut triangles = Vec::new();
        for (top, fill) in &solution.tiles {
            let Some(fill) = fill else {
                triangles.push(self.mesh.corners[*top as usize]);
                continue;
            };
            let extra: Vec<u32> = fill.extra.iter().map(|e| self.point(e)).collect();
            self.fill.quads.extend(fill.quads.iter().map(|q| {
                q.map(|c| match c {
                    Corner::Given(p) => p,
                    Corner::Extra(i) => extra[i],
                })
            }));
        }
        if !triangles.is_empty() {
            self.split_all(&triangles);
        }
        self.write_loops();
        self.fill
    }

    /// A tile's new point.
    fn point(&mut self, extra: &(DVec2, Option<(Edge, f64)>)) -> u32 {
        let index = self.fill.points.len() as u32;
        self.fill.points.push(extra.0);
        if let Some((edge, along)) = extra.1 {
            self.on_edge.entry(edge).or_default().push((along, index));
        }
        index
    }

    fn write_loops(&mut self) {
        for l in &mut self.fill.loops {
            let given = std::mem::take(l);
            for p in given {
                l.push(p);
                if let Some(new) = self.on_edge.get_mut(&[p, self.next[p as usize]]) {
                    new.sort_by(|a, b| a.0.total_cmp(&b.0));
                    l.extend(new.iter().map(|n| n.1));
                }
            }
        }
    }

    /// The last resort: every polygon becomes one quad per corner, from the
    /// corner to the middles of its two edges and the polygon's middle.
    fn split_all(&mut self, triangles: &[[u32; 3]]) {
        self.write_loops();
        self.on_edge.clear();
        let mut border: HashMap<Edge, ()> = HashMap::new();
        for l in &self.fill.loops {
            for (i, &p) in l.iter().enumerate() {
                border.insert([p, l[(i + 1) % l.len()]], ());
            }
        }
        self.next = vec![0; self.fill.points.len()];
        for edge in border.keys() {
            self.next[edge[0] as usize] = edge[1];
        }
        let polygons: Vec<Vec<u32>> = std::mem::take(&mut self.fill.quads)
            .iter()
            .map(|q| q.to_vec())
            .chain(triangles.iter().map(|t| t.to_vec()))
            .collect();
        let mut middles: HashMap<Edge, u32> = HashMap::new();
        for poly in &polygons {
            let n = poly.len();
            let sum: DVec2 = poly.iter().map(|&p| self.fill.points[p as usize]).sum();
            let centre = self.point(&(sum / n as f64, None));
            let mut mids = Vec::with_capacity(n);
            for i in 0..n {
                let edge = [poly[i], poly[(i + 1) % n]];
                let key = [edge[0].min(edge[1]), edge[0].max(edge[1])];
                let mid = match middles.get(&key) {
                    Some(&m) => m,
                    None => {
                        let [a, b] = edge.map(|p| self.fill.points[p as usize]);
                        let on = border.contains_key(&edge).then_some((edge, 0.5));
                        let m = self.point(&(a.lerp(b, 0.5), on));
                        middles.insert(key, m);
                        m
                    }
                };
                mids.push(mid);
            }
            for i in 0..n {
                let before = mids[(i + n - 1) % n];
                self.fill.quads.push([poly[i], mids[i], centre, before]);
            }
        }
        self.fill.split = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(p: &[(f64, f64)]) -> Vec<DVec2> {
        p.iter().map(|&(x, y)| DVec2::new(x, y)).collect()
    }
    fn square(at: f64, size: f64) -> Vec<DVec2> {
        let (a, b) = (at, at + size);
        points(&[(a, a), (b, a), (b, b), (a, b)])
    }
    /// Every quad is convex, the area is `area`, and the edges with one
    /// quad are exactly the loops.
    fn check(fill: &QuadFill, area: f64) {
        let mut sum = 0.;
        let mut edges = std::collections::HashSet::new();
        for q in &fill.quads {
            let p = q.map(|i| fill.points[i as usize]);
            for i in 0..4 {
                let (a, b, c) = (p[i], p[(i + 1) % 4], p[(i + 2) % 4]);
                assert!((b - a).perp_dot(c - b) > 0., "{p:?} isn't convex");
                assert!(edges.insert((q[i], q[(i + 1) % 4])), "an edge twice");
            }
            sum += signed_area(&p);
        }
        assert!((sum - area).abs() < 1e-9 * area, "{sum} isn't {area}");
        let mut open = edges
            .iter()
            .filter(|e| !edges.contains(&(e.1, e.0)))
            .count();
        for l in &fill.loops {
            for (i, &a) in l.iter().enumerate() {
                assert!(edges.contains(&(a, l[(i + 1) % l.len()])));
                open -= 1;
            }
        }
        assert_eq!(open, 0);
    }

    #[test]
    fn a_square_stays_one_quad_and_an_l_is_two() {
        assert_eq!(quad_fill(&square(0., 1.), &[]).unwrap().quads.len(), 1);
        let l = points(&[(0., 0.), (3., 0.), (3., 1.), (1., 1.), (1., 3.), (0., 3.)]);
        let fill = quad_fill(&l, &[]).unwrap();
        check(&fill, 5.);
        assert_eq!((fill.quads.len(), fill.points.len()), (2, 6));
    }

    #[test]
    fn a_square_hole_is_framed_by_four_quads() {
        let fill = quad_fill_outlines(&[square(0., 3.), square(1., 1.)]).unwrap();
        check(&fill, 8.);
        assert_eq!((fill.quads.len(), fill.loops.len()), (4, 2));
    }

    #[test]
    fn a_triangle_gets_new_outline_points_but_keeps_its_shape() {
        let fill = quad_fill(&points(&[(0., 0.), (4., 0.), (1., 3.)]), &[]).unwrap();
        check(&fill, 6.);
        assert!(fill.quads.len() <= 3);
        assert!(fill.loops[0].len() > 3);
    }

    #[test]
    fn points_along_a_straight_side_are_all_used() {
        let shape = points(&[(0., 0.), (1., 0.), (2., 0.), (3., 0.), (3., 1.), (0., 1.)]);
        let fill = quad_fill(&shape, &[]).unwrap();
        check(&fill, 3.);
        assert!((0..6).all(|i| fill.quads.iter().flatten().any(|&p| p == i)));
    }

    #[test]
    fn overlapping_shapes_are_not_holes() {
        let fill = quad_fill_outlines(&[square(0., 3.), square(2., 2.)]).unwrap();
        check(&fill, 13.);
    }

    #[test]
    fn a_crossing_outline_is_refused() {
        let bow = points(&[(0., 0.), (3., 2.), (3., 0.), (0., 3.)]);
        assert_eq!(quad_fill(&bow, &[]), None);
    }
}
