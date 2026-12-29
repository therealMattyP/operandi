//! Move and Sew (UVT-62, #2127): whole islands turn, scale and move so the
//! picked seam edges line up, then those edges are joined.
//!
//! Measured rules MAS-01..05 (docs/SPECIFICATION_QUESTIONS.md UVO-P03).
//! Connect To names the island that stays: Selected keeps the one the edge
//! was picked on in the UV view, Unselected the other. Average brings both
//! halfway and needs no picked side.
use super::{ConnectTo, Rows, SeamEdge, UvJob, move_position, seam_edges, transform_faces};
use crate::geometry::polygon_maths::signed_area;
use crate::{Mode, Result};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

/// Edges shorter than this in UV have no direction to line up.
const MIN_EDGE: f64 = 1e-12;

/// One seam edge as the moving island has it and where it should land, each
/// from the edge's lower-numbered point to the other.
struct Fit {
    from: [DVec2; 2],
    to: [DVec2; 2],
}

/// The island a seam edge moves and the one it is brought to: indices into
/// the edge's `sides`.
struct Join<'a> {
    seam: &'a SeamEdge,
    mover: usize,
    islands: [usize; 2],
}

impl Join<'_> {
    fn moving_island(&self) -> usize {
        self.islands[self.mover]
    }
    fn target_island(&self) -> usize {
        self.islands[1 - self.mover]
    }
}

pub(super) fn uv_move_sew(
    j: &UvJob,
    out: &mut Rows,
    connect: &ConnectTo,
    scale: bool,
) -> Result<()> {
    if j.selection.mode != Mode::Edge {
        return Err("Move and Sew: select seam edges, not points or polygons".into());
    }
    let seams = seam_edges(j.u, j.selection);
    if seams.is_empty() {
        return Err("Move and Sew: select edges on a UV seam".into());
    }
    if *connect == ConnectTo::Average {
        meet_halfway(j, out, &seams, scale);
        return Ok(());
    }
    let sides = picked_sides(j, &seams);
    let mut joins = Vec::new();
    let mut sideless = Vec::new();
    let mut inside = Vec::new();
    for (seam, side) in seams.iter().zip(sides) {
        let (Some(picked), Some(islands)) = (side, islands(j, seam)) else {
            sideless.push(seam);
            continue;
        };
        let mover = if *connect == ConnectTo::Selected {
            1 - picked
        } else {
            picked
        };
        if islands[0] == islands[1] {
            inside.push((seam, mover));
        } else {
            joins.push(Join {
                seam,
                mover,
                islands,
            });
        }
    }
    if joins.is_empty() && inside.is_empty() && *connect == ConnectTo::Unselected {
        return Err("Move and Sew: click the seam edge in the UV view to pick its side".into());
    }
    move_islands(j, out, &joins, scale);
    // A cut inside one island: nothing can move, so one side is pulled over.
    for (seam, mover) in inside {
        for end in 0..2 {
            let to = corner_uv(out, seam, 1 - mover, end);
            pull(j, out, seam, mover, end, to);
        }
    }
    // MAS-04: with no side to go by, Selected only pulls the edge's own
    // points together and Unselected leaves it.
    if *connect == ConnectTo::Selected {
        for seam in sideless {
            pull_halfway(j, out, seam);
        }
    }
    Ok(())
}

fn islands(j: &UvJob, seam: &SeamEdge) -> Option<[usize; 2]> {
    let [a, b] = seam.sides.map(|(face, _, _)| j.u.island_of_face(face));
    Some([a?, b?])
}

/// The side of each seam edge picked in the UV view. A pair of islands whose
/// edges were picked on both sides has none (MAS-04).
fn picked_sides(j: &UvJob, seams: &[SeamEdge]) -> Vec<Option<usize>> {
    let picks = j.selection.uv_edge_picks(j.map);
    let sides: Vec<Option<usize>> = seams
        .iter()
        .map(|seam| {
            let face = picks?.face(seam.edge)? as usize;
            seam.sides.iter().position(|&(f, _, _)| f == face)
        })
        .collect();
    let mut staying: BTreeMap<(usize, usize), BTreeSet<usize>> = BTreeMap::new();
    for (seam, side) in seams.iter().zip(&sides) {
        if let (Some([a, b]), Some(side)) = (islands(j, seam), side) {
            let pair = (a.min(b), a.max(b));
            staying.entry(pair).or_default().insert([a, b][*side]);
        }
    }
    seams
        .iter()
        .zip(sides)
        .map(|(seam, side)| {
            let [a, b] = islands(j, seam)?;
            side.filter(|_| staying[&(a.min(b), a.max(b))].len() == 1)
        })
        .collect()
}

/// Moves each island to the ones it is joined to, those first, so an island
/// follows when its target moves too.
fn move_islands(j: &UvJob, out: &mut Rows, joins: &[Join], scale: bool) {
    let mut waiting: BTreeSet<usize> = joins.iter().map(Join::moving_island).collect();
    let mut circular = BTreeSet::new();
    while let Some(&first) = waiting.first() {
        let ready = waiting.iter().copied().find(|&island| {
            joins
                .iter()
                .filter(|join| join.moving_island() == island)
                .all(|join| !waiting.contains(&join.target_island()))
        });
        // Islands joined in a ring: the first one stays where it is.
        let Some(island) = ready else {
            waiting.remove(&first);
            circular.insert(first);
            continue;
        };
        waiting.remove(&island);
        let mine: Vec<&Join> = joins
            .iter()
            .filter(|join| join.moving_island() == island)
            .collect();
        let fits: Vec<Fit> = mine
            .iter()
            .map(|join| Fit {
                from: edge_uvs(out, join.seam, join.mover),
                to: edge_uvs(out, join.seam, 1 - join.mover),
            })
            .collect();
        place_island(j, out, island, &fits, scale, true);
        weld(j, out, &mine);
    }
    let closing: Vec<&Join> = joins
        .iter()
        .filter(|join| circular.contains(&join.moving_island()))
        .collect();
    weld(j, out, &closing);
}

/// Pulls the moving side's points onto the other side. A point joined to
/// two islands ends between them.
fn weld(j: &UvJob, out: &mut Rows, joins: &[&Join]) {
    let mut targets: BTreeMap<usize, (&Join, usize, Vec<DVec2>)> = BTreeMap::new();
    for join in joins {
        for end in 0..2 {
            let (face, corner) = corner(join.seam, join.mover, end);
            targets
                .entry(j.u.pos[face][corner])
                .or_insert_with(|| (join, end, Vec::new()))
                .2
                .push(corner_uv(out, join.seam, 1 - join.mover, end));
        }
    }
    for (join, end, to) in targets.into_values() {
        // Edges meeting at a point give the same place twice; taking it as
        // it is keeps the seam exact.
        let to = if to.iter().all(|p| *p == to[0]) {
            to[0]
        } else {
            to.iter().sum::<DVec2>() / to.len() as f64
        };
        pull(j, out, join.seam, join.mover, end, to);
    }
}

/// Average: every island goes halfway to the ones it is joined to.
fn meet_halfway(j: &UvJob, out: &mut Rows, seams: &[SeamEdge], scale: bool) {
    let mut fits: BTreeMap<usize, Vec<Fit>> = BTreeMap::new();
    for seam in seams {
        let Some(islands) = islands(j, seam).filter(|[a, b]| a != b) else {
            continue;
        };
        let sides = [0, 1].map(|side| edge_uvs(out, seam, side));
        let to = halfway(sides);
        for (island, from) in islands.into_iter().zip(sides) {
            fits.entry(island).or_default().push(Fit { from, to });
        }
    }
    for (island, fits) in fits {
        place_island(j, out, island, &fits, scale, false);
    }
    for seam in seams {
        pull_halfway(j, out, seam);
    }
}

/// The edge halfway between two: its middle, direction and length. Averaging
/// the ends instead would shrink edges that face opposite ways to nothing.
fn halfway(sides: [[DVec2; 2]; 2]) -> [DVec2; 2] {
    let middle = (sides[0][0] + sides[0][1] + sides[1][0] + sides[1][1]) * 0.25;
    let [a, b] = sides.map(|[low, high]| high - low);
    let length = (a.length() + b.length()) * 0.5;
    let angle = a.to_angle() + wrapped(b.to_angle() - a.to_angle()) * 0.5;
    let half = DVec2::from_angle(angle) * length * 0.5;
    [middle - half, middle + half]
}

/// Turns, scales and moves one island by the plain average of what each of
/// its seam edges asks for (MAS-02).
fn place_island(
    j: &UvJob,
    out: &mut Rows,
    island: usize,
    fits: &[Fit],
    scale: bool,
    unmirror: bool,
) {
    let faces: Vec<usize> = (0..j.mesh.faces.len())
        .filter(|&f| j.u.island_of_face(f) == Some(island))
        .collect();
    let area: f64 = faces
        .iter()
        .map(|&f| signed_area(&out[f].iter().flatten().copied().collect::<Vec<_>>()))
        .sum();
    // MAS-05: a mirrored island is turned face up as it moves.
    let flip = DVec2::new(if unmirror && area < 0. { -1. } else { 1. }, 1.);
    let mut turns: Vec<f64> = Vec::new();
    let mut sizes = Vec::new();
    for fit in fits {
        let from = (fit.from[1] - fit.from[0]) * flip;
        let to = fit.to[1] - fit.to[0];
        if from.length() < MIN_EDGE || to.length() < MIN_EDGE {
            continue;
        }
        let turn = wrapped(to.to_angle() - from.to_angle());
        // Measured from the first edge's turn, so turns either side of 180
        // degrees don't cancel out.
        let first = turns.first().copied().unwrap_or(turn);
        turns.push(first + wrapped(turn - first));
        sizes.push(to.length() / from.length());
    }
    let count = turns.len().max(1) as f64;
    let turn = turns.iter().sum::<f64>() / count;
    let size = if scale && !sizes.is_empty() {
        sizes.iter().sum::<f64>() / count
    } else {
        1.
    };
    let turned = DVec2::from_angle(turn) * size;
    let middle = |ends: fn(&Fit) -> [DVec2; 2]| {
        fits.iter().flat_map(ends).sum::<DVec2>() / (2 * fits.len()) as f64
    };
    // MAS-03: one edge's lower-numbered point lands exactly (which matters
    // when the island keeps its size). Several edges share the error.
    let (from, to) = match fits {
        [only] => (only.from[0], only.to[0]),
        _ => (middle(|fit| fit.from), middle(|fit| fit.to)),
    };
    transform_faces(out, &faces, |p| to + turned.rotate((p - from) * flip));
}

/// `angle` brought within half a turn of zero.
fn wrapped(angle: f64) -> f64 {
    let turn = angle.rem_euclid(TAU);
    if turn > PI { turn - TAU } else { turn }
}

/// The polygon corner at a seam side's lower-numbered (0) or other (1) point.
fn corner(seam: &SeamEdge, side: usize, end: usize) -> (usize, usize) {
    let (face, low, high) = seam.sides[side];
    (face, [low, high][end])
}

fn corner_uv(rows: &Rows, seam: &SeamEdge, side: usize, end: usize) -> DVec2 {
    let (face, corner) = corner(seam, side, end);
    rows[face][corner].expect("seam corners have UVs")
}

fn edge_uvs(rows: &Rows, seam: &SeamEdge, side: usize) -> [DVec2; 2] {
    [0, 1].map(|end| corner_uv(rows, seam, side, end))
}

/// Moves one seam corner, and its neighbours in the island, to `to`.
fn pull(j: &UvJob, out: &mut Rows, seam: &SeamEdge, side: usize, end: usize, to: DVec2) {
    let (face, corner) = corner(seam, side, end);
    move_position(j.u, out, face, corner, to);
}

fn pull_halfway(j: &UvJob, out: &mut Rows, seam: &SeamEdge) {
    for end in 0..2 {
        let to = (corner_uv(out, seam, 0, end) + corner_uv(out, seam, 1, end)) * 0.5;
        pull(j, out, seam, 0, end, to);
        pull(j, out, seam, 1, end, to);
    }
}
