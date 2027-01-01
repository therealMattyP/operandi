//! Splitting one polygon along cut lines, for the drills and Slice's solids
//! (DRILL-16): the polygon's outline and the lines through it form a planar
//! graph, whose faces are the pieces. A piece with a hole is joined to its
//! outer edge by two bridges, giving two hole-free polygons (Q1 default).
use crate::Result;
use crate::drill::{area_2d, cross2, inside_2d, newell};
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashMap, HashSet};

/// One frame per polygon: 2D coordinates in its Newell plane, CCW.
pub(crate) struct Frame {
    pub(crate) o: DVec3,
    pub(crate) u: DVec3,
    pub(crate) v: DVec3,
}

impl Frame {
    pub(crate) fn new(points: &[DVec3]) -> Option<Self> {
        let n = newell(points);
        if n.length_squared() == 0. {
            return None;
        }
        let n = n.normalize();
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let o = points.iter().copied().sum::<DVec3>() / points.len() as f64;
        Some(Self { o, u, v })
    }
    pub(crate) fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new((p - self.o).dot(self.u), (p - self.o).dot(self.v))
    }
}

/// A node of one polygon's planar graph.
#[derive(Clone, Copy)]
pub(crate) struct Node {
    pub(crate) p: DVec2,
    pub(crate) p3: DVec3,
    /// Its mesh point, for boundary nodes (corners and edge cuts).
    pub(crate) id: Option<u32>,
}

/// The pieces of one polygon: node lists, CCW in the polygon's frame.
pub(crate) struct Cut {
    pub(crate) nodes: Vec<Node>,
    pub(crate) pieces: Vec<Vec<usize>>,
    /// The cut lines between nodes, when loose ends are tied.
    pub(crate) lines: Vec<(usize, usize)>,
}

/// Split one polygon. `boundary` is its outline with edge cuts, CCW;
/// `segments` the driver's crossings in 3D; `lift` maps a 2D point back
/// onto the polygon. A cut that ends inside the polygon separates nothing
/// and is dropped, or with `tie_ends` its loose ends are tied to the outline.
pub(crate) fn cut_polygon(
    boundary: Vec<Node>,
    segments: &[(DVec3, DVec3)],
    to_2d: &dyn Fn(DVec3) -> DVec2,
    lift: &dyn Fn(DVec2) -> DVec3,
    eps: f64,
    tie_ends: bool,
) -> Result<Cut> {
    let nb = boundary.len();
    let mut nodes = boundary;
    let lines = place_lines(&mut nodes, nb, segments, to_2d, eps)?;
    add_crossings(&mut nodes, nb, &lines, lift, eps)?;
    let mut graph = split_lines(nodes, nb, &lines, eps)?;
    if !tie_ends {
        graph.drop_dangling();
    }
    graph.join_straight(eps);
    let mut lines = Vec::new();
    if tie_ends {
        lines.extend(graph.edges.difference(&graph.on_outline));
        graph.tie_loose_ends(eps);
    }
    let (nodes, pieces) = graph.into_pieces(eps, tie_ends)?;
    Ok(Cut {
        nodes,
        pieces,
        lines,
    })
}

/// Per cut line (and outline edge, which come first): the nodes at its ends.
type Lines = Vec<(usize, usize)>;

/// How far a cut's end may be from the point made for it, in `eps`.
const SNAP: f64 = 1e3;

/// The outline's `nb` edges and `segments` as lines between nodes, with new
/// nodes for the ends inside the polygon.
fn place_lines(
    nodes: &mut Vec<Node>,
    nb: usize,
    segments: &[(DVec3, DVec3)],
    to_2d: &dyn Fn(DVec3) -> DVec2,
    eps: f64,
) -> Result<Lines> {
    let dist_to_edge = |nodes: &[Node], k: usize, q: DVec2| -> (f64, f64) {
        let (a, b) = (nodes[k].p, nodes[(k + 1) % nb].p);
        let ab = b - a;
        let t = ((q - a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0., 1.);
        ((a + ab * t).distance(q), t)
    };
    // Snap a segment end to a node: a boundary node when on the outline
    // (the edge cut made there), else an interior node.
    let node_at = |nodes: &mut Vec<Node>, p3: DVec3| -> Result<usize> {
        let q = to_2d(p3);
        let on_boundary = (0..nb).any(|k| dist_to_edge(nodes, k, q).0 <= eps);
        if on_boundary {
            let (best, d) = (0..nb)
                .map(|k| (k, nodes[k].p.distance(q)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            if d <= SNAP * eps {
                return Ok(best);
            }
            return Err("a cut line met an edge where no cut point was made".into());
        }
        if let Some(k) = (nb..nodes.len()).find(|&k| nodes[k].p.distance(q) <= eps) {
            return Ok(k);
        }
        nodes.push(Node { p: q, p3, id: None });
        Ok(nodes.len() - 1)
    };
    let mut lines: Lines = (0..nb).map(|k| (k, (k + 1) % nb)).collect();
    for &(a, b) in segments {
        let (i, j) = (node_at(nodes, a)?, node_at(nodes, b)?);
        if i != j {
            lines.push((i, j));
        }
    }
    Ok(lines)
}

/// Adds a node wherever two cut lines cross. They may only cross the outline
/// at an edge cut, which is a node already.
fn add_crossings(
    nodes: &mut Vec<Node>,
    nb: usize,
    lines: &Lines,
    lift: &dyn Fn(DVec2) -> DVec3,
    eps: f64,
) -> Result<()> {
    let n_lines = lines.len();
    for i in nb..n_lines {
        for j in 0..i {
            let ((a, b), (c, d)) = (lines[i], lines[j]);
            if a == c || a == d || b == c || b == d {
                continue;
            }
            let (pa, pb, pc, pd) = (nodes[a].p, nodes[b].p, nodes[c].p, nodes[d].p);
            let (r, s) = (pb - pa, pd - pc);
            let d1 = cross2(r, pc - pa);
            let d2 = cross2(r, pd - pa);
            let d3 = cross2(s, pa - pc);
            let d4 = cross2(s, pb - pc);
            let (lr, ls) = (r.length(), s.length());
            let strict = |x: f64, l: f64| x.abs() > eps * l;
            if !(strict(d1, lr) && strict(d2, lr) && strict(d3, ls) && strict(d4, ls)) {
                continue;
            }
            if (d1 > 0.) == (d2 > 0.) || (d3 > 0.) == (d4 > 0.) {
                continue;
            }
            let t = cross2(pc - pa, s) / cross2(r, s);
            let q = pa + r * t;
            if j < nb {
                let (best, dist) = (0..nb)
                    .map(|k| (k, nodes[k].p.distance(q)))
                    .min_by(|x, y| x.1.total_cmp(&y.1))
                    .unwrap();
                if dist > SNAP * eps {
                    return Err("a cut line crossed an edge where no cut point was made".into());
                }
                let _ = best; // the split below joins it through the node-on-line pass
                continue;
            }
            if (nb..nodes.len()).all(|k| nodes[k].p.distance(q) > eps) {
                nodes.push(Node {
                    p: q,
                    p3: lift(q),
                    id: None,
                });
            }
        }
    }
    Ok(())
}

/// Splits every line at the nodes on it.
fn split_lines(nodes: Vec<Node>, nb: usize, lines: &Lines, eps: f64) -> Result<Graph> {
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut on_outline: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (li, &(a, b)) in lines.iter().enumerate() {
        let (pa, pb) = (nodes[a].p, nodes[b].p);
        let ab = pb - pa;
        let len2 = ab.length_squared();
        let mut stops = vec![(0., a), (1., b)];
        for (k, n) in nodes.iter().enumerate() {
            if k == a || k == b {
                continue;
            }
            let t = (n.p - pa).dot(ab) / len2;
            if t <= 0. || t >= 1. {
                continue;
            }
            if (pa + ab * t).distance(n.p) <= eps {
                if li < nb && k >= nb {
                    return Err("a cut ended on an edge away from its cut points".into());
                }
                stops.push((t, k));
            }
        }
        stops.sort_by(|x, y| x.0.total_cmp(&y.0));
        for w in stops.windows(2) {
            let (u, v) = (w[0].1, w[1].1);
            if u != v {
                edges.insert(key2(u, v));
                if li < nb {
                    on_outline.insert(key2(u, v));
                }
            }
        }
    }
    Ok(Graph {
        nodes,
        nb,
        edges,
        on_outline,
    })
}

/// One polygon's planar graph: its outline and the cuts through it.
struct Graph {
    nodes: Vec<Node>,
    /// The first `nb` nodes are the outline's.
    nb: usize,
    edges: BTreeSet<(usize, usize)>,
    /// The edges that are the outline.
    on_outline: BTreeSet<(usize, usize)>,
}

impl Graph {
    /// Drops dangling cut lines: they separate nothing.
    fn drop_dangling(&mut self) {
        let Self {
            nodes,
            edges,
            on_outline,
            ..
        } = self;
        loop {
            let degree = degrees(edges, nodes.len());
            let before = edges.len();
            edges
                .retain(|&(u, v)| on_outline.contains(&(u, v)) || (degree[u] > 1 && degree[v] > 1));
            if edges.len() == before {
                break;
            }
        }
    }

    /// Drops straight-through interior nodes, where a cut crossed a triangle
    /// diagonal.
    fn join_straight(&mut self, eps: f64) {
        let Self {
            nodes, edges, nb, ..
        } = self;
        loop {
            let mut changed = false;
            let degree = degrees(edges, nodes.len());
            for k in *nb..nodes.len() {
                if degree[k] != 2 {
                    continue;
                }
                let ends: Vec<usize> = edges
                    .iter()
                    .filter(|e| e.0 == k || e.1 == k)
                    .map(|e| if e.0 == k { e.1 } else { e.0 })
                    .collect();
                let (a, b) = (ends[0], ends[1]);
                let (pa, pb, pk) = (nodes[a].p, nodes[b].p, nodes[k].p);
                let ab = pb - pa;
                if cross2(ab, pk - pa).abs() <= eps * ab.length()
                    && (pk - pa).dot(pk - pb) < 0.
                    && !edges.contains(&key2(a, b))
                {
                    edges.remove(&key2(a, k));
                    edges.remove(&key2(b, k));
                    edges.insert(key2(a, b));
                    changed = true;
                    break;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// EOC-08: ties every loose end of a cut to the outline with the shortest
    /// edge that crosses nothing, so a cut that ends inside the polygon still
    /// makes ordinary ones. An end that another cut shuts in is tied to that.
    fn tie_loose_ends(&mut self, eps: f64) {
        let Self {
            nodes,
            nb,
            edges,
            on_outline,
        } = self;
        let nb = *nb;
        let outline: Vec<DVec2> = nodes[..nb].iter().map(|n| n.p).collect();
        let by_distance = |from: usize, to: &mut Vec<usize>| {
            let far = |k: usize| nodes[k].p.distance(nodes[from].p);
            to.sort_by(|&a, &b| far(a).total_cmp(&far(b)));
        };
        let degree = degrees(edges, nodes.len());
        let mut ends: Vec<(f64, usize)> = (nb..nodes.len())
            .filter(|&k| degree[k] == 1)
            .map(|k| {
                let far = (outline.iter()).map(|p| p.distance(nodes[k].p));
                (far.fold(f64::MAX, f64::min), k)
            })
            .collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, end) in ends {
            let (part, held) = cut_part(end, nb, nodes.len(), edges, on_outline);
            // Two ties to one corner would leave a polygon that uses it twice.
            let mut corners: Vec<usize> = (0..nb)
                .filter(|k| {
                    !held.contains(k) || (held.len() > 1 && !edges.contains(&key2(*k, end)))
                })
                .collect();
            let degree = degrees(edges, nodes.len());
            let mut others: Vec<usize> = (nb..nodes.len())
                .filter(|k| degree[*k] > 0 && !part.contains(k))
                .collect();
            by_distance(end, &mut corners);
            by_distance(end, &mut others);
            let tie = (corners.into_iter().chain(others)).find(|&k| {
                is_clear(nodes, edges.iter(), end, k, eps)
                    && inside_2d(&outline, (nodes[end].p + nodes[k].p) * 0.5)
            });
            if let Some(k) = tie {
                edges.insert(key2(end, k));
            }
        }
    }

    /// The faces. Holes get two bridges each, then the faces are found again.
    /// With `untie`, so does a face that touches itself at a point.
    fn into_pieces(self, eps: f64, untie: bool) -> Result<(Vec<Node>, Vec<Vec<usize>>)> {
        let Self {
            nodes,
            nb,
            mut edges,
            ..
        } = self;
        for _round in 0..64 + nodes.len() {
            let faces = extract_faces(&nodes, &edges);
            let holes = place_holes(&nodes, &edges, &faces, nb)?;
            if holes.is_empty() && untie {
                let ties: Vec<(usize, usize)> = (faces.iter())
                    .filter(|(_, area)| *area > 0.)
                    .filter_map(|(cycle, _)| untie_face(&nodes, &edges, cycle, eps))
                    .collect();
                if !ties.is_empty() {
                    edges.extend(ties);
                    continue;
                }
            }
            if holes.is_empty() {
                let mut pieces = Vec::new();
                for (cycle, area) in faces {
                    if area <= 0. {
                        continue;
                    }
                    let unique: HashSet<usize> = cycle.iter().copied().collect();
                    if unique.len() != cycle.len() {
                        return Err("a piece touched itself at a point".into());
                    }
                    pieces.push(cycle);
                }
                return Ok((nodes, pieces));
            }
            for (face, hole) in holes {
                for bridge in bridges(&nodes, &edges, &faces, face, &hole, eps)? {
                    edges.insert(key2(bridge.0, bridge.1));
                }
            }
        }
        Err("a piece's holes couldn't be joined to its outline".into())
    }
}

/// One piece of a split polygon: its corners as (mesh point, position); new
/// points have no mesh point yet.
pub(crate) type SplitRing = Vec<(Option<u32>, DVec3)>;

/// Split a polygon given as its outline (mesh point, position), cuts on its
/// edges included, along `segments` that end on the outline or inside it.
/// `lift` moves a point of the polygon's plane onto the polygon itself.
pub(crate) fn split_polygon(
    outline: &[(u32, DVec3)],
    segments: &[(DVec3, DVec3)],
    lift: &dyn Fn(DVec3) -> DVec3,
    eps: f64,
) -> Result<Vec<SplitRing>> {
    let points: Vec<DVec3> = outline.iter().map(|c| c.1).collect();
    let frame = Frame::new(&points).ok_or("a polygon has no area")?;
    let boundary = outline
        .iter()
        .map(|&(id, p3)| Node {
            p: frame.flat(p3),
            p3,
            id: Some(id),
        })
        .collect();
    let to_3d = |q: DVec2| lift(frame.o + frame.u * q.x + frame.v * q.y);
    let cut = cut_polygon(boundary, segments, &|p| frame.flat(p), &to_3d, eps, false)?;
    let node = |k: usize| (cut.nodes[k].id, cut.nodes[k].p3);
    let ring = |piece: &Vec<usize>| piece.iter().map(|&k| node(k)).collect();
    Ok(cut.pieces.iter().map(ring).collect())
}

fn key2(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn degrees(edges: &BTreeSet<(usize, usize)>, n: usize) -> Vec<usize> {
    let mut d = vec![0; n];
    for &(u, v) in edges {
        d[u] += 1;
        d[v] += 1;
    }
    d
}

/// Every face cycle of the graph with its signed area (bounded faces are
/// positive, each component's outside negative).
fn extract_faces(nodes: &[Node], edges: &BTreeSet<(usize, usize)>) -> Vec<(Vec<usize>, f64)> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for &(u, v) in edges {
        adj[u].push(v);
        adj[v].push(u);
    }
    for (k, list) in adj.iter_mut().enumerate() {
        let p = nodes[k].p;
        list.sort_by(|&a, &b| {
            let (da, db) = (nodes[a].p - p, nodes[b].p - p);
            da.y.atan2(da.x).total_cmp(&db.y.atan2(db.x))
        });
    }
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut faces = Vec::new();
    for &(u, v) in edges {
        for start in [(u, v), (v, u)] {
            if seen.contains(&start) {
                continue;
            }
            let mut cycle = Vec::new();
            let mut cur = start;
            loop {
                seen.insert(cur);
                cycle.push(cur.0);
                let list = &adj[cur.1];
                let i = list.iter().position(|&w| w == cur.0).unwrap();
                let next = (cur.1, list[(i + list.len() - 1) % list.len()]);
                if next == start || cycle.len() > 4 * edges.len() + 4 {
                    break;
                }
                cur = next;
            }
            let pts: Vec<DVec2> = cycle.iter().map(|&k| nodes[k].p).collect();
            faces.push((cycle, area_2d(&pts)));
        }
    }
    faces
}

/// The holes: each component that doesn't reach the outline sits inside
/// the smallest bounded face of another component around it. Returns
/// (face index, the hole's outside cycle).
fn place_holes(
    nodes: &[Node],
    edges: &BTreeSet<(usize, usize)>,
    faces: &[(Vec<usize>, f64)],
    nb: usize,
) -> Result<Vec<(usize, Vec<usize>)>> {
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for &(u, v) in edges {
        let (a, b) = (find(&mut parent, u), find(&mut parent, v));
        parent[a] = b;
    }
    let outline = find(&mut parent, 0);
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut done: HashSet<usize> = HashSet::new();
    for (cycle, area) in faces {
        if *area >= 0. {
            continue;
        }
        let comp = find(&mut parent, cycle[0]);
        if comp == outline || !done.insert(comp) {
            continue;
        }
        let probe = nodes[cycle[0]].p;
        let mut best: Option<(usize, f64)> = None;
        for (fi, (fc, fa)) in faces.iter().enumerate() {
            if *fa <= 0. || find(&mut parent, fc[0]) == comp {
                continue;
            }
            let poly: Vec<DVec2> = fc.iter().map(|&k| nodes[k].p).collect();
            if inside_2d(&poly, probe) && best.is_none_or(|b| *fa < b.1) {
                best = Some((fi, *fa));
            }
        }
        let (fi, _) = best.ok_or("a cut loop lay outside its polygon")?;
        // One hole per face per round; the rest wait for the next round.
        if out.iter().all(|(f, _)| *f != fi) {
            out.push((fi, cycle.clone()));
        }
    }
    let _ = nb;
    Ok(out)
}

/// Can nodes `a` and `b` be joined without crossing or touching `edges`?
fn is_clear<'a>(
    nodes: &[Node],
    edges: impl Iterator<Item = &'a (usize, usize)>,
    a: usize,
    b: usize,
    eps: f64,
) -> bool {
    let (pa, pb) = (nodes[a].p, nodes[b].p);
    let r = pb - pa;
    let lr = r.length();
    for &(u, v) in edges {
        if (u == a || u == b) && (v == a || v == b) {
            return false;
        }
        let (pu, pv) = (nodes[u].p, nodes[v].p);
        let s = pv - pu;
        let d1 = cross2(r, pu - pa);
        let d2 = cross2(r, pv - pa);
        let d3 = cross2(s, pa - pu);
        let d4 = cross2(s, pb - pu);
        let shares = u == a || u == b || v == a || v == b;
        if shares {
            // Only a fold back along the bridge is a problem.
            let other = if u == a || u == b { v } else { u };
            let po = nodes[other].p;
            let t = (po - pa).dot(r) / (lr * lr);
            if cross2(r, po - pa).abs() <= eps * lr && t > 0. && t < 1. {
                return false;
            }
            continue;
        }
        let ls = s.length();
        let straddles_r =
            (d1 > eps * lr) != (d2 > eps * lr) || d1.abs() <= eps * lr || d2.abs() <= eps * lr;
        let straddles_s = (d3 > 0.) != (d4 > 0.) || d3.abs() <= eps * ls || d4.abs() <= eps * ls;
        if straddles_r && straddles_s {
            // Possible touch or crossing: check the overlap of boxes.
            let lo = pa.min(pb) - DVec2::splat(eps);
            let hi = pa.max(pb) + DVec2::splat(eps);
            let (ql, qh) = (pu.min(pv), pu.max(pv));
            if (qh.cmpge(lo) & ql.cmple(hi)).all() {
                return false;
            }
        }
    }
    true
}

/// The cuts that hang together with node `end`, and the outline nodes they
/// reach.
fn cut_part(
    end: usize,
    nb: usize,
    count: usize,
    edges: &BTreeSet<(usize, usize)>,
    on_outline: &BTreeSet<(usize, usize)>,
) -> (HashSet<usize>, HashSet<usize>) {
    let mut next_to: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &(u, v) in edges.difference(on_outline) {
        next_to[u].push(v);
        next_to[v].push(u);
    }
    let mut part = HashSet::from([end]);
    let mut held = HashSet::new();
    let mut stack = vec![end];
    while let Some(k) = stack.pop() {
        for &n in &next_to[k] {
            if n < nb {
                held.insert(n);
            } else if part.insert(n) {
                stack.push(n);
            }
        }
    }
    (part, held)
}

/// The shortest clear tie across a face that comes back to one of its nodes,
/// from the smallest part it goes round there to the rest of it.
fn untie_face(
    nodes: &[Node],
    edges: &BTreeSet<(usize, usize)>,
    cycle: &[usize],
    eps: f64,
) -> Option<(usize, usize)> {
    let mut last: HashMap<usize, usize> = HashMap::new();
    let mut round: Option<(usize, usize)> = None;
    for (i, &k) in cycle.iter().enumerate() {
        if let Some(before) = last.insert(k, i)
            && round.is_none_or(|(from, to)| i - before < to - from)
        {
            round = Some((before, i));
        }
    }
    let (from, to) = round?;
    let knot = cycle[from];
    let part: BTreeSet<usize> = cycle[from + 1..to].iter().copied().collect();
    let rest: BTreeSet<usize> = (cycle.iter().copied())
        .filter(|k| *k != knot && !part.contains(k))
        .collect();
    let outline: Vec<DVec2> = cycle.iter().map(|&k| nodes[k].p).collect();
    let mut ties: Vec<(f64, usize, usize)> = (part.iter())
        .flat_map(|&a| rest.iter().map(move |&b| (a, b)))
        .map(|(a, b)| (nodes[a].p.distance(nodes[b].p), a, b))
        .collect();
    ties.sort_by(|a, b| a.0.total_cmp(&b.0));
    (ties.into_iter())
        .find(|&(_, a, b)| {
            is_clear(nodes, edges.iter(), a, b, eps)
                && inside_2d(&outline, (nodes[a].p + nodes[b].p) * 0.5)
        })
        .map(|(_, a, b)| key2(a, b))
}

/// Two bridges from `hole` to the rest of `face`'s boundary that cross
/// nothing, far apart on the hole (DRILL-16, Q1).
fn bridges(
    nodes: &[Node],
    edges: &BTreeSet<(usize, usize)>,
    faces: &[(Vec<usize>, f64)],
    face: usize,
    hole: &[usize],
    eps: f64,
) -> Result<Vec<(usize, usize)>> {
    let outer = &faces[face].0;
    let outer_poly: Vec<DVec2> = outer.iter().map(|&k| nodes[k].p).collect();
    let hole_set: HashSet<usize> = hole.iter().copied().collect();
    // Other holes already in this face (components inside it): any node
    // inside the face that isn't on its outline or this hole.
    let on_outer: HashSet<usize> = outer.iter().copied().collect();
    let targets: Vec<usize> = (0..nodes.len())
        .filter(|k| !hole_set.contains(k))
        .filter(|k| on_outer.contains(k) || inside_2d(&outer_poly, nodes[*k].p))
        .filter(|k| edges.iter().any(|e| e.0 == *k || e.1 == *k))
        .collect();
    let clear = |a: usize, b: usize, extra: &[(usize, usize)]| -> bool {
        if !is_clear(nodes, edges.iter().chain(extra), a, b, eps) {
            return false;
        }
        // Inside the face, outside the hole.
        let mid = (nodes[a].p + nodes[b].p) * 0.5;
        let hole_poly: Vec<DVec2> = hole.iter().map(|&k| nodes[k].p).collect();
        inside_2d(&outer_poly, mid) && !inside_2d(&hole_poly, mid)
    };
    let nearest = |h: usize, skip: Option<usize>, extra: &[(usize, usize)]| -> Option<usize> {
        let mut order: Vec<usize> = targets
            .iter()
            .copied()
            .filter(|&t| Some(t) != skip)
            .collect();
        order.sort_by(|&x, &y| {
            nodes[x]
                .p
                .distance(nodes[h].p)
                .total_cmp(&nodes[y].p.distance(nodes[h].p))
        });
        order.into_iter().find(|&t| clear(h, t, extra))
    };
    // Bridge one: the shortest clear one.
    let mut first: Option<(usize, usize, f64)> = None;
    for &h in hole {
        if let Some(t) = nearest(h, None, &[]) {
            let d = nodes[h].p.distance(nodes[t].p);
            if first.is_none_or(|f| d < f.2) {
                first = Some((h, t, d));
            }
        }
    }
    let (h1, t1, _) = first.ok_or("no clear bridge from a hole to its outline")?;
    // Bridge two: from the hole point farthest from the first.
    let mut others: Vec<usize> = hole.iter().copied().filter(|&h| h != h1).collect();
    others.sort_by(|&x, &y| {
        nodes[y]
            .p
            .distance(nodes[h1].p)
            .total_cmp(&nodes[x].p.distance(nodes[h1].p))
    });
    for h2 in others {
        if let Some(t2) = nearest(h2, Some(t1), &[(h1, t1)]) {
            return Ok(vec![(h1, t1), (h2, t2)]);
        }
    }
    Err("no second clear bridge from a hole to its outline".into())
}
