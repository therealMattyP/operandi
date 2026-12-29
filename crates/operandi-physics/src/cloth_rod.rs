//! Ropes as Cosserat rods (Kugelstadt and Schömer 2016, "Position and
//! Orientation Based Cosserat Rods", SCA): each rope piece (a line) has
//! a turn, its material frame, besides its two points. A stretch-shear
//! constraint keeps the frame's third axis along the piece, and a
//! bend-twist constraint keeps the turn from one piece to the next (the
//! Darboux vector) at its rest value. So a rope keeps its rest bend and
//! twist, and a curl keeps its turns, where distance springs over two
//! pieces held only the angle at each point and let a helix unwind.
//!
//! Each piece is kept by its lower point: a frame stores the turn and
//! spin per point (`ClothFrame::turns`, `spins`), so they stay put when
//! points burn or springs tear. A point that is the lower end of two
//! lines (a rope branching there) keeps only the first.
//!
//! Operandi's own code, written from the paper's constraints, as
//! position-based projections once per substep.

use std::collections::BTreeSet;

use parry3d::math::Rotation;
use rapier3d::math::Vector;

/// Passes of both constraints a substep. They are cheap next to the
/// cloth's springs, and at one a long, fine curl (48 pieces over 12 cm)
/// bounced between 1.1 and 2.4 times its rest length at 20 substeps
/// where four keep it near 1.4.
const PASSES: usize = 4;

/// Shorter than this a piece has no direction.
const TINY: f32 = 1.0e-9;

/// How easily a rod bends and twists: compliance per metre of joint
/// length cubed (`Rods::project`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Compliance {
    pub bend: f32,
    pub twist: f32,
}

impl Compliance {
    /// The same for both (a rod that twists as easily as it bends).
    #[cfg(test)]
    pub(crate) fn even(c: f32) -> Compliance {
        Compliance { bend: c, twist: c }
    }
}

/// One rope piece: its lower and upper point, rest length, inverse
/// rotational mass and rest turn.
#[derive(Clone, Copy, Debug)]
struct Piece {
    a: u32,
    b: u32,
    rest: f32,
    inv_turn_mass: f32,
}

/// Two pieces meeting at a point, and the turn from the first to the
/// second at rest.
#[derive(Clone, Copy, Debug)]
struct Joint {
    s: u32,
    t: u32,
    rest: Rotation,
}

/// A cloth's ropes as rods.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rods {
    pieces: Vec<Piece>,
    joints: Vec<Joint>,
    /// Per piece, the joints whose later piece it is.
    closing: Vec<Vec<u32>>,
    /// Per point, the rest turn of the piece it keeps.
    rest_turns: Vec<Rotation>,
    /// Pieces pinned at both ends, by their lower point, with their turn
    /// in the pin frame's space: they turn with the pin frame (a hair's
    /// root holds its curl's direction).
    held: Vec<(u32, Rotation)>,
}

/// A cloth's rope turns and spins through one frame.
pub(crate) struct Turning {
    turns: Vec<Rotation>,
    before: Vec<Rotation>,
    spins: Vec<Vector>,
}

impl Turning {
    /// The turn of the piece kept by point `i`.
    pub(crate) fn turn(&self, i: u32) -> Rotation {
        self.turns[i as usize]
    }

    /// Sets the turn of the piece kept by point `i` (a held root).
    pub(crate) fn set_turn(&mut self, i: u32, q: Rotation) {
        self.turns[i as usize] = q;
    }
}

/// The turn that takes the Z axis onto `d` the shortest way: a piece's
/// rest frame. Any frame does, as long as the rest turns from piece to
/// piece are measured between the same ones.
fn frame_along(d: Vector) -> Rotation {
    Rotation::from_rotation_arc(Vector::Z, d.normalize())
}

impl Rods {
    /// The rods of the lines `lines` (each pair once, lower first) over
    /// the rest points `p`, with the points' masses.
    /// Pieces with both ends in `pinned` hold their turn in the space of
    /// the pin frame, which is `unframe` from the world at rest.
    pub(crate) fn new(
        p: &[Vector],
        lines: &BTreeSet<(u32, u32)>,
        mass: &[f32],
        (pinned, unframe): (&[u32], Rotation),
    ) -> Rods {
        let n = p.len();
        let mut kept = vec![false; n];
        let mut pieces = Vec::new();
        let mut rest_turns = vec![Rotation::IDENTITY; n];
        for &(a, b) in lines {
            let d = p[b as usize] - p[a as usize];
            let rest = d.length();
            if kept[a as usize] || rest <= TINY {
                continue;
            }
            kept[a as usize] = true;
            rest_turns[a as usize] = frame_along(d);
            // A piece's turn weighs as its two ends' share of mass at its
            // length.
            let m = 0.5 * (mass[a as usize] + mass[b as usize]);
            let inv_turn_mass = if m > TINY {
                1.0 / (m * rest * rest)
            } else {
                0.0
            };
            pieces.push(Piece {
                a,
                b,
                rest,
                inv_turn_mass,
            });
        }
        let mut at: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (s, piece) in pieces.iter().enumerate() {
            at[piece.a as usize].push(s as u32);
            at[piece.b as usize].push(s as u32);
        }
        let joints: Vec<Joint> = (at.iter())
            .filter_map(|meet| match meet[..] {
                [s, t] => {
                    let (qs, qt) = (
                        rest_turns_of(&pieces, &rest_turns, s),
                        rest_turns_of(&pieces, &rest_turns, t),
                    );
                    Some(Joint {
                        s,
                        t,
                        rest: qs.conjugate() * qt,
                    })
                }
                _ => None,
            })
            .collect();
        let mut closing = vec![Vec::new(); pieces.len()];
        for (j, joint) in joints.iter().enumerate() {
            closing[joint.s.max(joint.t) as usize].push(j as u32);
        }
        let held = (pieces.iter())
            .filter(|piece| pinned.contains(&piece.a) && pinned.contains(&piece.b))
            .map(|piece| (piece.a, unframe * rest_turns[piece.a as usize]))
            .collect();
        Rods {
            pieces,
            joints,
            closing,
            rest_turns,
            held,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The rest turn of the piece from `a` to `b`, when it is a rod
    /// piece kept by its lower point (strands.rs finds a root's frame).
    pub(crate) fn piece_rest_turn(&self, a: u32, b: u32) -> Option<(u32, Rotation)> {
        let (lo, hi) = (a.min(b), a.max(b));
        (self.pieces.iter())
            .any(|p| p.a == lo && p.b == hi)
            .then(|| (lo, self.rest_turns[lo as usize]))
    }

    /// Every point's turn at rest.
    #[cfg(test)]
    fn rest_turns(&self) -> &[Rotation] {
        &self.rest_turns
    }

    /// The turns and spins a frame stored (`ClothFrame::turns`,
    /// `spins`), or the rest turns and none for a frame without.
    pub(crate) fn start(&self, turns: &[[f32; 4]], spins: &[[f32; 3]]) -> Turning {
        let n = self.rest_turns.len();
        let (turns, spins) = if turns.len() == n && spins.len() == n {
            (
                turns.iter().map(|q| Rotation::from_array(*q)).collect(),
                spins.iter().map(|w| Vector::from_array(*w)).collect(),
            )
        } else {
            (self.rest_turns.clone(), vec![Vector::ZERO; n])
        };
        Turning {
            before: Vec::new(),
            turns,
            spins,
        }
    }

    /// The start of a substep: each piece turns by its spin, damped by
    /// `keep`, over `h` seconds.
    pub(crate) fn predict(&self, at: &mut Turning, keep: f32, h: f32) {
        at.before.clone_from(&at.turns);
        for w in &mut at.spins {
            *w *= keep;
        }
        self.spin(&mut at.turns, &at.spins, h);
    }

    /// The constraints for one substep (`project`), with each held piece
    /// turned by `pin` of its lower point (the pin frame's turn, or the
    /// surface's it rides on); `compliance` is the bend and the twist
    /// compliance.
    pub(crate) fn hold(
        &self,
        at: &mut Turning,
        (inv_mass, x): (&[f32], &mut [Vector]),
        (compliance, pin): (Compliance, &dyn Fn(u32) -> Rotation),
        h: f32,
    ) {
        for &(i, local) in &self.held {
            at.turns[i as usize] = pin(i) * local;
        }
        for _ in 0..PASSES {
            self.project(inv_mass, (x, &mut at.turns), compliance, h);
        }
    }

    /// The end of a substep: the spins from how far the pieces turned.
    pub(crate) fn settle(&self, at: &mut Turning, h: f32) {
        self.spins_from((&at.before, &at.turns), h, &mut at.spins);
    }

    /// The turns and spins for a frame to store.
    pub(crate) fn store(&self, at: &Turning) -> (Vec<[f32; 4]>, Vec<[f32; 3]>) {
        (
            at.turns.iter().map(|q| q.to_array()).collect(),
            at.spins.iter().map(|w| w.to_array()).collect(),
        )
    }

    /// Turns each piece by its spin over `h` seconds.
    fn spin(&self, turns: &mut [Rotation], spins: &[Vector], h: f32) {
        for piece in &self.pieces {
            let i = piece.a as usize;
            let w = spins[i];
            let angle = w.length() * h;
            if angle > TINY {
                turns[i] =
                    (Rotation::from_axis_angle(w / w.length(), angle) * turns[i]).normalize();
            }
        }
    }

    /// Each piece's spin from how far it turned in `h` seconds since
    /// `before`.
    fn spins_from(
        &self,
        (before, turns): (&[Rotation], &[Rotation]),
        h: f32,
        spins: &mut [Vector],
    ) {
        for piece in &self.pieces {
            let i = piece.a as usize;
            let mut d = turns[i] * before[i].conjugate();
            if d.w < 0.0 {
                d = -d;
            }
            spins[i] = Vector::new(d.x, d.y, d.z) * (2.0 / h);
        }
    }

    /// One pass of both constraints: the pieces' stretch and shear, then
    /// their bend and twist with `compliance` over a substep of `h`
    /// seconds. Bend and twist each have their own compliance. The cloth's bend compliance is per metre of joint length
    /// cubed here, so that rods are about as soft as the bend springs
    /// were on ordinary ropes: as a lateral spring at each joint (over
    /// the length squared) a rope of 10 cm pieces at the default
    /// compliance stood out straight past a ball it draped over before.
    /// Finer ropes bend more easily, as with the springs; light hair is
    /// held stiff by either.
    fn project(
        &self,
        inv_mass: &[f32],
        (x, turns): (&mut [Vector], &mut [Rotation]),
        compliance: Compliance,
        h: f32,
    ) {
        let bend = |joint: &Joint, turns: &mut [Rotation]| {
            let (s, t) = (self.pieces[joint.s as usize], self.pieces[joint.t as usize]);
            let l = 0.5 * (s.rest + t.rest);
            let per = (h * h * l * l * l).max(TINY);
            let alpha = (compliance.bend / per, compliance.twist / per);
            bend_twist(joint, (s, t), turns, alpha);
        };
        // Each piece with the joints it closes, along the rope and back:
        // one way only, a long rope's weight reached the root a piece a
        // pass and the curl sagged.
        for (piece, joints) in self.pieces.iter().zip(&self.closing) {
            stretch_shear(piece, inv_mass, x, turns);
            for &j in joints {
                bend(&self.joints[j as usize], turns);
            }
        }
        for (piece, joints) in self.pieces.iter().zip(&self.closing).rev() {
            for &j in joints.iter().rev() {
                bend(&self.joints[j as usize], turns);
            }
            stretch_shear(piece, inv_mass, x, turns);
        }
    }
}

fn rest_turns_of(pieces: &[Piece], rest_turns: &[Rotation], s: u32) -> Rotation {
    rest_turns[pieces[s as usize].a as usize]
}

/// The quaternion product of the pure quaternion `v` with `q`.
fn pure(v: Vector) -> Rotation {
    Rotation::from_xyzw(v.x, v.y, v.z, 0.0)
}

/// Keeps the piece's frame's third axis along it (the paper's
/// stretch-shear constraint, its projection eq. 37).
fn stretch_shear(piece: &Piece, inv_mass: &[f32], x: &mut [Vector], turns: &mut [Rotation]) {
    let (a, b) = (piece.a as usize, piece.b as usize);
    let (wa, wb, wq) = (inv_mass[a], inv_mass[b], piece.inv_turn_mass);
    let l = piece.rest;
    let sum = wa + wb + 4.0 * wq * l * l;
    if sum <= TINY {
        return;
    }
    let q = turns[a];
    let d3 = q * Vector::Z;
    let gamma = (x[b] - x[a]) / l - d3;
    x[a] += gamma * (wa * l / sum);
    x[b] -= gamma * (wb * l / sum);
    if wq > 0.0 {
        let e3 = Rotation::from_xyzw(0.0, 0.0, -1.0, 0.0);
        let dq = pure(gamma) * q * e3;
        let k = wq * l * l / sum;
        let turned = Rotation::from_xyzw(
            q.x + dq.x * k,
            q.y + dq.y * k,
            q.z + dq.z * k,
            q.w + dq.w * k,
        );
        turns[a] = turned.normalize();
    }
}

/// Keeps the turn from one piece to the next at rest (the paper's
/// bend-twist constraint, its projection eq. 40), softened by `alpha`:
/// the bend's, then the twist's. The Darboux vector's first two parts
/// are the bend about the piece's frame axes, the third is the twist
/// about the piece (the paper's diagonal stiffness), so each part is
/// scaled by its own share.
fn bend_twist(
    joint: &Joint,
    (s, t): (Piece, Piece),
    turns: &mut [Rotation],
    (bend, twist): (f32, f32),
) {
    let (i, j) = (s.a as usize, t.a as usize);
    let (ws, wt) = (s.inv_turn_mass, t.inv_turn_mass);
    let w = ws + wt;
    if w <= TINY {
        return;
    }
    let (qs, qt) = (turns[i], turns[j]);
    let omega = qs.conjugate() * qt;
    let rest = joint.rest;
    // The rest turn or its negative, whichever is nearer (both are the
    // same rotation).
    let near = |r: Rotation| {
        let d = omega - r;
        d.x * d.x + d.y * d.y + d.z * d.z + d.w * d.w
    };
    let rest = if near(rest) <= near(-rest) {
        rest
    } else {
        -rest
    };
    let (kb, kt) = (1.0 / (w + bend), 1.0 / (w + twist));
    let off = Vector::new(
        (omega.x - rest.x) * kb,
        (omega.y - rest.y) * kb,
        (omega.z - rest.z) * kt,
    );
    let ds = qt * pure(off);
    let dt = qs * pure(off);
    let add = |q: Rotation, d: Rotation, k: f32| {
        Rotation::from_xyzw(q.x + d.x * k, q.y + d.y * k, q.z + d.z * k, q.w + d.w * k).normalize()
    };
    turns[i] = add(qs, ds, ws);
    turns[j] = add(qt, dt, -wt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_frame_turns_onto_its_piece() {
        // A piece along X held at both ends, its frame along Z: the
        // stretch-shear projection turns the frame onto X.
        let x = [Vector::ZERO, Vector::X];
        let lines: BTreeSet<(u32, u32)> = [(0, 1)].into();
        let rods = Rods::new(&x, &lines, &[1.0, 1.0], (&[], Rotation::IDENTITY));
        let mut turns = vec![Rotation::IDENTITY; 2];
        let mut p = x.to_vec();
        for _ in 0..50 {
            rods.project(
                &[0.0, 0.0],
                (&mut p, &mut turns),
                Compliance::even(0.0),
                0.01,
            );
        }
        let d3 = turns[0] * Vector::Z;
        assert!(d3.dot(Vector::X) > 0.999, "the frame points along {d3:?}");
        assert!(p[1] == Vector::X, "held points stay put");
    }

    #[test]
    fn a_bent_joint_turns_back_to_rest() {
        // Two pieces along X at rest; the second's frame twisted 30°
        // about its axis comes back.
        let x = [Vector::ZERO, Vector::X, Vector::X * 2.0];
        let lines: BTreeSet<(u32, u32)> = [(0, 1), (1, 2)].into();
        let rods = Rods::new(&x, &lines, &[1.0; 3], (&[], Rotation::IDENTITY));
        let mut turns = rods.rest_turns().to_vec();
        let twist = Rotation::from_axis_angle(Vector::X, 30f32.to_radians());
        turns[1] = twist * turns[1];
        let mut p = x.to_vec();
        for _ in 0..50 {
            rods.project(&[0.0; 3], (&mut p, &mut turns), Compliance::even(0.0), 0.01);
        }
        let between = turns[0].conjugate() * turns[1];
        let rest = rods.joints[0].rest;
        let off = (between.dot(rest)).abs();
        assert!(off > 0.9999, "the joint's turn is off rest: {off}");
    }

    #[test]
    fn a_rod_free_to_twist_keeps_its_twist_but_not_its_bend() {
        // Twist compliance far above the bend's: a twisted joint stays
        // twisted, a bent one still turns back.
        let x = [Vector::ZERO, Vector::X, Vector::X * 2.0];
        let lines: BTreeSet<(u32, u32)> = [(0, 1), (1, 2)].into();
        let rods = Rods::new(&x, &lines, &[1.0; 3], (&[], Rotation::IDENTITY));
        let loose = Compliance {
            bend: 0.0,
            twist: 1.0e6,
        };
        let angle_off = |by: Rotation| {
            let mut turns = rods.rest_turns().to_vec();
            turns[1] = by * turns[1];
            let mut p = x.to_vec();
            for _ in 0..50 {
                rods.project(&[0.0; 3], (&mut p, &mut turns), loose, 0.01);
            }
            let between = turns[0].conjugate() * turns[1];
            2.0 * between.dot(rods.joints[0].rest).abs().min(1.0).acos()
        };
        let thirty = 30f32.to_radians();
        let twisted = angle_off(Rotation::from_axis_angle(Vector::X, thirty));
        let bent = angle_off(Rotation::from_axis_angle(Vector::Y, thirty));
        assert!(twisted > 0.9 * thirty, "the twist went back to {twisted}");
        assert!(bent < 0.01, "the bend stayed at {bent}");
    }
}
