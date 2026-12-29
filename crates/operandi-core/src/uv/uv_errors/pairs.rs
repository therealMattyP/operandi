//! Select Error UVs' checks that compare polygons: Cross Intersection
//! (SEU-02) and Stacked (SEU-05).
//!
//! Maps often have thousands of polygons in one place (stacked copies, or
//! every UV at 0,0), where comparing each polygon with each other would
//! take minutes. So polygons with exactly the same corners form a [`Group`],
//! groups are compared once, and a box tree finds the groups near another.
use super::{Outline, bounds, edges, left_of};
use crate::Mesh;
use crate::fxhash::{FxHashMap, FxHashSet};
use glam::DVec2;
use rayon::prelude::*;

/// Corners this close are in the same place (SEU-05).
const SAME_PLACE: f64 = 1e-10;
/// SEU-02: an overlap no deeper than this is rounding. UVs from files are
/// often stored in 32 bits, which near 1.0 is good to about 1e-7; a 16K
/// texture's pixel is 60 times this size.
const THINNEST_OVERLAP: f64 = 1e-6;
/// The same for tiny polygons, as a share of their narrower side.
const THINNEST_SHARE: f64 = 1e-3;
/// Side of the cells `Stacks` looks polygons up in; anything well above
/// `SAME_PLACE` works.
const CELL: f64 = 1e-6;
/// Groups in one leaf of the box tree.
const LEAF: usize = 4;

/// Polygons whose corners are exactly the same places in the same order,
/// from any starting corner and in either direction.
struct Group<'a> {
    uvs: &'a [DVec2],
    lo: DVec2,
    hi: DVec2,
    /// Places in the outline list, lowest first.
    members: Vec<u32>,
}

/// The same key for every polygon of one [`Group`].
fn group_key(uvs: &[DVec2]) -> Vec<(u64, u64)> {
    // Adding 0 turns -0 into 0.
    let bits: Vec<(u64, u64)> = uvs
        .iter()
        .map(|p| ((p.x + 0.).to_bits(), (p.y + 0.).to_bits()))
        .collect();
    let n = bits.len();
    let first = bits.iter().min().copied();
    let at = |start: usize, back: bool, k: usize| {
        bits[if back {
            (start + n - k) % n
        } else {
            (start + k) % n
        }]
    };
    let ring = |(start, back): (usize, bool)| (0..n).map(move |k| at(start, back, k));
    (0..n)
        .filter(|&i| Some(bits[i]) == first)
        .flat_map(|i| [(i, false), (i, true)])
        .min_by(|&a, &b| ring(a).cmp(ring(b)))
        .map(|best| ring(best).collect())
        .unwrap_or_default()
}

fn groups(outlines: &[Outline]) -> Vec<Group<'_>> {
    let keys: Vec<_> = outlines.par_iter().map(|o| group_key(&o.uvs)).collect();
    let mut index: FxHashMap<Vec<(u64, u64)>, usize> = FxHashMap::default();
    let mut out: Vec<Group> = Vec::new();
    for (i, (o, key)) in outlines.iter().zip(keys).enumerate() {
        let g = *index.entry(key).or_insert_with(|| {
            let (lo, hi) = bounds(&o.uvs);
            out.push(Group {
                uvs: &o.uvs,
                lo,
                hi,
                members: Vec::new(),
            });
            out.len() - 1
        });
        out[g].members.push(i as u32);
    }
    out
}

/// A box tree over the groups: median split on the longer side.
struct Tree {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

struct Node {
    lo: DVec2,
    hi: DVec2,
    /// Leaf: its part of `order`. Inner: `right` is the second child (the
    /// first is the next node).
    start: usize,
    end: usize,
    right: Option<usize>,
}

fn boxes_meet(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

impl Tree {
    fn new(groups: &[Group]) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            order: (0..groups.len() as u32).collect(),
        };
        if !groups.is_empty() {
            tree.build(groups, 0, groups.len());
        }
        tree
    }

    fn build(&mut self, groups: &[Group], start: usize, end: usize) {
        let (lo, hi) = self.order[start..end].iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), &g| {
                let g = &groups[g as usize];
                (lo.min(g.lo), hi.max(g.hi))
            },
        );
        let at = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            start,
            end,
            right: None,
        });
        if end - start <= LEAF {
            return;
        }
        let axis = usize::from(hi.y - lo.y > hi.x - lo.x);
        let middle = |g: u32| {
            let g = &groups[g as usize];
            g.lo[axis] + g.hi[axis]
        };
        let mid = (start + end) / 2;
        self.order[start..end]
            .select_nth_unstable_by(mid - start, |&a, &b| middle(a).total_cmp(&middle(b)));
        self.build(groups, start, mid);
        self.nodes[at].right = Some(self.nodes.len());
        self.build(groups, mid, end);
    }

    /// Calls `visit` with each group whose box meets `g`'s (itself
    /// included) until it returns false.
    fn near(&self, groups: &[Group], g: &Group, mut visit: impl FnMut(usize) -> bool) {
        let mut stack = if self.nodes.is_empty() {
            vec![]
        } else {
            vec![0]
        };
        while let Some(at) = stack.pop() {
            let node = &self.nodes[at];
            if !boxes_meet((node.lo, node.hi), (g.lo, g.hi)) {
                continue;
            }
            if let Some(right) = node.right {
                stack.extend([right, at + 1]);
                continue;
            }
            for &other in &self.order[node.start..node.end] {
                let o = &groups[other as usize];
                if boxes_meet((o.lo, o.hi), (g.lo, g.hi)) && !visit(other as usize) {
                    return;
                }
            }
        }
    }
}

fn same_place(a: DVec2, b: DVec2) -> bool {
    (a - b).abs().max_element() <= SAME_PLACE
}

/// SEU-05: the same corners in the same places, from any starting corner,
/// in either direction.
fn is_copy(a: &[DVec2], b: &[DVec2]) -> bool {
    let n = a.len();
    n == b.len()
        && (0..n).any(|start| {
            (0..n).all(|k| same_place(a[k], b[(start + k) % n]))
                || (0..n).all(|k| same_place(a[k], b[(start + n - k) % n]))
        })
}

/// The polygons (by place in `outlines`) that fail Cross Intersection or
/// Stacked, whichever are ticked.
pub(super) fn failing(mesh: &Mesh, outlines: &[Outline], cross: bool, stacked: bool) -> Vec<u32> {
    let mut bad = Vec::new();
    if !cross && !stacked {
        return bad;
    }
    let groups = groups(outlines);
    let faces = Faces { mesh, outlines };
    if cross {
        let tree = Tree::new(&groups);
        bad.par_extend(
            groups
                .par_iter()
                .flat_map_iter(|g| overlapping_in(&faces, &groups, &tree, g)),
        );
    }
    if stacked {
        let stacks = Stacks::new(&groups);
        bad.par_extend(
            groups
                .par_iter()
                .flat_map_iter(|g| stacks.copies_in(&faces, &groups, g)),
        );
    }
    bad
}

/// Looks up what the polygons share on the mesh.
struct Faces<'a> {
    mesh: &'a Mesh,
    outlines: &'a [Outline],
}

impl Faces<'_> {
    fn points(&self, i: u32) -> &[u32] {
        &self.mesh.faces[self.outlines[i as usize].face as usize].vertices
    }

    /// Polygon `i`'s mesh points, each with the corner of `place` it sits
    /// on. `i` is a copy of `place`.
    fn seats(&self, i: u32, place: &[DVec2]) -> FxHashSet<(u32, usize)> {
        self.points(i)
            .iter()
            .zip(&self.outlines[i as usize].uvs)
            .filter_map(|(&point, &uv)| {
                let seat = place.iter().position(|&p| same_place(p, uv))?;
                Some((point, seat))
            })
            .collect()
    }

    /// How many of `g`'s members have each mesh point on each corner.
    fn seat_counts(&self, g: &Group, place: &[DVec2]) -> FxHashMap<(u32, usize), usize> {
        let mut counts = FxHashMap::default();
        for &m in &g.members {
            for seat in self.seats(m, place) {
                *counts.entry(seat).or_default() += 1;
            }
        }
        counts
    }
}

/// Whether a line along one of `a`'s edges has `a` on one side and `b` on
/// the other, give or take `slack`. True settles most neighbours cheaply.
fn split_by_an_edge(a: &[DVec2], b: &[DVec2], slack: f64) -> bool {
    edges(a).filter(|(p, q)| p != q).any(|(p, q)| {
        let side = |uvs: &[DVec2]| {
            uvs.iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &x| {
                    let d = left_of(p, q, x);
                    (lo.min(d), hi.max(d))
                })
        };
        let ((a_lo, a_hi), (b_lo, b_hi)) = (side(a), side(b));
        a_hi <= b_lo + slack || b_hi <= a_lo + slack
    })
}

fn separate(a: &[DVec2], b: &[DVec2], slack: f64) -> bool {
    split_by_an_edge(a, b, slack) || split_by_an_edge(b, a, slack)
}

/// Whether the outline goes round `p`.
fn goes_round(uvs: &[DVec2], p: DVec2) -> bool {
    let mut turns = 0;
    for (a, b) in edges(uvs) {
        let left = (b - a).perp_dot(p - a) > 0.;
        if a.y <= p.y && b.y > p.y && left {
            turns += 1;
        } else if a.y > p.y && b.y <= p.y && !left {
            turns -= 1;
        }
    }
    turns != 0
}

/// SEU-02: `g`'s members that overlap another polygon. Exact copies are left
/// to Stacked, except those that share a mesh point there (a polygon folded
/// flat onto its neighbour), which Stacked doesn't find.
fn overlapping_in(faces: &Faces, groups: &[Group], tree: &Tree, g: &Group) -> Vec<u32> {
    let mut left = g.members.clone();
    let mut bad = Vec::new();
    tree.near(groups, g, |other| {
        let o = &groups[other];
        let itself = std::ptr::eq(g, o);
        if (itself && g.members.len() < 2) || !overlap(g, o) {
            return true;
        }
        if !itself && !is_copy(g.uvs, o.uvs) {
            bad.append(&mut left);
            return false;
        }
        let counts = faces.seat_counts(o, g.uvs);
        let own = usize::from(itself);
        left.retain(|&m| {
            let shares = faces
                .seats(m, g.uvs)
                .iter()
                .any(|seat| counts.get(seat).is_some_and(|&n| n > own));
            if shares {
                bad.push(m);
            }
            !shares
        });
        !left.is_empty()
    });
    bad
}

/// Whether the two polygons cover an area together. The shared area's
/// outline is made of stretches of the two polygons' edges, so it is enough
/// to look just beside each stretch between crossings.
fn overlap(a: &Group, b: &Group) -> bool {
    let narrow = (a.hi - a.lo).min_element().min((b.hi - b.lo).min_element());
    let depth = (narrow * THINNEST_SHARE).min(THINNEST_OVERLAP);
    if depth <= 0.
        || (a.lo + depth).cmpge(b.hi).any()
        || (b.lo + depth).cmpge(a.hi).any()
        || separate(a.uvs, b.uvs, depth)
    {
        return false;
    }
    let both = |p: DVec2| goes_round(a.uvs, p) && goes_round(b.uvs, p);
    edges(a.uvs).chain(edges(b.uvs)).any(|(p, q)| {
        let along = q - p;
        let length = along.length();
        let beside = along.normalize_or_zero().perp() * depth;
        let cuts = crossings(p, q, [a.uvs, b.uvs], depth);
        cuts.windows(2)
            .filter(|w| (w[1] - w[0]) * length > depth)
            .any(|w| {
                let middle = p + along * ((w[0] + w[1]) / 2.);
                both(middle + beside) || both(middle - beside)
            })
    })
}

/// Where the outlines' edges and corners meet the edge p-q, as shares of
/// its length in order, its two ends included.
fn crossings(p: DVec2, q: DVec2, outlines: [&[DVec2]; 2], slack: f64) -> Vec<f64> {
    let along = q - p;
    let mut cuts = vec![0., 1.];
    let mut cut = |t: f64| {
        if t > 0. && t < 1. {
            cuts.push(t);
        }
    };
    for (r, s) in outlines.into_iter().flat_map(edges) {
        let (from, to) = (left_of(p, q, r), left_of(p, q, s));
        if from.abs() <= 2. * slack {
            cut((r - p).dot(along) / along.length_squared());
        }
        if from * to < 0. {
            let at = r + (s - r) * (from / (from - to));
            cut((at - p).dot(along) / along.length_squared());
        }
    }
    cuts.sort_unstable_by(f64::total_cmp);
    cuts
}

/// Finds the groups that are copies of another within `SAME_PLACE`.
struct Stacks {
    cells: FxHashMap<(i64, i64), Vec<u32>>,
}

impl Stacks {
    fn cell(p: DVec2) -> (i64, i64) {
        let c = (p / CELL).floor();
        (c.x as i64, c.y as i64)
    }

    fn new(groups: &[Group]) -> Self {
        let mut cells: FxHashMap<_, Vec<u32>> = FxHashMap::default();
        for (i, g) in groups.iter().enumerate() {
            cells.entry(Self::cell(g.lo)).or_default().push(i as u32);
        }
        Self { cells }
    }

    /// The groups in `g`'s place, itself included.
    fn at<'a>(&'a self, groups: &'a [Group], g: &'a Group) -> impl Iterator<Item = &'a Group<'a>> {
        let near = DVec2::splat(SAME_PLACE);
        let ((x0, y0), (x1, y1)) = (Self::cell(g.lo - near), Self::cell(g.lo + near));
        (x0..=x1)
            .flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .map(|&i| &groups[i as usize])
            .filter(move |o| {
                std::ptr::eq(*o, g)
                    || (same_place(o.lo, g.lo) && same_place(o.hi, g.hi) && is_copy(g.uvs, o.uvs))
            })
    }

    /// `g`'s members with a copy they share no mesh point with, on the same
    /// UV (SEU-05).
    fn copies_in(&self, faces: &Faces, groups: &[Group], g: &Group) -> Vec<u32> {
        let mut left = g.members.clone();
        let mut bad = Vec::new();
        for o in self.at(groups, g) {
            if std::ptr::eq(o, g) && g.members.len() < 2 {
                continue;
            }
            let counts = faces.seat_counts(o, g.uvs);
            let seats: Vec<_> = o.members.iter().map(|&m| faces.seats(m, g.uvs)).collect();
            left.retain(|&m| {
                let mine = faces.seats(m, g.uvs);
                // A point every copy shares rules them all out at once.
                let hopeless = mine
                    .iter()
                    .any(|seat| counts.get(seat) == Some(&o.members.len()));
                let hit = !hopeless && seats.iter().any(|other| other.is_disjoint(&mine));
                if hit {
                    bad.push(m);
                }
                !hit
            });
        }
        bad
    }
}
