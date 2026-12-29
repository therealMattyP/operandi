//! Two cloths meet (`ClothDesc::meets_cloths` on both): a sheet dropped on
//! another lies on it and weighs it down, a flag can't pass through a
//! curtain.
//!
//! Each cloth meets the others where the slice before left them, held
//! still (`flip_cloth.rs`'s walls). A point whose move goes through one
//! of their triangles stops on its side, and a point closer to one than
//! twice its cloth's Thickness goes out to that, with Coulomb friction
//! along it. What the wall took from the point goes to the other cloth as
//! a push in the next slice, with the pushing cloth's own mass, which the
//! point there carries as load (`cloth_grains.rs`): a heavy box's weight
//! reaches the light hammock it lies in (#2530). After every cloth has
//! stepped the slice, one contact for both sides settles what is left
//! (`share_contacts`): point and triangle go apart and lose their closing
//! speed by their masses, with friction. With the push alone, a light
//! sheet on a heavy soft ball got the ball's whole push back and slid off
//! it within a second; with the shared contact alone, the box's weight
//! never reached the hammock.
//!
//! Cloths that meet step the frame in slices (`stepper_slices.rs`), one
//! per substep. A whole frame late, the push gave two soft balls squashed
//! together more energy each frame than it took, until they passed into
//! each other and turned inside out.
//!
//! Two cloths attached to the same body don't meet (`tied_together`).
//!
//! Own design, provisional: the push comes a slice late and the contact
//! is shared once a slice, a cloth meets another's triangles and ropes
//! (`cloth_strands.rs`; a contact with a rope isn't shared), and cloths
//! tied to one body pass through each other.

use parry3d::math::Vector;

use super::grains::{PointMass, PointPush};
use super::{ClothRun, ClothWorld};
use crate::cloth::{ClothFrame, ClothId};
use crate::cloth_strands::{StrandHit, Strands};
use crate::flip_cloth::{ClothSheet, ClothWalls};
use crate::values::{PUSHED_AT, PUSHED_MASS};

/// Two cloths keep this many Thicknesses apart.
const GAP_THICKNESSES: f32 = 2.0;
/// The walls' buckets, in the cloth's mean edge lengths.
const BUCKET_EDGES: f32 = 2.0;
/// The bucket when a cloth has no edges, metres.
const BUCKET: f32 = 0.05;
/// Shorter than this a move counts as none, metres.
const TINY: f32 = 1.0e-9;

/// The other cloths one cloth meets this frame, and which cloth each of
/// the walls' sheets is; their ropes (`cloth_strands.rs`).
pub(super) struct Others {
    walls: ClothWalls,
    ids: Vec<ClothId>,
    strands: Option<Strands>,
}

impl ClothWorld {
    /// The cloths other than `run` that it meets, where `start` has them.
    pub(super) fn others(&self, run: &ClothRun, start: &[ClothFrame]) -> Option<Others> {
        let d = &run.desc;
        let mine = self.sheets.iter().any(|s| s.cloth == d.id)
            || self.strands.iter().any(|s| s.cloth == d.id);
        if !d.meets_cloths() || !mine {
            return None;
        }
        let others: Vec<ClothSheet> = (self.sheets.iter())
            .filter(|s| s.cloth != d.id && !self.tied_together(d.id, s.cloth))
            .cloned()
            .collect();
        let edge = if run.edges.is_empty() {
            BUCKET
        } else {
            run.edges.iter().map(|e| e.2).sum::<f32>() / run.edges.len() as f32
        };
        let dx = (BUCKET_EDGES * edge).max(TINY);
        let walls = ClothWalls::still(&others, start, dx);
        let ropes: Vec<crate::cloth_strands::Strand> = (self.strands.iter())
            .filter(|s| !self.tied_together(d.id, s.cloth))
            .cloned()
            .collect();
        let strands = Strands::still(&ropes, d.id, start, dx);
        (!walls.is_empty() || strands.is_some()).then(|| Others {
            walls,
            ids: others.iter().map(|s| s.cloth).collect(),
            strands,
        })
    }

    /// Whether cloths `a` and `b` are attached to one body: then they
    /// don't meet. They grow from the same place (the leaves round a
    /// lettuce core), so at their roots each starts inside the other's
    /// gap; pushed apart there while the ties held them, the leaves flew
    /// off within a few frames.
    pub(super) fn tied_together(&self, a: ClothId, b: ClothId) -> bool {
        let bodies = |id: ClothId| {
            (self.cloths.iter().zip(&self.attached))
                .find(|(run, _)| run.desc.id == id)
                .map_or(&[][..], |(_, attached)| attached.as_slice())
        };
        let theirs = bodies(b);
        bodies(a)
            .iter()
            .any(|x| theirs.iter().any(|y| y.body == x.body))
    }

    /// Whether more than one cloth meets the others (`cloth_cloth.rs`).
    pub(super) fn cloths_meet(&self) -> bool {
        let mut ids: Vec<ClothId> = (self.sheets.iter().map(|s| s.cloth))
            .chain(self.strands.iter().map(|s| s.cloth))
            .collect();
        ids.sort_unstable_by_key(|c| c.0);
        ids.dedup();
        ids.len() > 1
    }

    /// Keeps the points of `run` off the other cloths after a substep of
    /// `h` from `prev` to `x`. What that took from the point the other
    /// cloth gets in the shared contact after the slice
    /// (`share_contacts`).
    pub(super) fn meet_cloths(
        &self,
        run: &ClothRun,
        others: &Others,
        (x, prev): (&mut [Vector], &mut [Vector]),
        h: f32,
    ) {
        let d = &run.desc;
        let gap = GAP_THICKNESSES * d.thickness.max(TINY);
        // The cloth's own masses, without what other cloths laid on it
        // this frame (`run` is laden): pushing with those, two cloths
        // that pressed on each other passed each other's mass back and
        // forth, ever more of it, until they flew apart (#2530).
        let own = (self.cloths.iter())
            .find(|r| r.desc.id == d.id)
            .map_or(&run.mass[..], |r| &r.mass[..]);
        let mut pushes = self.between.lock().unwrap_or_else(|e| e.into_inner());
        // A rope leaves an XPBD sheet to meet it (its triangles against
        // the rope's pieces in `meet_strands`): met from both sides, a
        // heavy line and a light sheet each put themselves out and pushed
        // the other, and the line threw the sheet off within a second.
        let rope = is_rope(run);
        // This substep's: summed over the points that hit, then the most
        // of any substep kept.
        let mut leant: std::collections::BTreeMap<(ClothId, u32), f32> = Default::default();
        for i in 0..x.len().min(prev.len()) {
            if run.inv_mass[i] <= 0.0 {
                continue;
            }
            let was = x[i];
            let went = was - prev[i];
            let mut v = went / h;
            let crossed = others.walls.stop_with(prev[i], (&mut x[i], &mut v), h, 0.0);
            let near = others.walls.keep_apart(prev[i], &mut x[i], gap);
            let Some(hit) = near.or(crossed) else {
                continue;
            };
            if rope && self.meets_ropes(others.ids.get(hit.sheet as usize)) {
                x[i] = was;
                continue;
            }
            let mass = own.get(i).copied().unwrap_or(run.mass[i]);
            let Some(push) = put_out(run, i, (was, went), (x, prev), (h, mass)) else {
                continue;
            };
            let Some(&cloth) = others.ids.get(hit.sheet as usize) else {
                continue;
            };
            for (p, w) in hit.points.iter().zip(hit.weights) {
                pushes.push((cloth, *p, push * w));
                *leant.entry((cloth, *p)).or_default() += mass * w;
            }
        }
        // A VBD cloth put off a rope after its solve was pulled back in
        // every substep and threw itself off within half a second (with
        // contact planes in the solve as well), so it doesn't meet ropes
        // yet.
        if let Some(strands) = others.strands.as_ref().filter(|_| run.springs.is_none()) {
            meet_strands(run, strands, (x, prev), (gap, h, own), &mut pushes);
        }
        drop(pushes);
        let mut most = self.between_mass.lock().unwrap_or_else(|e| e.into_inner());
        for (at, m) in leant {
            let was = most.entry(at).or_default();
            *was = was.max(m);
        }
    }

    /// Whether the cloth `id` meets ropes itself (an XPBD cloth;
    /// `meet_cloths` leaves VBD cloths off ropes).
    fn meets_ropes(&self, id: Option<&ClothId>) -> bool {
        id.is_some_and(|id| (self.cloths.iter()).any(|r| r.desc.id == *id && r.springs.is_none()))
    }

    /// Every cloth has stepped from `start` to `state`: a point of one
    /// that ended on the other side of another cloth than it started goes
    /// back to its side (`ClothWalls::resettle`), since each met the
    /// others where they started the frame.
    pub(super) fn resettle_cloths(&self, start: &[ClothFrame], state: &mut [ClothFrame]) {
        // XPBD ropes (`meet_cloths` leaves VBD cloths off ropes).
        let ropes: Vec<crate::cloth_strands::Strand> = (self.strands.iter())
            .filter(|s| (self.cloths.iter()).any(|r| r.desc.id == s.cloth && r.springs.is_none()))
            .cloned()
            .collect();
        let gaps: Vec<(ClothId, f32)> = (self.cloths.iter())
            .map(|r| (r.desc.id, GAP_THICKNESSES * r.desc.thickness.max(TINY)))
            .collect();
        crate::cloth_strands::resettle(&ropes, start, state, &gaps);
        for i in 0..state.len() {
            let id = state[i].cloth;
            let Some(run) = self.cloths.iter().find(|r| r.desc.id == id) else {
                continue;
            };
            let Some(Others { walls: before, .. }) = self.others(run, start) else {
                continue;
            };
            let others: Vec<ClothSheet> = (self.sheets.iter())
                .filter(|s| s.cloth != id)
                .cloned()
                .collect();
            let after = ClothWalls::new(&others, state, 0.0, before.dx());
            let Some(first) = start.iter().find(|c| c.cloth == id) else {
                continue;
            };
            let from = &first.positions;
            let c = &mut state[i];
            if from.len() != c.positions.len() {
                continue;
            }
            before.resettle(
                &after,
                |p| from.get(p).copied(),
                (&mut c.positions, &mut c.velocities),
            );
        }
    }

    /// After every cloth stepped the slice, one contact for both sides of
    /// each meeting: a point within the gap of another cloth's triangle
    /// and the triangle's corners go apart by their masses, and lose the
    /// speed at which they closed, with Coulomb friction along it, also
    /// shared by their masses (`share_contact`). Each cloth meets the
    /// others as walls while it steps, so a light sheet on a heavy soft
    /// ball was stopped as if by a wall and the ball handed the sheet its
    /// whole push a slice late: the sheet buzzed at 3 to 10 m/s and slid
    /// off within a second. Shared, what one side gains the other loses.
    pub(super) fn share_contacts(&self, start: &[ClothFrame], state: &mut [ClothFrame]) {
        for a in 0..state.len() {
            let id = state[a].cloth;
            let Some(run) = self.cloths.iter().find(|r| r.desc.id == id) else {
                continue;
            };
            let Some(others) = self.others(run, state) else {
                continue;
            };
            let gap = GAP_THICKNESSES * run.desc.thickness.max(TINY);
            let from = (start.iter().find(|c| c.cloth == id)).map(|c| c.positions.as_slice());
            let mut shares = Shares::default();
            for i in 0..state[a].positions.len() {
                let p = Vector::from_array(state[a].positions[i]);
                let was = (from.and_then(|f| f.get(i))).map_or(p, |q| Vector::from_array(*q));
                let Some(hit) = others.walls.keep_apart(was, &mut p.clone(), gap) else {
                    continue;
                };
                let other = others.ids.get(hit.sheet as usize);
                // The sheet meets the rope, as in `meet_cloths`.
                if is_rope(run) && self.meets_ropes(other) {
                    continue;
                }
                let Some(&other) = other else {
                    continue;
                };
                let Some(theirs) = self.cloths.iter().find(|r| r.desc.id == other) else {
                    continue;
                };
                let contact = Contact {
                    point: (run, i as u32),
                    corners: (theirs, hit.points, hit.weights),
                    change: hit.change,
                };
                self.share_contact(&contact, state, &mut shares);
            }
            shares.apply(state);
        }
    }

    /// What `contact` moves and changes on both sides, into `shares`.
    fn share_contact(&self, contact: &Contact, state: &[ClothFrame], shares: &mut Shares) {
        let ((run, i), (theirs, corners, weights)) = (contact.point, contact.corners);
        let mine = run.inv_mass.get(i as usize).copied().unwrap_or(0.0);
        let w = |k: u32| theirs.inv_mass.get(k as usize).copied().unwrap_or(0.0);
        let total = mine
            + (corners.iter().zip(weights))
                .map(|(k, b)| b * b * w(*k))
                .sum::<f32>();
        if total <= TINY {
            return;
        }
        let (id, other) = (run.desc.id, theirs.desc.id);
        let both = |list: &mut Vec<(ClothId, u32, Vector)>, d: Vector| {
            list.push((id, i, d * mine / total));
            for (k, b) in corners.iter().zip(weights) {
                list.push((other, *k, -d * b * w(*k) / total));
            }
        };
        // Moved apart: the move alone, with no speed from it, which threw
        // the sheet up off the ball.
        both(&mut shares.moves, contact.change);
        let velocity = |c: ClothId, k: u32| {
            (state.iter().find(|f| f.cloth == c))
                .and_then(|f| f.velocities.get(k as usize))
                .map_or(Vector::ZERO, |v| Vector::from_array(*v))
        };
        let surface: Vector = (corners.iter().zip(weights))
            .map(|(k, b)| velocity(other, *k) * b)
            .sum();
        let relative = velocity(id, i) - surface;
        let n = contact.change.normalize_or_zero();
        let into = (-relative.dot(n)).max(0.0);
        // Friction holds as hard as the contact pushes: the closing speed
        // it takes off, and the move apart over a substep, which is what
        // holds a resting sheet up. Without that share a sheet resting on
        // the ball had next to no friction and slid off it.
        let h = self.frame_seconds / run.desc.substeps.max(1) as f32;
        let push = into + contact.change.length() / h.max(TINY);
        let slip = relative - n * relative.dot(n);
        let along = slip.length();
        let friction = run.desc.friction.max(theirs.desc.friction);
        let held = if along > TINY {
            slip * ((friction * push).min(along) / along)
        } else {
            Vector::ZERO
        };
        let dv = n * into - held;
        if dv.length() > TINY {
            both(&mut shares.speeds, dv);
        }
    }

    /// The pushes kept this frame, left on their cloths for the next.
    pub(super) fn leave_pushes(&self, state: &mut [ClothFrame]) {
        let all = std::mem::take(&mut *self.between.lock().unwrap_or_else(|e| e.into_inner()));
        let leant =
            std::mem::take(&mut *self.between_mass.lock().unwrap_or_else(|e| e.into_inner()));
        if all.is_empty() {
            return;
        }
        for cloth in state.iter_mut() {
            let n = cloth.positions.len();
            let mine: Vec<&(ClothId, u32, Vector)> = (all.iter())
                .filter(|(c, p, _)| *c == cloth.cloth && (*p as usize) < n)
                .collect();
            if mine.is_empty() {
                continue;
            }
            for (a, name) in PUSHED_AT.iter().enumerate() {
                let channel = cloth.values.channel_mut(name, n);
                channel.iter_mut().for_each(|c| *c = 0.0);
                for (_, p, push) in &mine {
                    channel[*p as usize] += push[a];
                }
            }
            // What leant on a point in the slice: the most from any one
            // substep's hits, summed over the points that hit it then.
            let channel = cloth.values.channel_mut(PUSHED_MASS, n);
            channel.iter_mut().for_each(|c| *c = 0.0);
            for ((_, p), m) in leant
                .iter()
                .filter(|((c, p), _)| *c == cloth.cloth && (*p as usize) < n)
            {
                channel[*p as usize] = *m;
            }
        }
    }
}

/// Whether `run` is all lines, without a triangle.
fn is_rope(run: &ClothRun) -> bool {
    run.desc.triangles.is_empty() && !run.desc.lines.is_empty()
}

/// Coulomb friction and the lost speed away from what the point `i` was
/// just put out of, from `was` (where the substep left it, `went` from
/// `prev`) to `x`; the momentum that took at its own `mass` (without
/// what other cloths laid on it), for what put it out.
fn put_out(
    run: &ClothRun,
    i: usize,
    (was, went): (Vector, Vector),
    (x, prev): (&mut [Vector], &mut [Vector]),
    (h, mass): (f32, f32),
) -> Option<Vector> {
    let moved = x[i] - was;
    let size = moved.length();
    if size <= TINY {
        return None;
    }
    // Coulomb: the slip along the other cloth loses at most `friction`
    // times how far the point was put out.
    let n = moved / size;
    let step = x[i] - prev[i];
    let slip = step - n * step.dot(n);
    let along = slip.length();
    if run.desc.friction > 0.0 && along > TINY {
        x[i] -= slip * ((run.desc.friction * size).min(along) / along);
    }
    // Put out, it keeps no speed away from the other cloth that the
    // putting out gave it (its velocity comes from how far it moved). A
    // point that was already leaving keeps that speed: taking it off too
    // held a soft ball that had bounced to the ball it left.
    let away = (x[i] - prev[i]).dot(n) - went.dot(n).max(0.0);
    if away > 0.0 {
        prev[i] += n * away;
    }
    Some(-((x[i] - prev[i]) - went) * (mass / h))
}

/// Keeps the points and rope pieces of `run` off the other cloths' ropes
/// (`cloth_strands.rs`) after a substep of `h`, `gap` apart, and keeps
/// what that pushed for them.
fn meet_strands(
    run: &ClothRun,
    strands: &Strands,
    (x, prev): (&mut [Vector], &mut [Vector]),
    (gap, h, own): (f32, f32, &[f32]),
    pushes: &mut Vec<(ClothId, u32, Vector)>,
) {
    let w = &run.inv_mass;
    let mass = |i: usize| own.get(i).copied().unwrap_or(run.mass[i]);
    // A rope takes the push whole, with none of the pressing mass laid on
    // it, unlike a sheet (`meet_cloths`). Laden with a sheet's mass, a
    // clothesline let the sheet hanging over it slide off within a second
    // (hanging past two seconds without), so provisional until that is
    // understood; a heavy sheet on a light rope may take the blow too hard.
    let give = |hit: StrandHit, push: Vector, pushes: &mut Vec<_>| {
        if let Some(cloth) = strands.cloth(hit.strand) {
            for (p, share) in hit.points.iter().zip(hit.weights) {
                pushes.push((cloth, *p, push * share));
            }
        }
    };
    for i in 0..x.len().min(prev.len()) {
        if w[i] <= 0.0 {
            continue;
        }
        let (was, went) = (x[i], x[i] - prev[i]);
        if let Some(hit) = strands.keep_off_point(&mut x[i], gap)
            && let Some(push) = put_out(run, i, (was, went), (x, prev), (h, mass(i)))
        {
            give(hit, push, pushes);
        }
    }
    for line in &run.desc.lines {
        let [a, b] = line.map(|i| i as usize);
        let (wa, wb) = (
            w.get(a).copied().unwrap_or(0.0),
            w.get(b).copied().unwrap_or(0.0),
        );
        if wa + wb <= 0.0 || a.max(b) >= x.len().min(prev.len()) {
            continue;
        }
        let Some((out, s, hit)) = strands.keep_off_piece((x[a], x[b]), (prev[a], prev[b]), gap)
        else {
            continue;
        };
        // The two ends share the move so that the nearest point goes out
        // the whole way (as `collide_spans` puts a piece off a body).
        let (ka, kb) = (1.0 - s, s);
        let sum = wa * ka * ka + wb * kb * kb;
        if sum <= TINY {
            continue;
        }
        let moves = [(a, ka, wa), (b, kb, wb)];
        give(
            hit,
            shift(run, &moves, out / sum, (x, prev), (h, &mass)),
            pushes,
        );
    }
    for tri in &run.desc.triangles {
        let [a, b, c] = tri.map(|i| i as usize);
        if a.max(b).max(c) >= x.len().min(prev.len()) || w[a] + w[b] + w[c] <= 0.0 {
            continue;
        }
        let (now, was) = ([x[a], x[b], x[c]], [prev[a], prev[b], prev[c]]);
        let Some((out, k, hit)) = strands.keep_off_triangle(now, was, gap) else {
            continue;
        };
        let sum = w[a] * k[0] * k[0] + w[b] * k[1] * k[1] + w[c] * k[2] * k[2];
        if sum <= TINY {
            continue;
        }
        let moves = [(a, k[0], w[a]), (b, k[1], w[b]), (c, k[2], w[c])];
        give(
            hit,
            shift(run, &moves, out / sum, (x, prev), (h, &mass)),
            pushes,
        );
    }
}

/// Moves each point of `moves` (index, weight at the contact, inverse
/// mass) by `out` times its weight and inverse mass, with friction
/// (`put_out`, at each point's own `mass`); the momentum that took, for
/// what put them out.
fn shift(
    run: &ClothRun,
    moves: &[(usize, f32, f32)],
    out: Vector,
    (x, prev): (&mut [Vector], &mut [Vector]),
    (h, mass): (f32, &dyn Fn(usize) -> f32),
) -> Vector {
    let mut push = Vector::ZERO;
    for &(i, k, w) in moves {
        if k * w <= 0.0 {
            continue;
        }
        let (was, went) = (x[i], x[i] - prev[i]);
        x[i] += out * (k * w);
        push += put_out(run, i, (was, went), (x, prev), (h, mass(i))).unwrap_or(Vector::ZERO);
    }
    push
}

/// The pushes other cloths left on `cloth` in the frame before, taken off
/// it.
pub(super) fn take_pushes(cloth: &mut ClothFrame) -> (Vec<PointPush>, Vec<PointMass>) {
    let leant: Vec<PointMass> = (cloth.values.get(PUSHED_MASS))
        .map(|m| {
            (m.iter().enumerate())
                .filter(|(_, m)| **m > 0.0)
                .map(|(i, m)| (cloth.cloth, i as u32, *m))
                .collect()
        })
        .unwrap_or_default();
    (cloth.values.channels).retain(|c| c.name != PUSHED_MASS);
    (pushes_of(cloth), leant)
}

fn pushes_of(cloth: &mut ClothFrame) -> Vec<(ClothId, u32, [f32; 3])> {
    let values = &mut cloth.values;
    let channels: Vec<Option<Vec<f32>>> = (PUSHED_AT.iter())
        .map(|name| values.get(name).map(<[f32]>::to_vec))
        .collect();
    if channels.iter().all(Option::is_none) {
        return Vec::new();
    }
    values
        .channels
        .retain(|c| !PUSHED_AT.contains(&c.name.as_str()));
    let n = cloth.positions.len();
    let at = |a: usize, i: usize| {
        (channels[a].as_ref())
            .and_then(|c| c.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    (0..n)
        .map(|i| [at(0, i), at(1, i), at(2, i)])
        .enumerate()
        .filter(|(_, p)| p.iter().any(|c| *c != 0.0))
        .map(|(i, p)| (cloth.cloth, i as u32, p))
        .collect()
}

/// One point of one cloth within the gap of another cloth's triangle.
struct Contact<'a> {
    point: (&'a ClothRun, u32),
    corners: (&'a ClothRun, [u32; 3], [f32; 3]),
    /// How far the point would go out to the gap.
    change: Vector,
}

/// The moves and velocity changes of a cloth's contacts in one pass, all
/// worked out from where the pass found the cloths, then applied.
#[derive(Default)]
struct Shares {
    moves: Vec<(ClothId, u32, Vector)>,
    speeds: Vec<(ClothId, u32, Vector)>,
}

impl Shares {
    fn apply(self, state: &mut [ClothFrame]) {
        let mut add = |list: Vec<(ClothId, u32, Vector)>, velocity: bool| {
            let mut sum: std::collections::BTreeMap<(ClothId, u32), (Vector, f32)> =
                Default::default();
            for (cloth, p, d) in list {
                let e = sum.entry((cloth, p)).or_insert((Vector::ZERO, 0.0));
                e.0 += d;
                e.1 += 1.0;
            }
            for ((cloth, p), (d, k)) in sum {
                // Moves are averaged over the contacts that made them:
                // summed, the points of a heavy box on one light hammock
                // triangle each moved its corners the whole way, several
                // times too far, and the hammock shook until the box fell
                // through (#2530). A velocity change is summed, so each
                // contact's momentum is kept.
                let d = if velocity { d } else { d / k };
                let Some(c) = state.iter_mut().find(|c| c.cloth == cloth) else {
                    continue;
                };
                let at = if velocity {
                    &mut c.velocities
                } else {
                    &mut c.positions
                };
                if let Some(x) = at.get_mut(p as usize) {
                    *x = (Vector::from_array(*x) + d).to_array();
                }
            }
        };
        add(self.moves, false);
        add(self.speeds, true);
    }
}
