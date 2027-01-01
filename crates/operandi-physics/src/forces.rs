//! Forces and goals (stage 3): fields that push dynamic bodies, and goal
//! poses that pull a body towards an animated target.
//!
//! Every solver applies them the same way: before each substep, a force
//! becomes a change of velocity (`F / m · h`) on each body it reaches, at
//! the body's centre of mass. That keeps the two solvers in step, needs no
//! solver state (a snapshot stays as it was), and is exact on every
//! machine: plain `f32` arithmetic in a fixed order, and a noise made of
//! integer hashes.
//!
//! The force kinds follow the ones in aisPhysics (`forces.py`, MIT; notice
//! in LICENSES/MIT-aisPhysics.txt), written anew: wind pulls towards a
//! speed instead of pushing at a fixed rate, and turbulence is a value
//! noise of our own. Every name is provisional until the Dynamics
//! behaviour spec lands.

use serde::{Deserialize, Serialize};

use crate::clock::Clock;
use crate::error::{PhysicsError, Result};
use crate::hooks::{HookBody, HookStep, StepHook};
use rapier3d::parry::shape::TriMesh;

use crate::rule_fields::Fields;
use crate::setup::{BodyId, Pose, Vec3};
use crate::smoke::SmokeId;
use crate::values::{Values, default_of};

/// A force's identity, stable across edits; forces apply in id order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ForceId(pub u64);

/// What a force does. Axis-based kinds use the force frame's Y axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum ForceKind {
    /// A constant push along the axis (a second gravity, a thrust).
    Directional,
    /// Air moving along the axis at `speed` (m/s): it pulls a body's
    /// velocity towards the air's, so a body already flying with the wind
    /// feels nothing.
    Wind { speed: f32 },
    /// Away from the origin (a negative strength pulls in), the same at
    /// every distance; shape it with a falloff.
    Radial,
    /// Towards the origin, falling with the square of the distance;
    /// `softening` (m) keeps it finite at the centre.
    Newton { softening: f32 },
    /// Against the body's velocity; `angular` slows its spin the same way
    /// (per second).
    Drag { angular: f32 },
    /// Around the axis, counter-clockwise looking down it; `inward` (0 to
    /// 1) turns part of it towards the axis.
    Vortex { inward: f32 },
    /// A smooth random push that changes over space (`frequency`, waves
    /// per metre) and time (`speed`, m/s the pattern drifts along the
    /// axis), with `octaves` finer layers on top.
    Turbulence {
        frequency: f32,
        octaves: u32,
        seed: u64,
        speed: f32,
    },
    /// Towards the nearest point of `ForceDesc::surface` (inside it: out
    /// to it), the same at every distance beyond `softening` (m), fading
    /// to nothing at the surface; shape it with a falloff. Particles that
    /// should cover a shape gather on it.
    Surface { softening: f32 },
    /// Air moving as the air of a smoke domain moves where the element
    /// is: it pulls the element's velocity towards the air's, as Wind
    /// does, so sparks and ash ride a flame's plume and smoke pushes
    /// what it meets. Every solver steps before the smoke, so this is
    /// the smoke of the frame before; outside the domain's box the force
    /// does nothing, and inside it, where no smoke has been yet, the air
    /// is still. Particles, cloth points, material points and liquid
    /// read it where they are each substep; a body reads it once a frame,
    /// around it (PHYS-Q50, our own design).
    Flow { domain: SmokeId },
    /// Liquid moving as a liquid moves where the element is
    /// (liquid_field.rs): it pulls the element's velocity towards the
    /// liquid's, as Flow does with smoke, so bubbles, flotsam and foam
    /// ride the liquid. Outside the liquid it does nothing. Every solver
    /// but the liquid steps before it, so this is the liquid of the frame
    /// before. Particles, cloth points and material points read it each
    /// substep; bodies, which the liquid pushes itself, don't
    /// (PHYS-Q50, our own design, *provisional*).
    LiquidFlow { liquid: crate::flip::FlipId },
}

/// How a falloff's weight drops from 1 at its centre to 0 at its edge
/// (the same curves as Operandi's tool falloffs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FalloffCurve {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    Smooth,
}

impl FalloffCurve {
    /// The weight at `t`, 0 at the centre to 1 at the edge.
    pub fn weight(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let s = 1.0 - t;
        match self {
            FalloffCurve::Linear => s,
            FalloffCurve::EaseIn => 1.0 - t * t,
            FalloffCurve::EaseOut => s * s,
            FalloffCurve::Smooth => 1.0 - (3.0 * t * t - 2.0 * t * t * t),
        }
    }
}

/// Where a force reaches, in the force frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum FalloffRegion {
    /// Full at the origin, nothing from `radius` out.
    Sphere { radius: f32 },
    /// Full at the origin, nothing past the box's faces.
    Box { half_extents: Vec3 },
    /// Full on the Y axis, nothing from `radius` out or past
    /// `half_height` along it.
    Cylinder { radius: f32, half_height: f32 },
    /// Full at the origin's XZ plane, nothing from `length` along +Y;
    /// behind the plane it is full too.
    Linear { length: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForceFalloff {
    pub region: FalloffRegion,
    #[serde(default)]
    pub curve: FalloffCurve,
    /// Weak at the centre and full outside instead.
    #[serde(default)]
    pub invert: bool,
}

/// An animated force's frame and strength per whole frame from
/// `first_frame`, held at either end (like a kinematic track). Substeps
/// use the frame they end in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForceTrack {
    pub first_frame: i32,
    pub frames: Vec<Pose>,
    pub strengths: Vec<f32>,
}

/// One force (a force item).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForceDesc {
    pub id: ForceId,
    pub kind: ForceKind,
    /// Where it sits and which way its axis points.
    pub frame: Pose,
    /// Newtons; per kilogram (m/s²) when `per_mass`. Wind's strength is how
    /// fast it pulls (per second), drag's how hard it holds back (N·s/m, or
    /// per second when `per_mass`).
    pub strength: f32,
    /// The same push for light and heavy bodies (an acceleration) instead
    /// of the same force.
    #[serde(default)]
    pub per_mass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falloff: Option<ForceFalloff>,
    /// Only these bodies; every dynamic body when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bodies: Option<Vec<BodyId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<ForceTrack>,
    /// The mesh a Surface force pulls to, in the force frame's space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<ForceSurface>,
    /// Scale by Value: the force pushes each particle, cloth point or
    /// material point by this value of its, held to 0 to 1 (0 where it
    /// has none), and each liquid voxel by the mean over its particles
    /// (`flip_step_values.rs`), and each dynamic body by its value
    /// (body_rules.rs). It pushes no smoke (PHYS-Q42, *provisional*).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_value: Option<String>,
}

/// A triangle mesh for [`ForceKind::Surface`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForceSurface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// A goal: pulls one dynamic body (its origin, and its rotation) towards
/// a target pose like a damped spring, the same for light and heavy bodies. One pose per whole frame
/// from `first_frame`, held at either end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoalDesc {
    pub body: BodyId,
    pub first_frame: i32,
    pub poses: Vec<Pose>,
    /// 1/s²: how hard it pulls the position.
    pub stiffness: f32,
    /// 1/s: how much it calms the motion towards the goal.
    pub damping: f32,
    /// 1/s² and 1/s for the rotation; 0 leaves the rotation free.
    #[serde(default)]
    pub angular_stiffness: f32,
    #[serde(default)]
    pub angular_damping: f32,
}

/// A dynamic body as forces see it at the start of a substep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Probe {
    pub id: BodyId,
    /// World centre of mass, the body's origin and its rotation.
    pub com: Vec3,
    pub origin: Vec3,
    pub rotation: [f32; 4],
    pub linear: Vec3,
    pub angular: Vec3,
    pub mass: f32,
}

/// A body's velocity change for one substep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Push {
    pub linear: Vec3,
    pub angular: Vec3,
    /// An angular impulse, N·m·s, that the solver turns with the body's
    /// inertia (`HookPush::torque`); only step hooks give one.
    pub torque: Vec3,
}

impl Push {
    pub fn is_zero(&self) -> bool {
        self.linear == [0.0; 3] && self.angular == [0.0; 3] && self.torque == [0.0; 3]
    }
    /// The acceleration it stands for, for waking a sleeping body.
    pub fn strength(&self, h: f32) -> f32 {
        (length(self.linear)
            .max(length(self.angular))
            .max(length(self.torque)))
            / h
    }
}

/// A sleeping body wakes when forces would speed it up faster than this
/// (m/s² or rad/s²): enough that a wind wakes a resting pile, not so
/// little that rounding keeps everything awake.
pub(crate) const WAKE_ACCELERATION: f32 = 0.5;

/// The forces and goals of one simulation, ready to apply.
#[derive(Clone, Default)]
pub(crate) struct ForceField {
    forces: Vec<ForceDesc>,
    /// Per force, its surface built for point queries (Surface forces).
    surfaces: Vec<Option<std::sync::Arc<rapier3d::parry::shape::TriMesh>>>,
    /// The user's step hook (hooks.rs), when one is attached.
    hook: Option<std::sync::Arc<dyn StepHook>>,
    goals: Vec<GoalDesc>,
    /// Simulated time, for the forces that change with it (noise).
    clock: Clock,
    /// For bodies: the air each Flow force's smoke moves at where each
    /// body's centre of mass was at the end of the frame before, sorted
    /// ([`ForceField::set_body_air`]).
    body_air: Vec<((ForceId, BodyId), Vec3)>,
    /// For bodies: the values Scale by Value reads, per body id (sorted),
    /// as the stepper set them before the frame
    /// ([`ForceField::set_body_values`]).
    body_values: Vec<(BodyId, Vec<f32>)>,
}

/// What a Flow force moves things with: a smoke domain's air or a
/// liquid's flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowFrom {
    Smoke(SmokeId),
    Liquid(crate::flip::FlipId),
}

/// The air of smoke domain or the flow of liquid `.0` around a body
/// whose centre of mass is at `.1` and which reaches `.2` metres from
/// it, m/s; `None` outside the domain or the liquid (smoke_world.rs
/// `air_around`, liquid_field.rs).
pub(crate) type AirAt<'a> = dyn Fn(FlowFrom, Vec3, f32) -> Option<Vec3> + 'a;

/// Where a force reads the air of a Flow force.
#[derive(Clone, Copy)]
enum Air<'a> {
    /// Points read the smoke where they are.
    Points(&'a Fields<'a>),
    /// Bodies read what [`ForceField::set_body_air`] gave.
    Bodies,
}

impl ForceField {
    pub fn new(forces: &[ForceDesc], goals: &[GoalDesc], clock: &Clock) -> ForceField {
        let mut forces = forces.to_vec();
        forces.sort_by_key(|f| f.id);
        let mut goals = goals.to_vec();
        goals.sort_by_key(|g| g.body);
        let surfaces = forces.iter().map(surface_mesh).collect();
        ForceField {
            forces,
            surfaces,
            hook: None,
            goals,
            clock: clock.clone(),
            body_air: Vec::new(),
            body_values: Vec::new(),
        }
    }

    /// Keeps the dynamic bodies' values (`ids` in the order of `values`)
    /// that the forces scale by, for the next frame; a body left out reads
    /// each name's default.
    pub fn set_body_values(&mut self, ids: &[BodyId], values: &Values) {
        let names = self.value_names();
        if names.is_empty() {
            return;
        }
        let mut kept: Vec<(BodyId, Vec<f32>)> = (ids.iter().enumerate())
            .map(|(i, id)| (*id, names.iter().map(|n| values.value(n, i)).collect()))
            .collect();
        kept.sort_by_key(|(id, _)| *id);
        self.body_values = kept;
    }

    /// The body values in probe order, when a force scales by one.
    fn body_values_of(&self, probes: &[Probe]) -> Option<Values> {
        let names = self.value_names();
        if names.is_empty() {
            return None;
        }
        let channels = (names.iter().enumerate())
            .map(|(k, name)| crate::values::Channel {
                name: name.to_string(),
                data: (probes.iter())
                    .map(|p| {
                        let at = self.body_values.binary_search_by_key(&p.id, |(id, _)| *id);
                        at.map_or_else(|_| default_of(name), |i| self.body_values[i].1[k])
                    })
                    .collect(),
            })
            .collect();
        Some(Values { channels })
    }

    /// Each Flow force and the smoke domain or liquid it reads.
    pub(crate) fn flows(&self) -> impl Iterator<Item = (ForceId, FlowFrom)> + '_ {
        self.forces.iter().filter_map(|f| match f.kind {
            ForceKind::Flow { domain } => Some((f.id, FlowFrom::Smoke(domain))),
            ForceKind::LiquidFlow { liquid } => Some((f.id, FlowFrom::Liquid(liquid))),
            _ => None,
        })
    }

    /// Whether a force reads the smoke or a liquid (so its points stay
    /// off the graphics card, which reads neither).
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub fn reads_smoke(&self) -> bool {
        self.flows().next().is_some() || !self.liquid_flows().is_empty()
    }

    /// The liquids Liquid Flow forces read, each once.
    pub fn liquid_flows(&self) -> Vec<crate::flip::FlipId> {
        let mut ids = Vec::new();
        for f in &self.forces {
            if let ForceKind::LiquidFlow { liquid } = f.kind
                && !ids.contains(&liquid)
            {
                ids.push(liquid);
            }
        }
        ids
    }

    /// The air Flow forces push bodies with in the next frame: per force
    /// and body, what its smoke moves at at the body's centre of mass
    /// (none outside the domain).
    pub fn set_body_air(&mut self, mut air: Vec<((ForceId, BodyId), Vec3)>) {
        air.sort_by_key(|(key, _)| *key);
        self.body_air = air;
    }

    fn body_air_of(&self, force: ForceId, body: BodyId) -> Option<Vec3> {
        (self.body_air)
            .binary_search_by_key(&(force, body), |(key, _)| *key)
            .ok()
            .map(|i| self.body_air[i].1)
    }

    pub fn is_empty(&self) -> bool {
        self.forces.is_empty() && self.goals.is_empty() && self.hook.is_none()
    }

    /// Whether any force pushes the body (or particle system, or
    /// whitewater) `id`.
    pub fn reaches(&self, id: BodyId) -> bool {
        self.forces
            .iter()
            .any(|f| f.bodies.as_ref().is_none_or(|b| b.contains(&id)))
    }

    pub fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn StepHook>>) {
        self.hook = hook;
    }

    /// The velocity change of every probe for the substep of `h` seconds
    /// that ends `t` (0 to 1) through the step to `frame`.
    pub fn pushes(&self, probes: &[Probe], frame: i32, t: f32, h: f32) -> Vec<Push> {
        let values = self.body_values_of(probes);
        let air = (values.as_ref(), Air::Bodies);
        let mut pushes = self.force_pushes(probes, air, frame, t, (h, true, false));
        if let Some(hook) = &self.hook {
            add_hook_pushes(hook.as_ref(), probes, &mut pushes, frame, t, h);
        }
        pushes
    }

    /// The forces' velocity change on particles (stage 4): no goals and no
    /// hook. Every probe carries its system's id, which a force's body
    /// list may name; `values` are the points' own, in probe order, and
    /// `air` holds the smoke Flow forces read.
    pub fn pushes_on_points(
        &self,
        probes: &[Probe],
        (values, air): (Option<&Values>, &Fields),
        frame: i32,
        t: f32,
        h: f32,
    ) -> Vec<Push> {
        self.force_pushes(
            probes,
            (values, Air::Points(air)),
            frame,
            t,
            (h, false, false),
        )
    }

    /// The same for a sheet's points; with `aero` (its triangles feel the
    /// air) the Wind forces don't pull them: they move the air instead
    /// ([`Self::wind_air`]), which the sheet's drag reads.
    pub fn pushes_on_sheet(
        &self,
        probes: &[Probe],
        (values, air): (Option<&Values>, &Fields),
        frame: i32,
        t: f32,
        (h, aero): (f32, bool),
    ) -> Vec<Push> {
        self.force_pushes(
            probes,
            (values, Air::Points(air)),
            frame,
            t,
            (h, false, aero),
        )
    }

    /// The air's velocity that the Wind forces blow at each point (zero
    /// where none reaches), for surfaces whose drag reads it.
    pub(crate) fn wind_air(&self, id: BodyId, points: &[Vec3], frame: i32) -> Vec<Vec3> {
        let winds: Vec<(&ForceDesc, Pose)> = (self.forces.iter())
            .filter(|f| blows_air(f) && f.bodies.as_ref().is_none_or(|b| b.contains(&id)))
            .map(|f| (f, at_frame(f, frame)))
            .filter(|(_, (_, strength))| *strength > 0.0)
            .map(|(f, (pose, _))| (f, pose))
            .collect();
        points
            .iter()
            .map(|&p| {
                let mut air = [0.0; 3];
                for (f, pose) in &winds {
                    let ForceKind::Wind { speed } = f.kind else {
                        continue;
                    };
                    let weight = f
                        .falloff
                        .map_or(1.0, |fo| falloff_weight(fo, to_local(*pose, p)));
                    let axis = rotate(pose.rotation, [0.0, 1.0, 0.0]);
                    add(&mut air, scale_v(axis, speed * weight.max(0.0)));
                }
                air
            })
            .collect()
    }

    /// Whether a force scales by a value (so its points stay off the
    /// graphics card, which doesn't read values).
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub fn by_value(&self) -> bool {
        self.forces.iter().any(|f| f.by_value.is_some())
    }

    /// The names the forces scale by, each once, in the forces' order.
    pub(crate) fn value_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for name in self.forces.iter().filter_map(|f| f.by_value.as_deref()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    fn force_pushes(
        &self,
        probes: &[Probe],
        (values, air): (Option<&Values>, Air),
        frame: i32,
        t: f32,
        (h, goals, by_air): (f32, bool, bool),
    ) -> Vec<Push> {
        let time = self.clock.elapsed(frame, t);
        let forces: Vec<(&ForceDesc, Pose, f32, Option<&TriMesh>)> = (self.forces.iter())
            .zip(&self.surfaces)
            .map(|(f, mesh)| {
                let (pose, strength) = at_frame(f, frame);
                (f, pose, strength, mesh.as_deref())
            })
            .collect();
        probes
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut push = Push::default();
                for (desc, pose, strength, mesh) in &forces {
                    if desc.bodies.as_ref().is_some_and(|b| !b.contains(&p.id)) {
                        continue;
                    }
                    if by_air && blows_air(desc) {
                        continue;
                    }
                    let share = match &desc.by_value {
                        None => 1.0,
                        Some(name) => values.map_or(0.0, |v| share_of(v.value(name, i))),
                    };
                    if share == 0.0 {
                        continue;
                    }
                    let flow = match (desc.kind, air) {
                        (ForceKind::Flow { domain }, Air::Points(fields)) => {
                            fields.flow(domain, p.com)
                        }
                        (ForceKind::Flow { .. } | ForceKind::LiquidFlow { .. }, Air::Bodies) => {
                            self.body_air_of(desc.id, p.id)
                        }
                        (ForceKind::LiquidFlow { liquid }, Air::Points(fields)) => {
                            fields.liquid_flow(liquid, p.com)
                        }
                        _ => None,
                    };
                    let reach = Reach {
                        pose: *pose,
                        mesh: *mesh,
                        flow,
                        h,
                    };
                    let (lin, ang) = force_on(desc, reach, *strength * share, p, time);
                    let scale = if desc.per_mass { h } else { h / p.mass };
                    add(&mut push.linear, scale_v(lin, scale));
                    // Angular drag is a rate, never a torque.
                    add(&mut push.angular, scale_v(ang, h));
                }
                if goals && let Some(goal) = self.goal_of(p.id) {
                    let g = goal_push(goal, frame, t, p, h);
                    add(&mut push.linear, g.linear);
                    add(&mut push.angular, g.angular);
                }
                push
            })
            .collect()
    }

    fn goal_of(&self, id: BodyId) -> Option<&GoalDesc> {
        self.goals
            .binary_search_by_key(&id, |g| g.body)
            .ok()
            .map(|i| &self.goals[i])
    }
}

/// Whether `f` is a wind that a sheet with air drag meets as moving air
/// ([`ForceField::wind_air`]) rather than as a pull on its points. A wind
/// scaled by a value keeps pulling: the air has no per-point share.
fn blows_air(f: &ForceDesc) -> bool {
    matches!(f.kind, ForceKind::Wind { .. }) && f.by_value.is_none()
}

/// Words a force takes on the graphics card (`cloth_gpu.wgsl`).
#[cfg(feature = "gpu")]
pub(crate) const FORCE_WORDS: usize = 20;

#[cfg(feature = "gpu")]
impl ForceField {
    /// The forces that reach `id` in the step to `frame`, as the card's
    /// words ([`FORCE_WORDS`] each, `force_push` in `cloth_gpu.wgsl`);
    /// `None` when one can't go there (a Surface force, or a step hook).
    pub(crate) fn card_words(&self, id: BodyId, frame: i32) -> Option<Vec<u32>> {
        if self.hook.is_some() || !self.goals.is_empty() {
            return None;
        }
        let f = f32::to_bits;
        let mut words = Vec::new();
        for desc in &self.forces {
            if desc.by_value.is_some() {
                // The card has no simulation values.
                return None;
            }
            if desc.bodies.as_ref().is_some_and(|b| !b.contains(&id)) {
                continue;
            }
            let (pose, strength) = at_frame(desc, frame);
            let mut params = [0u32; 5];
            let kind = match desc.kind {
                ForceKind::Directional => 0,
                ForceKind::Wind { speed } => {
                    params[0] = f(speed);
                    1
                }
                ForceKind::Radial => 2,
                ForceKind::Newton { softening } => {
                    params[0] = f(softening);
                    3
                }
                ForceKind::Drag { .. } => 4,
                ForceKind::Vortex { inward } => {
                    params[0] = f(inward);
                    5
                }
                ForceKind::Turbulence {
                    frequency,
                    octaves,
                    seed,
                    speed,
                } => {
                    params = [
                        f(frequency),
                        octaves,
                        seed as u32,
                        (seed >> 32) as u32,
                        f(speed),
                    ];
                    6
                }
                // The card has no surface meshes or smoke air.
                ForceKind::Surface { .. }
                | ForceKind::Flow { .. }
                | ForceKind::LiquidFlow { .. } => return None,
            };
            let (region, curve, shape) = match desc.falloff {
                None => (0, 0, [0.0; 3]),
                Some(fo) => {
                    let curve = fo.curve as u32 | u32::from(fo.invert) << 8;
                    match fo.region {
                        FalloffRegion::Sphere { radius } => (1, curve, [radius, 0.0, 0.0]),
                        FalloffRegion::Box { half_extents } => (2, curve, half_extents),
                        FalloffRegion::Cylinder {
                            radius,
                            half_height,
                        } => (3, curve, [radius, half_height, 0.0]),
                        FalloffRegion::Linear { length } => (4, curve, [length, 0.0, 0.0]),
                    }
                }
            };
            let [px, py, pz] = pose.position;
            let [qx, qy, qz, qw] = pose.rotation;
            words.extend([kind, u32::from(desc.per_mass), region, curve]);
            words.extend([f(px), f(py), f(pz), f(strength), f(qx), f(qy), f(qz), f(qw)]);
            words.extend(params);
            words.extend(shape.map(f));
        }
        Some(words)
    }

    /// Simulated seconds at `t` through the step to `frame` (the noise's
    /// time).
    pub(crate) fn elapsed(&self, frame: i32, t: f32) -> f32 {
        self.clock.elapsed(frame, t)
    }
}

/// A value as a force's share: 0 to 1, 0 when it isn't a number.
pub(crate) fn share_of(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Adds what the hook asks for to `pushes` (one per probe, same order).
fn add_hook_pushes(
    hook: &dyn StepHook,
    probes: &[Probe],
    pushes: &mut [Push],
    frame: i32,
    t: f32,
    h: f32,
) {
    let bodies: Vec<HookBody> = probes
        .iter()
        .map(|p| HookBody {
            id: p.id,
            center: p.com,
            rotation: p.rotation,
            linear: p.linear,
            angular: p.angular,
            mass: p.mass,
        })
        .collect();
    let step = HookStep {
        frame,
        t,
        h,
        bodies: &bodies,
    };
    for push in hook.pushes(&step) {
        let finite = push
            .linear
            .iter()
            .chain(&push.angular)
            .chain(&push.torque)
            .all(|v| v.is_finite());
        let Ok(i) = probes.binary_search_by_key(&push.body, |p| p.id) else {
            continue;
        };
        if finite {
            add(&mut pushes[i].linear, push.linear);
            add(&mut pushes[i].angular, push.angular);
            add(&mut pushes[i].torque, push.torque);
        }
    }
}

fn at_frame(f: &ForceDesc, frame: i32) -> (Pose, f32) {
    let Some(track) = &f.track else {
        return (f.frame, f.strength);
    };
    let pick = |n: usize| -> Option<usize> {
        let last = n.checked_sub(1)?;
        let i = i64::from(frame) - i64::from(track.first_frame);
        Some(i.clamp(0, last as i64) as usize)
    };
    let pose = pick(track.frames.len()).map_or(f.frame, |i| track.frames[i]);
    let strength = pick(track.strengths.len()).map_or(f.strength, |i| track.strengths[i]);
    (pose, strength)
}

/// A Surface force's mesh, ready for point queries; `None` for other
/// kinds or a mesh with no triangle.
fn surface_mesh(f: &ForceDesc) -> Option<std::sync::Arc<TriMesh>> {
    let (ForceKind::Surface { .. }, Some(s)) = (f.kind, &f.surface) else {
        return None;
    };
    let points = s
        .points
        .iter()
        .map(|p| rapier3d::math::Vector::from(*p))
        .collect();
    TriMesh::new(points, s.triangles.clone())
        .ok()
        .map(std::sync::Arc::new)
}

/// Towards the nearest point of `mesh` from `local` (the force frame's
/// space), at full strength beyond `softening`, fading to 0 at the
/// surface; in the force frame's space.
fn surface_pull(mesh: &TriMesh, local: Vec3, softening: f32) -> Vec3 {
    use rapier3d::parry::query::PointQuery;
    let at = rapier3d::math::Vector::from(local);
    let near = mesh.project_local_point(at, false);
    let to = sub(near.point.into(), local);
    let d = length(to);
    if d <= f32::EPSILON {
        return [0.0; 3];
    }
    let fade = if softening > 0.0 {
        (d / softening).min(1.0)
    } else {
        1.0
    };
    scale_v(to, fade / d)
}

/// What a force needs besides its settings to push one probe: its frame
/// now, a Surface force's mesh, the air a Flow force reads there (`None`
/// outside its domain) and the substep's length.
struct Reach<'a> {
    pose: Pose,
    mesh: Option<&'a TriMesh>,
    flow: Option<Vec3>,
    h: f32,
}

/// Force (before the mass) and angular rate change for one body.
fn force_on(f: &ForceDesc, reach: Reach, strength: f32, p: &Probe, time: f32) -> (Vec3, Vec3) {
    let Reach {
        pose,
        mesh,
        flow,
        h,
    } = reach;
    let local = to_local(pose, p.com);
    let weight = f.falloff.map_or(1.0, |fo| falloff_weight(fo, local));
    if weight <= 0.0 || strength == 0.0 {
        return ([0.0; 3], [0.0; 3]);
    }
    let s = strength * weight;
    let axis = rotate(pose.rotation, [0.0, 1.0, 0.0]);
    let offset = sub(p.com, pose.position);
    let none = [0.0; 3];
    match f.kind {
        ForceKind::Directional => (scale_v(axis, s), none),
        ForceKind::Wind { speed } => {
            // A pull towards the air's velocity: per mass it is a rate.
            let relative = sub(scale_v(axis, speed), p.linear);
            let rate = if f.per_mass { s } else { s * p.mass };
            (scale_v(relative, rate), none)
        }
        ForceKind::Radial => (scale_v(normalized(offset), s), none),
        ForceKind::Newton { softening } => {
            let r2 = dot(offset, offset) + softening * softening;
            if r2 <= 0.0 {
                return (none, none);
            }
            (scale_v(normalized(offset), -s / r2), none)
        }
        ForceKind::Drag { angular } => {
            (scale_v(p.linear, -s), scale_v(p.angular, -angular * weight))
        }
        ForceKind::Vortex { inward } => {
            let radial = sub(offset, scale_v(axis, dot(offset, axis)));
            let around = normalized(cross(axis, radial));
            let inward = inward.clamp(0.0, 1.0);
            let dir = add_v(
                scale_v(around, 1.0 - inward),
                scale_v(normalized(radial), -inward),
            );
            (scale_v(dir, s), none)
        }
        ForceKind::Turbulence {
            frequency,
            octaves,
            seed,
            speed,
        } => {
            let drift = scale_v(axis, speed * time);
            let at = scale_v(sub(p.com, drift), frequency);
            let n = [
                fbm(at, octaves, seed),
                fbm(at, octaves, seed.wrapping_add(1)),
                fbm(at, octaves, seed.wrapping_add(2)),
            ];
            (scale_v(n, s), none)
        }
        ForceKind::Surface { softening } => match mesh {
            Some(mesh) => {
                let pull = surface_pull(mesh, local, softening);
                (scale_v(rotate(pose.rotation, pull), s), none)
            }
            None => (none, none),
        },
        ForceKind::Flow { .. } | ForceKind::LiquidFlow { .. } => match flow {
            // Wind's pull, towards the smoke's air instead of a speed,
            // taken exactly over the substep: however strong, it brings
            // the element up to the air's speed and never past it.
            Some(air) => {
                let rate = if s * h > 0.0 {
                    -(-s * h).exp_m1() / h
                } else {
                    0.0
                };
                let rate = if f.per_mass { rate } else { rate * p.mass };
                (scale_v(sub(air, p.linear), rate), none)
            }
            None => (none, none),
        },
    }
}

/// The weight 0 to 1 of a point in the force frame.
fn falloff_weight(f: ForceFalloff, p: Vec3) -> f32 {
    let t = match f.region {
        FalloffRegion::Sphere { radius } => length(p) / radius.max(f32::MIN_POSITIVE),
        FalloffRegion::Box { half_extents: h } => (0..3)
            .map(|i| p[i].abs() / h[i].max(f32::MIN_POSITIVE))
            .fold(0.0, f32::max),
        FalloffRegion::Cylinder {
            radius,
            half_height,
        } => (p[0].hypot(p[2]) / radius.max(f32::MIN_POSITIVE))
            .max(p[1].abs() / half_height.max(f32::MIN_POSITIVE)),
        FalloffRegion::Linear { length } => p[1].max(0.0) / length.max(f32::MIN_POSITIVE),
    };
    let w = if t >= 1.0 { 0.0 } else { f.curve.weight(t) };
    if f.invert { 1.0 - w } else { w }
}

/// The velocity change that pulls a body towards its goal for one substep
/// (implicit in the stiffness, so a stiff goal can't overshoot and blow
/// up).
fn goal_push(goal: &GoalDesc, frame: i32, t: f32, p: &Probe, h: f32) -> Push {
    let Some(target) = goal_pose(goal, frame, t) else {
        return Push::default();
    };
    let (k, c) = (goal.stiffness.max(0.0), goal.damping.max(0.0));
    let gain = h / (1.0 + h * c + h * h * k);
    // The goal places the body's origin, as a pose places an item.
    let error = sub(target.position, p.origin);
    let linear = scale_v(sub(scale_v(error, k), scale_v(p.linear, c)), gain);
    let (ka, ca) = (
        goal.angular_stiffness.max(0.0),
        goal.angular_damping.max(0.0),
    );
    let angular = if ka > 0.0 || ca > 0.0 {
        let turn = rotation_error(p.rotation, target.rotation);
        let gain = h / (1.0 + h * ca + h * h * ka);
        scale_v(sub(scale_v(turn, ka), scale_v(p.angular, ca)), gain)
    } else {
        [0.0; 3]
    };
    Push {
        linear,
        angular,
        torque: [0.0; 3],
    }
}

/// The goal pose part way (`t`) through the step to `frame`: positions
/// interpolate, the rotation is the frame's.
fn goal_pose(goal: &GoalDesc, frame: i32, t: f32) -> Option<Pose> {
    let last = goal.poses.len().checked_sub(1)? as i64;
    let at = |f: i32| {
        let i = (i64::from(f) - i64::from(goal.first_frame)).clamp(0, last) as usize;
        goal.poses[i]
    };
    let (from, to) = (at(frame - 1), at(frame));
    let position = add_v(from.position, scale_v(sub(to.position, from.position), t));
    Some(Pose {
        position,
        rotation: to.rotation,
    })
}

/// The rotation vector (axis times angle, world) that turns `from` into
/// `to` the short way.
fn rotation_error(from: [f32; 4], to: [f32; 4]) -> Vec3 {
    // to * conjugate(from)
    let [ax, ay, az, aw] = to;
    let [bx, by, bz, bw] = [-from[0], -from[1], -from[2], from[3]];
    let mut q = [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ];
    if q[3] < 0.0 {
        q = q.map(|v| -v);
    }
    let v = [q[0], q[1], q[2]];
    let s = length(v);
    if s < 1.0e-9 {
        return scale_v(v, 2.0);
    }
    let angle = 2.0 * s.atan2(q[3]);
    scale_v(v, angle / s)
}

/// Checks one force or goal; `known` says whether a body exists.
pub(crate) fn validate_force(f: &ForceDesc, known: impl Fn(BodyId) -> bool) -> Result<()> {
    let id = f.id.0;
    let bad = |what: &str| Err(PhysicsError::InvalidSetup(format!("force {id}: {what}")));
    if !f.strength.is_finite() {
        return bad("the strength is not a number");
    }
    let numbers_ok = match f.kind {
        ForceKind::Directional | ForceKind::Radial => true,
        ForceKind::Wind { speed } => speed.is_finite(),
        ForceKind::Newton { softening } => softening.is_finite() && softening >= 0.0,
        ForceKind::Drag { angular } => angular.is_finite() && angular >= 0.0,
        ForceKind::Vortex { inward } => inward.is_finite(),
        ForceKind::Turbulence {
            frequency, speed, ..
        } => frequency.is_finite() && frequency > 0.0 && speed.is_finite(),
        ForceKind::Surface { softening } => {
            softening.is_finite()
                && softening >= 0.0
                && f.surface.as_ref().is_some_and(|s| {
                    let n = s.points.len();
                    !s.triangles.is_empty()
                        && s.points.iter().flatten().all(|v| v.is_finite())
                        && s.triangles.iter().flatten().all(|&i| (i as usize) < n)
                })
        }
        // Its domain or liquid is checked with the setup's.
        ForceKind::Flow { .. } | ForceKind::LiquidFlow { .. } => true,
    };
    if !numbers_ok {
        return bad("a setting is negative or not a number");
    }
    if let Some(fo) = f.falloff {
        let sizes: Vec<f32> = match fo.region {
            FalloffRegion::Sphere { radius } => vec![radius],
            FalloffRegion::Box { half_extents } => half_extents.to_vec(),
            FalloffRegion::Cylinder {
                radius,
                half_height,
            } => vec![radius, half_height],
            FalloffRegion::Linear { length } => vec![length],
        };
        if !sizes.iter().all(|s| s.is_finite() && *s > 0.0) {
            return bad("the falloff needs a size above zero");
        }
    }
    if let Some(bodies) = &f.bodies
        && let Some(missing) = bodies.iter().find(|b| !known(**b))
    {
        return bad(&format!("it names missing body {}", missing.0));
    }
    if let Some(track) = &f.track
        && !track.strengths.iter().all(|s| s.is_finite())
    {
        return bad("an animated strength is not a number");
    }
    Ok(())
}

pub(crate) fn validate_goal(g: &GoalDesc, dynamic: impl Fn(BodyId) -> bool) -> Result<()> {
    let id = g.body.0;
    let bad = |what: &str| {
        Err(PhysicsError::InvalidSetup(format!(
            "goal of body {id}: {what}"
        )))
    };
    if !dynamic(g.body) {
        return bad("the body is missing or not dynamic");
    }
    if g.poses.is_empty() {
        return bad("it has no poses");
    }
    let gains = [
        g.stiffness,
        g.damping,
        g.angular_stiffness,
        g.angular_damping,
    ];
    if !gains.iter().all(|v| v.is_finite() && *v >= 0.0) {
        return bad("stiffness and damping must be zero or more");
    }
    Ok(())
}

// --- noise: value noise on an integer hash, the same on every machine ---

fn fbm(p: Vec3, octaves: u32, seed: u64) -> f32 {
    let (mut total, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves.clamp(1, 8) {
        total += amp * value_noise(scale_v(p, freq), seed.wrapping_add(u64::from(o) * 977));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    total / norm
}

/// Smooth noise in -1 to 1, trilinear between hashed grid corners.
fn value_noise(p: Vec3, seed: u64) -> f32 {
    let cell = p.map(f32::floor);
    let f = [p[0] - cell[0], p[1] - cell[1], p[2] - cell[2]];
    let [u, v, w] = f.map(|t| t * t * (3.0 - 2.0 * t));
    let [x, y, z] = cell.map(|c| c as i32);
    let h = |dx: i32, dy: i32, dz: i32| corner(x + dx, y + dy, z + dz, seed);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(h(0, 0, 0), h(1, 0, 0), u);
    let c10 = lerp(h(0, 1, 0), h(1, 1, 0), u);
    let c01 = lerp(h(0, 0, 1), h(1, 0, 1), u);
    let c11 = lerp(h(0, 1, 1), h(1, 1, 1), u);
    lerp(lerp(c00, c10, v), lerp(c01, c11, v), w)
}

fn corner(x: i32, y: i32, z: i32, seed: u64) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add((z as u32).wrapping_mul(0xcb1a_b31f))
        .wrapping_add(seed as u32)
        .wrapping_add((seed >> 32) as u32);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297a_2d39);
    n ^= n >> 15;
    (n >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
}

// --- small vector maths on arrays ---

fn to_local(pose: Pose, p: Vec3) -> Vec3 {
    let [x, y, z, w] = pose.rotation;
    rotate([-x, -y, -z, w], sub(p, pose.position))
}

pub(crate) fn rotate(q: [f32; 4], v: Vec3) -> Vec3 {
    let u = [q[0], q[1], q[2]];
    let t = scale_v(cross(u, v), 2.0);
    add_v(add_v(v, scale_v(t, q[3])), cross(u, t))
}

fn add(a: &mut Vec3, b: Vec3) {
    *a = add_v(*a, b);
}
fn add_v(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale_v(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
fn normalized(a: Vec3) -> Vec3 {
    let l = length(a);
    if l > 1.0e-9 {
        scale_v(a, 1.0 / l)
    } else {
        [0.0; 3]
    }
}
