//! Cloth and material taking turns through a frame.
//!
//! Cloths that meet each other (`cloth_cloth.rs`) step in the same slices,
//! with or without a material, so each takes the others' push a slice
//! late, not a frame: a frame late, soft balls thrown at each other
//! gained energy with every hit until they turned inside out.
//!
//! Stepped one after the other once a frame, sand met a sheet where the
//! sheet was at the frame's start, and the sheet felt the sand's weight
//! only in its own step after. A light sheet under a heap then sprang back
//! a few centimetres a frame through grains that had already settled, and
//! some ended up under it. So when a material meets the cloth, the frame
//! is cut into slices, one for each cloth substep up to `MOST_SLICES`
//! (fewer for XPBD cloth):
//! in each, the material steps against the cloth where the last slice
//! left it, moving on along its velocities (a slice's worth is less than
//! a cell), the cloth steps with what the material did to it in that
//! slice, and points the cloth passed go back to their side. The sheet's
//! springs and the sand's weight then meet every slice, not once a frame.
//!
//! The bodies in a slice are blended between the frame before and where
//! the solver has them now, which moves on with every push. The material
//! steps here, at the cloth's turn, so the liquid (stepped between them)
//! sees it where the frame before left it.

use parry3d::math::Rotation;

use crate::abort::Abort;
use crate::avbd_math::turned;
use crate::clock::Slice;
use crate::mpm_world::Pushed;
use crate::particle_world::blend;
use crate::rapier_solver::rapier_pose;
use crate::results::{BodyState, FrameState};
use crate::solver::SolvedFrame;
use crate::stepper::Stepper;

/// The most slices a frame is cut into: one per cloth substep at the
/// cloth's default 20, for XPBD and VBD cloth alike. A heap on a VBD
/// hammock came to rest only at one slice a substep; at 4 it kept shaking
/// at over 1 m/s. XPBD cloth had 4 while its load was what a push would
/// hold up; laden with the material's own mass (`cloth_grains.rs`), the
/// sand pushed the same stale sheet over a quarter frame, and a sheet
/// dropped on resting sand was flung up and blew the bed apart.
const MOST_SLICES: u32 = 20;

impl Stepper {
    /// Whether the cloth steps the frame in slices: with a material that
    /// meets it, or with cloths that meet each other.
    pub(crate) fn takes_turns(&self) -> bool {
        self.material_takes_turns() || self.cloths.as_ref().is_some_and(|c| c.meets_itself())
    }

    /// Whether the cloth and the material take turns through the frame.
    pub(crate) fn material_takes_turns(&self) -> bool {
        matches!((&self.cloths, &self.mpms), (Some(_), Some(m)) if m.meets_cloth())
    }

    /// Steps the material and the cloth into `frame` in turns, slice by
    /// slice, against the bodies of the frame before (`before`) and of
    /// `solved`, which moves on as either pushes them.
    pub(crate) fn step_in_turns(
        &mut self,
        solved: &mut SolvedFrame,
        before: &FrameState,
        frame: i32,
        abort: &Abort,
    ) {
        let Some(cloths) = &self.cloths else {
            return;
        };
        let count = cloths.slices(MOST_SLICES);
        let pressed = self.flips.as_ref().map(|f| f.take_cloth_push());
        if let (Some(cloths), Some(pressed)) = (&mut self.cloths, pressed) {
            // The liquid's push is for the whole frame: given once.
            cloths.push_by_liquid(pressed);
        }
        // The particles step once a frame: their push is shared out
        // evenly over the slices, so the sheet carries their weight
        // through the whole frame (`particle_cloth.rs`, `cloth_grains.rs`).
        let share = 1.0 / count.max(1) as f32;
        let particle_pushes: Vec<_> = (self.particles.as_ref())
            .map(|p| p.take_cloth_pushes())
            .unwrap_or_default()
            .into_iter()
            .map(|(id, point, j)| (id, point, j.map(|v| v * share)))
            .collect();
        // Where the bodies are at the start of each slice.
        let mut start = bodies_of(before, before.bodies.clone());
        for n in 0..count {
            if abort.asked() {
                break;
            }
            let extra = particle_pushes.clone();
            self.step_slice(
                solved,
                &mut start,
                (frame, Slice::nth(n, count)),
                extra,
                abort,
            );
            if let Some(cloths) = &mut self.cloths {
                cloths.push_by_liquid(Vec::new());
            }
        }
        if let Some(w) = &mut self.mpms {
            w.pace(frame);
        }
        if let Some(w) = &mut self.cloths {
            w.pace(frame);
        }
    }

    /// One slice: the material, then the cloth, then the points the cloth
    /// passed back to their side.
    fn step_slice(
        &mut self,
        solved: &mut SolvedFrame,
        before: &mut FrameState,
        (frame, slice): (i32, Slice),
        extra: Vec<(crate::cloth::ClothId, u32, [f32; 3])>,
        abort: &Abort,
    ) {
        let material = self.material_takes_turns();
        let Some(cloths) = &mut self.cloths else {
            return;
        };
        cloths.pace_slice(frame, slice);
        let start = material.then(|| self.mpm_state.clone());
        // Where the bodies would get to in this slice, pushed or not.
        let (_, reached) = slice_states(before, &solved.state, slice);
        let mut given = Vec::new();
        if material {
            given = self.step_material_slice(solved, before, (frame, slice), abort);
            if abort.gave_up() {
                return;
            }
        }
        let Some(cloths) = &mut self.cloths else {
            return;
        };
        // The particles' share of their push for this slice, on top of
        // the material's (or alone, when only cloth meets cloth).
        if material {
            cloths.add_grains(extra);
        } else {
            cloths.push_by_grains(extra);
        }
        let movers = if cloths.pushes_bodies() {
            self.solver.movers()
        } else {
            Vec::new()
        };
        let (from, mut to) = slice_states(before, &solved.state, slice);
        // The liquid the cloth floats in (`cloth_liquid.rs`).
        to.flips = std::mem::take(&mut solved.state.flips);
        let was = self.cloth_state.clone();
        let air =
            crate::rule_fields::Fields::new(self.smokes.as_ref(), &self.smoke_state, None, &to)
                .with_free_air(self.free_air.as_ref());
        let pushes = cloths.step(
            &mut self.cloth_state,
            (&from, &to),
            movers,
            (frame, &air),
            abort,
        );
        solved.state.flips = to.flips;
        if abort.gave_up() {
            return;
        }
        if !pushes.is_empty() {
            let rest = (1.0 - slice.to) * self.clock.step_seconds(frame) as f32;
            self.solver.push(&carried_on(pushes.clone(), rest));
            solved.state.bodies = self.solver.current(frame).state.bodies;
            given.extend(pushes);
        }
        if let (Some(mpms), Some(start)) = (&self.mpms, &start) {
            mpms.resettle(&mut self.mpm_state, start, (&was, &self.cloth_state));
        }
        *before = bodies_of(before, moved(reached.bodies, &given));
    }

    /// The material's step in a slice, against the cloth where the last
    /// slice left it; what it did to the cloth goes to the cloth.
    fn step_material_slice(
        &mut self,
        solved: &mut SolvedFrame,
        before: &FrameState,
        (frame, slice): (i32, Slice),
        abort: &Abort,
    ) -> Vec<Pushed> {
        let Some(mpms) = &mut self.mpms else {
            return Vec::new();
        };
        mpms.pace_slice(frame, slice);
        mpms.see_cloths(&self.cloth_state);
        let movers = if mpms.pushes_bodies() {
            self.solver.movers()
        } else {
            Vec::new()
        };
        let (from, to) = slice_states(before, &solved.state, slice);
        let air =
            crate::rule_fields::Fields::new(self.smokes.as_ref(), &self.smoke_state, None, &to)
                .with_free_air(self.free_air.as_ref());
        let pushes = mpms.step(
            &mut self.mpm_state,
            (&from, &to),
            movers,
            (frame, &air),
            abort,
        );
        if abort.gave_up() {
            return Vec::new();
        }
        if !pushes.is_empty() {
            let rest = (1.0 - slice.to) * self.clock.step_seconds(frame) as f32;
            self.solver.push(&carried_on(pushes.clone(), rest));
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
        if let (Some(mpms), Some(cloths)) = (&self.mpms, &mut self.cloths) {
            cloths.push_by_grains(mpms.take_cloth_grains());
            cloths.weigh_by_grains(mpms.take_cloth_grain_masses(), mpms.take_cloth_grain_flow());
        }
        pushes
    }
}

/// `pushes` given at the end of a slice, `rest` seconds before the frame
/// ends: a body whose speed they change also ends the frame elsewhere, as
/// far as the change carries it in that time. The solver has the body
/// where it was going to be at the frame's end, and the slices after this
/// one blend it from the frame before towards there: a box sinking into
/// snow, stopped in the first slice, still sank on along its old path in
/// every slice after, and the snow stopped it again each time, four times
/// over, until it flew up at 11 m/s.
fn carried_on(mut pushes: Vec<Pushed>, rest: f32) -> Vec<Pushed> {
    for p in &mut pushes {
        p.shift += p.linear * rest;
        p.turn = (turned(Rotation::IDENTITY, p.angular * rest) * p.turn).normalize();
    }
    pushes
}

/// `state` with only `bodies`, the rest of it left out (all a slice reads
/// of where the bodies start).
fn bodies_of(state: &FrameState, bodies: Vec<BodyState>) -> FrameState {
    FrameState {
        frame: state.frame,
        bodies,
        broken: state.broken.clone(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: state.shapes.clone(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    }
}

/// `bodies` moved as `given` moved them (each by its shift and turn, the
/// turn about where the body is).
fn moved(mut bodies: Vec<BodyState>, given: &[Pushed]) -> Vec<BodyState> {
    for p in given {
        let Some(b) = bodies.iter_mut().find(|b| b.id == p.body) else {
            continue;
        };
        let at = rapier_pose(b.pose);
        let pose = p.moved(at.translation, at);
        let q = pose.rotation;
        b.pose.position = pose.translation.to_array();
        b.pose.rotation = [q.x, q.y, q.z, q.w];
    }
    bodies
}

/// The bodies at the start and the end of `slice`: blended between the
/// frame before (`before`) and `now`. Only the bodies, what was broken
/// and the reshaped bodies are kept.
fn slice_states(before: &FrameState, now: &FrameState, slice: Slice) -> (FrameState, FrameState) {
    let at = |t: f32| FrameState {
        frame: now.frame,
        // `before` is where the slice starts: the rest of the frame from
        // there, the body moving on as the solver now has it end.
        bodies: bodies_at(
            before,
            now,
            (t - slice.from) / (1.0 - slice.from).max(f32::EPSILON),
        ),
        broken: now.broken.clone(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: now.shapes.clone(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    };
    (at(slice.from), at(slice.to))
}

/// Every body of `now`, `t` of the way there from `before`.
fn bodies_at(before: &FrameState, now: &FrameState, t: f32) -> Vec<BodyState> {
    (now.bodies.iter())
        .map(|b| {
            let a = before.body(b.id).unwrap_or(b);
            if t >= 1.0 {
                return *b;
            }
            if t <= 0.0 {
                return BodyState { pose: a.pose, ..*b };
            }
            let pose = blend(a, b, t);
            let q = pose.rotation;
            BodyState {
                pose: crate::setup::Pose {
                    position: [pose.translation.x, pose.translation.y, pose.translation.z],
                    rotation: [q.x, q.y, q.z, q.w],
                },
                ..*b
            }
        })
        .collect()
}
