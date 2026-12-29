//! A cloth's strands as the cloth step uses them (strands.rs): each
//! strand's root and root piece, every point's rest place in its root's
//! frame with its style hold, and the volume grid's settings.
//!
//! Own design. Strands, roots and points in index order: the same input
//! gives the same bits.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use parry3d::math::Rotation;
use rapier3d::math::Vector;

use crate::cloth::ClothDesc;
use crate::cloth::ClothFrame;
use crate::cloth_attach::Attached;
use crate::cloth_rod::{Compliance, Rods, Turning};
use crate::strand_guides::{Guides, Line};
use crate::strand_volume::Volume;

/// Shorter than this a piece has no direction.
const TINY: f32 = 1.0e-9;

/// One strand's root.
#[derive(Clone, Debug)]
struct Root {
    /// The root point and the next point along the strand.
    point: u32,
    next: u32,
    /// The rod piece between them, by the point that keeps it, and its
    /// rest turn; `None` when the lines aren't rods there.
    piece: Option<(u32, Rotation)>,
    /// The rest direction from the root to the next point.
    rest_dir: Vector,
}

/// A point held to its style: its root, its rest place from the root
/// (world space at rest) and its share per substep.
#[derive(Clone, Copy, Debug)]
struct Styled {
    point: u32,
    root: u32,
    offset: Vector,
    share: f32,
}

/// What the cloth step needs of a cloth's strands.
#[derive(Clone, Debug)]
pub(crate) struct StrandRun {
    twist: Option<f32>,
    roots_follow: bool,
    roots: Vec<Root>,
    styled: Vec<Styled>,
    volume: Option<Volume>,
    guides: Option<Guides>,
}

impl StrandRun {
    /// The strands of `desc`'s lines over `rods`; `None` without
    /// `ClothDesc::strands`.
    pub(crate) fn new(desc: &ClothDesc, rods: &Rods, mass: &[f32]) -> Option<StrandRun> {
        let s = desc.strands.as_ref()?;
        let p: Vec<Vector> = desc.points.iter().map(|q| Vector::from_array(*q)).collect();
        let held: BTreeSet<u32> = (desc.pinned.iter().copied())
            .chain(
                desc.attachments
                    .iter()
                    .flat_map(|a| a.points.iter().copied()),
            )
            .collect();
        let strands = strands_of(&p, &desc.lines, &held);
        let substeps = desc.substeps.max(1) as f32;
        let mut roots = Vec::new();
        let mut styled = Vec::new();
        let mut lines = Vec::new();
        for strand in &strands {
            let root = strand.order[0];
            let Some(&next) = strand.order.get(1) else {
                continue;
            };
            let r = roots.len() as u32;
            roots.push(Root {
                point: root,
                next,
                piece: rods.piece_rest_turn(root, next),
                rest_dir: (p[next as usize] - p[root as usize]).normalize_or_zero(),
            });
            let length = strand.along.values().copied().fold(0.0f32, f32::max);
            let share = |i: &u32| strand.along[i] / length.max(TINY);
            lines.push(Line {
                points: strand.order.clone(),
                along: strand.order.iter().map(share).collect(),
                root: r,
            });
            if s.style_hold <= 0.0 {
                continue;
            }
            for &i in &strand.order[1..] {
                let u = if length > TINY {
                    strand.along[&i] / length
                } else {
                    0.0
                };
                let per_frame = s.style_hold * (1.0 + (s.style_tip - 1.0) * u);
                styled.push(Styled {
                    point: i,
                    root: r,
                    offset: p[i as usize] - p[root as usize],
                    share: 1.0 - (1.0 - per_frame).powf(1.0 / substeps),
                });
            }
        }
        let guides = (!s.guides.is_empty())
            .then(|| Guides::new(lines, &s.guides, &p))
            .flatten();
        // Children only follow: they don't take part in the volume.
        let children: BTreeSet<u32> = guides.iter().flat_map(Guides::child_points).collect();
        let in_volume: Vec<u32> = (line_points(&desc.lines).into_iter())
            .filter(|i| !children.contains(i))
            .collect();
        let volume = (s.volume.as_ref()).map(|v| Volume::new(v, &p, &in_volume, mass, substeps));
        Some(StrandRun {
            twist: s.twist_compliance,
            roots_follow: s.roots_follow,
            roots,
            styled,
            volume,
            guides,
        })
    }

    /// The rods' bend and twist compliance for a cloth that bends with
    /// `bend`.
    pub(crate) fn compliance(this: Option<&StrandRun>, bend: f32) -> Compliance {
        Compliance {
            bend,
            twist: this.and_then(|s| s.twist).unwrap_or(bend),
        }
    }

    /// Before the rods' projections: roots attached to a body turn with
    /// it (`StrandDesc::roots_follow`). `body_turn` gives an attached
    /// point's body's turn now from its turn at the start.
    pub(crate) fn hold_roots(
        &self,
        at: &mut Turning,
        (attached, body_turn): (&[Attached], impl Fn(&Attached) -> Option<Rotation>),
        surface_turn: impl Fn(u32) -> Option<Rotation>,
    ) {
        if !self.roots_follow {
            return;
        }
        for root in &self.roots {
            let Some((keeper, rest)) = root.piece else {
                continue;
            };
            let turned = match attached.binary_search_by_key(&root.point, |a| a.point) {
                Ok(k) => body_turn(&attached[k]),
                Err(_) => surface_turn(root.point),
            };
            if let Some(turned) = turned {
                at.set_turn(keeper, (turned * rest).normalize());
            }
        }
    }

    /// After the rods' projections: the style hold, then the volume.
    /// `prev` is where the points were at the substep's start, `h` its
    /// length.
    pub(crate) fn after_rods(
        &self,
        turning: Option<&Turning>,
        (mass, inv_mass): (&[f32], &[f32]),
        (prev, x): (&[Vector], &mut [Vector]),
        h: f32,
    ) {
        if !self.styled.is_empty() {
            let frames: Vec<(Vector, Rotation)> = (self.roots.iter())
                .map(|r| {
                    let now = turning
                        .zip(r.piece)
                        .map(|(at, (keeper, _))| at.turn(keeper));
                    (x[r.point as usize], root_turn(r, now, x))
                })
                .collect();
            for s in &self.styled {
                let i = s.point as usize;
                if inv_mass[i] <= 0.0 {
                    continue;
                }
                let (at, turn) = frames[s.root as usize];
                let goal = at + turn * s.offset;
                x[i] += (goal - x[i]) * s.share;
            }
        }
        if let Some(volume) = &self.volume {
            volume.step((mass, inv_mass), (prev, x), h);
        }
    }

    /// Points the simulation leaves be: the children of the guides,
    /// roots excepted (they follow the guides at each frame's end).
    pub(crate) fn zero_children(&self, inv_mass: &mut [f32]) {
        if let Some(g) = &self.guides {
            for i in g.child_points() {
                inv_mass[i as usize] = 0.0;
            }
        }
    }

    /// At the end of a frame of `seconds`: the children where their
    /// guides say.
    pub(crate) fn drive_children(&self, cloth: &mut ClothFrame, seconds: f32) {
        let Some(g) = &self.guides else {
            return;
        };
        let x: Vec<Vector> = cloth
            .positions
            .iter()
            .map(|p| Vector::from_array(*p))
            .collect();
        let turns = cloth.turns.clone();
        let turn = |r: u32| {
            let root = &self.roots[r as usize];
            let now = (root.piece)
                .and_then(|(keeper, _)| turns.get(keeper as usize))
                .map(|q| Rotation::from_array(*q));
            root_turn(root, now, &x)
        };
        g.drive(cloth, turn, seconds);
    }
}

/// How far a root's frame has turned from rest: its rod piece's turn
/// `now` when the rods run, else the shortest turn of its first piece.
fn root_turn(r: &Root, now: Option<Rotation>, x: &[Vector]) -> Rotation {
    if let (Some(now), Some((_, rest))) = (now, r.piece) {
        return (now * rest.conjugate()).normalize();
    }
    let d = x[r.next as usize] - x[r.point as usize];
    if d.length() <= TINY || r.rest_dir == Vector::ZERO {
        return Rotation::IDENTITY;
    }
    Rotation::from_rotation_arc(r.rest_dir, d.normalize())
}

/// One strand: its points from the root outwards, and each point's rest
/// distance from the root along the lines.
struct Strand {
    order: Vec<u32>,
    along: BTreeMap<u32, f32>,
}

/// The points on any line, in order.
fn line_points(lines: &[[u32; 2]]) -> Vec<u32> {
    let set: BTreeSet<u32> = lines.iter().flatten().copied().collect();
    set.into_iter().collect()
}

/// Each set of joined lines as a strand, rooted at its lowest `held`
/// point, else its lowest end (a point on one line), else its lowest
/// point (a loop).
fn strands_of(p: &[Vector], lines: &[[u32; 2]], held: &BTreeSet<u32>) -> Vec<Strand> {
    let n = p.len();
    let mut next: Vec<Vec<u32>> = vec![Vec::new(); n];
    let pairs: BTreeSet<(u32, u32)> = (lines.iter()).map(|&[a, b]| (a.min(b), a.max(b))).collect();
    for &(a, b) in &pairs {
        next[a as usize].push(b);
        next[b as usize].push(a);
    }
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for start in 0..n {
        if seen[start] || next[start].is_empty() {
            continue;
        }
        // The whole set first, to pick its root.
        let mut members = vec![start as u32];
        seen[start] = true;
        let mut k = 0;
        while k < members.len() {
            for &j in &next[members[k] as usize] {
                if !seen[j as usize] {
                    seen[j as usize] = true;
                    members.push(j);
                }
            }
            k += 1;
        }
        members.sort_unstable();
        let root = (members.iter().find(|i| held.contains(i)))
            .or_else(|| members.iter().find(|&&i| next[i as usize].len() == 1))
            .copied()
            .unwrap_or(members[0]);
        out.push(walk(root, &next, p));
    }
    out
}

/// The points of a strand from `root` outwards (breadth first), with
/// their rest distance along it over the rest points `p`.
fn walk(root: u32, next: &[Vec<u32>], p: &[Vector]) -> Strand {
    let mut order = vec![root];
    let mut along = BTreeMap::from([(root, 0.0f32)]);
    let mut queue = VecDeque::from([root]);
    while let Some(i) = queue.pop_front() {
        let d = along[&i];
        for &j in &next[i as usize] {
            if let std::collections::btree_map::Entry::Vacant(e) = along.entry(j) {
                e.insert(d + (p[j as usize] - p[i as usize]).length());
                order.push(j);
                queue.push_back(j);
            }
        }
    }
    Strand { order, along }
}
