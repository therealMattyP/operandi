//! Motion blur for the shown simulation: how simulated bodies, cloth and
//! particles move around the frame they show, so a render's samples
//! across the shutter (`Editor::evaluated_at`, the app's render_motion.rs)
//! see them move instead of standing still at every sample.
//!
//! - **Bodies** (and items riding on them): their places one frame before
//!   and one frame after the shown frame, the frame after only when it is
//!   simulated already (otherwise the last step goes on). Between two
//!   places a body turns about its mesh's centre while that centre moves in
//!   a straight line, so a spinning body blurs along an arc and lands
//!   exactly on each simulated frame. Places, not velocities: a solver's
//!   velocity is its centre of mass's, which the scene doesn't know.
//! - **Cloth and points** (particles, sand, snow, soil, liquids,
//!   whitewater): each point goes on in a straight line at its simulated
//!   velocity for the simulated seconds the shutter covers.
//!
//! Built with the shown simulation (`physics_runtime.rs`); never saved and
//! never compared, like the poses. The rules are Operandi's own and
//! *provisional* (PHYS-Q45 in docs/SPECIFICATION_QUESTIONS.md).

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{DMat4, DQuat, DVec3};

use crate::Scene;
use crate::physics_cloth::ClothPoints;
use crate::physics_items::PhysicsPoses;
use crate::physics_particles::{ParticlePoints, PointData};

/// A body's places around the shown frame, as world matrices of its item.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodySteps {
    /// One frame before; `None` where that frame isn't simulated.
    pub before: Option<DMat4>,
    /// One frame after; `None` where that frame isn't simulated yet.
    pub after: Option<DMat4>,
}

/// What the shown simulation moves by around its frame.
#[derive(Debug, Default)]
pub struct MotionParts {
    /// The frame the simulation shows.
    pub frame: i64,
    /// Each simulated body item's places around the frame.
    pub bodies: BTreeMap<u64, BodySteps>,
    /// Each simulated cloth's point velocities (m/s, world space).
    pub cloth: BTreeMap<u64, Arc<Vec<DVec3>>>,
    /// Simulated seconds in one frame for each cloth and each item shown
    /// as points: the frame's own length at real time.
    pub seconds: BTreeMap<u64, f64>,
}

/// A scene moved off the frame its simulation shows (`move_to`).
#[derive(Debug)]
pub struct Moved {
    /// How many frames (any fraction) from the shown frame.
    pub frames: f64,
    /// The particles as the frame shows them: Particle Surfaces are built
    /// from these (the shown frame's surface, already cached) and then
    /// moved, so every sample has the same polygons and the surface blurs
    /// (physics_surface_motion.rs).
    pub points: ParticlePoints,
}

/// The shown simulation's motion (`Scene::physics_motion`). Shared by
/// scene copies, never saved, and equal to any other: like
/// `PhysicsPoses`, a view of the cache.
#[derive(Clone, Default)]
pub struct PhysicsMotion {
    parts: Option<Arc<MotionParts>>,
    moved: Option<Arc<Moved>>,
}

impl PhysicsMotion {
    pub fn new(parts: MotionParts) -> Self {
        let moves = !parts.bodies.is_empty() || !parts.seconds.is_empty();
        Self {
            parts: moves.then(|| Arc::new(parts)),
            moved: None,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_none()
    }
    /// The frame the motion is around; `None` without any.
    pub fn frame(&self) -> Option<i64> {
        self.parts.as_ref().map(|p| p.frame)
    }
    pub fn parts(&self) -> Option<&MotionParts> {
        self.parts.as_deref()
    }
    /// Where the scene was moved from, on a scene `move_to` moved.
    pub fn moved(&self) -> Option<&Moved> {
        self.moved.as_deref()
    }
}

impl PartialEq for PhysicsMotion {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for PhysicsMotion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.parts() {
            Some(p) => write!(
                f,
                "PhysicsMotion(frame {}, {} bodies, {} point items, moved {:?})",
                p.frame,
                p.bodies.len(),
                p.seconds.len(),
                self.moved.as_ref().map(|m| m.frames)
            ),
            None => write!(f, "PhysicsMotion(none)"),
        }
    }
}

/// Moves `scene`'s shown simulation to `frame` (any fraction): bodies,
/// cloth and points where they are that far from the frame they show.
/// Nothing changes at the shown frame itself, without motion, or on a
/// scene moved already (it is moved from the shown frame only).
pub fn move_to(scene: &mut Scene, frame: f64) {
    let Some(parts) = scene.physics_motion.parts.clone() else {
        return;
    };
    let frames = frame - parts.frame as f64;
    if frames == 0.0 || !frames.is_finite() || scene.physics_motion.moved.is_some() {
        return;
    }
    let poses = moved_poses(scene, &parts, frames);
    let cloth = moved_cloth(&scene.cloth_points, &parts, frames);
    let points = moved_points(&scene.particle_points, &parts, frames);
    scene.physics_motion.moved = Some(Arc::new(Moved {
        frames,
        points: std::mem::replace(&mut scene.particle_points, points),
    }));
    scene.physics_poses = poses;
    scene.cloth_points = cloth;
}

/// Every shown body's place `frames` from the shown frame.
fn moved_poses(scene: &Scene, parts: &MotionParts, frames: f64) -> PhysicsPoses {
    let poses = (scene.physics_poses.iter())
        .map(|(id, now)| {
            let centre = scene
                .item(id)
                .and_then(|i| i.mesh.bounds())
                .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5);
            let moved = (parts.bodies.get(&id))
                .and_then(|steps| body_at(now, steps, centre, frames))
                .unwrap_or(now);
            (id, moved)
        })
        .collect();
    PhysicsPoses::new(poses)
}

/// A body at `now` with `steps` around it, `frames` later (earlier when
/// negative): toward the place on that side, or on from the other side's
/// step when that one isn't known. `None` without either.
pub fn body_at(now: DMat4, steps: &BodySteps, centre: DVec3, frames: f64) -> Option<DMat4> {
    let (other, t) = match (frames >= 0.0, steps.before, steps.after) {
        (true, _, Some(after)) => (after, frames),
        (true, Some(before), None) => (before, -frames),
        (false, Some(before), _) => (before, -frames),
        (false, None, Some(after)) => (after, frames),
        _ => return None,
    };
    toward(now, other, centre, t)
}

/// The rigid move from `a` toward `b` by `t` (any real; 1 is `b`): the
/// item's `centre` (its own space) on a straight line, the turn about
/// it. `None` where a matrix doesn't come apart into scale, turn and
/// place.
pub fn toward(a: DMat4, b: DMat4, centre: DVec3, t: f64) -> Option<DMat4> {
    let (scale, turn_a, _) = a.to_scale_rotation_translation();
    let (_, turn_b, _) = b.to_scale_rotation_translation();
    if !(scale.is_finite() && turn_a.is_finite() && turn_b.is_finite()) {
        return None;
    }
    let (ca, cb) = (a.transform_point3(centre), b.transform_point3(centre));
    let mut step = turn_b.normalize() * turn_a.normalize().inverse();
    // The short way round.
    if step.w < 0.0 {
        step = -step;
    }
    let (axis, angle) = step.to_axis_angle();
    let turn = DQuat::from_axis_angle(axis, angle * t) * turn_a.normalize();
    let place = ca.lerp(cb, t);
    let moved = DMat4::from_translation(place)
        * DMat4::from_scale_rotation_translation(scale, turn, DVec3::ZERO)
        * DMat4::from_translation(-centre);
    moved.is_finite().then_some(moved)
}

/// Every simulated cloth's points `frames` from the shown frame.
fn moved_cloth(cloth: &ClothPoints, parts: &MotionParts, frames: f64) -> ClothPoints {
    let mut points = BTreeMap::new();
    let mut cuts = BTreeMap::new();
    for (id, now) in cloth.iter() {
        let moved = (parts.cloth.get(&id).zip(parts.seconds.get(&id)))
            .filter(|(v, _)| v.len() == now.len())
            .map(|(v, s)| Arc::new(ahead(now, v, s * frames)));
        points.insert(id, moved.unwrap_or_else(|| Arc::clone(now)));
        if let Some(cut) = cloth.cut(id) {
            cuts.insert(id, Arc::clone(cut));
        }
    }
    ClothPoints::with_cuts(points, cuts)
}

/// Every shown system's points `frames` from the shown frame, each in its
/// item's space as before.
fn moved_points(shown: &ParticlePoints, parts: &MotionParts, frames: f64) -> ParticlePoints {
    let points = (shown.iter())
        .map(|(id, p)| {
            let data = (parts.seconds.get(&id))
                .filter(|_| p.data.velocities.len() == p.data.len())
                .map_or_else(
                    || Arc::clone(&p.data),
                    |s| {
                        Arc::new(PointData {
                            positions: ahead(&p.data.positions, &p.data.velocities, s * frames),
                            ..(*p.data).clone()
                        })
                    },
                );
            (id, (data, p.world))
        })
        .collect();
    ParticlePoints::new(points).held_from(shown)
}

/// `points` after `seconds` at `velocities` (m/s).
fn ahead(points: &[DVec3], velocities: &[DVec3], seconds: f64) -> Vec<DVec3> {
    (points.iter().zip(velocities))
        .map(|(p, v)| *p + *v * seconds)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics_cloth::ClothCut;

    /// A torn, burnt cloth stays cut while motion blur moves it.
    #[test]
    fn a_blurred_cloth_keeps_its_cuts() {
        let cut = Arc::new(ClothCut {
            burnt: vec![false, true],
            torn: vec![[0, 1]],
        });
        let still = ClothPoints::with_cuts(
            BTreeMap::from([(7, Arc::new(vec![DVec3::ZERO; 2]))]),
            BTreeMap::from([(7, Arc::clone(&cut))]),
        );
        let parts = MotionParts {
            frame: 1,
            bodies: BTreeMap::new(),
            cloth: BTreeMap::from([(7, Arc::new(vec![DVec3::X; 2]))]),
            seconds: BTreeMap::from([(7, 0.5)]),
        };
        let moved = moved_cloth(&still, &parts, 1.0);
        assert_eq!(moved.get(7).unwrap()[0], DVec3::X * 0.5);
        assert_eq!(moved.cut(7), Some(&cut));
    }
}
