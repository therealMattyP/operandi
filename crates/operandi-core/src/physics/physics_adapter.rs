//! The scene adapter (physics handoff spec, "Architecture"): turns the
//! scene into the plain-data `SimSetup` one Dynamics Solver simulates, and
//! the solver's poses back into world matrices.
//!
//! Physics has no scale. Each body's world scale is baked into its
//! collider here and put back on the way out (`BodyScales`). Units are
//! the scene's: metres, kilograms, seconds, radians.
use std::collections::BTreeMap;

use glam::{DMat4, DQuat, DVec3};
use operandi_physics as op;

use crate::physics_constraints::{ConstraintType, PhysicsConstraint};
use crate::physics_items::{
    BodyRole, ColliderChoice, DynamicsSolver, MassMode, PhysicsBody, solver_range,
};
use crate::scene::Item;
use crate::{Result, Scene};

/// Thinner than this a box collider is made this thick, metres: a flat
/// plane still has volume to collide with.
const MIN_HALF_EXTENT: f64 = 5.0e-4;
/// Smaller than this an item's scale on some axis counts as zero.
const MIN_SCALE: f64 = 1.0e-9;

/// Each body's world scale at the start frame, by item id: the solver's
/// poses leave it out, `world_from_pose` puts it back.
pub type BodyScales = BTreeMap<u64, DVec3>;

/// What one solver simulates, built from the scene.
#[derive(Clone, Debug)]
pub struct SolverSetup {
    pub setup: op::SimSetup,
    pub scales: BodyScales,
    /// Bodies and constraints left out, with the reason (shown on the
    /// solver's panel).
    pub problems: Vec<String>,
    /// Constraint items that ride on their body A: (item, body A, the
    /// item's world matrix in body A's unscaled start frame).
    pub followers: Vec<(u64, u64, DMat4)>,
    /// The bodies an Instancer's copies became (stage 5), by Instancer
    /// item: a force whose body list names the Instancer pushes them all.
    pub replicas: BTreeMap<u64, Vec<u64>>,
    /// The Mesh Stacks of the bodies with Reshape Each Frame on (stage 6):
    /// the simulation runs them after every frame.
    pub reshapes: crate::physics::physics_reshape::StackHook,
}

/// The setup of Dynamics Solver `solver_id`; `None` when it is off or not
/// a solver.
pub fn build_setup(scene: &Scene, solver_id: u64) -> Result<Option<SolverSetup>> {
    let Some(solver) = scene.item(solver_id).and_then(Item::dynamics_solver) else {
        return Ok(None);
    };
    if !solver.enabled {
        return Ok(None);
    }
    // The setup is read at the start frame, without shown simulation.
    let mut plain;
    let scene = if scene.physics_poses.is_empty() {
        scene
    } else {
        plain = scene.clone();
        plain.physics_poses = Default::default();
        &plain
    };
    let range = solver_settings(scene, solver)?;
    let rate = scene.time.rate;
    let start = crate::animation::evaluate_at(scene, rate.tick_of(range.frame_start.into()));
    // Keyed solver channels (physics_channels.rs) take their value at the
    // start frame, like every other part of the setup.
    let settings = match start.item(solver_id).and_then(Item::dynamics_solver) {
        Some(keyed) if !keyed.enabled => return Ok(None),
        Some(keyed) => solver_settings(&start, keyed)?,
        None => range,
    };
    let mut settings = settings;
    add_time_scale_track(scene, solver_id, &mut settings);
    let mut out = SolverSetup {
        setup: op::SimSetup {
            settings,
            bodies: Vec::new(),
            colliders: Vec::new(),
            kinematic_tracks: Vec::new(),
            constraint_tracks: Vec::new(),
            constraints: Vec::new(),
            flips: Vec::new(),
            forces: Vec::new(),
            goals: Vec::new(),
            hook_key: None,
            shape_hook_key: None,
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            rules: Vec::new(),
        },
        scales: BodyScales::new(),
        problems: Vec::new(),
        followers: Vec::new(),
        replicas: BTreeMap::new(),
        reshapes: Default::default(),
    };
    let mut kinematic = Vec::new();
    for item in &start.items {
        let Some(body) = item.physics_body() else {
            continue;
        };
        if start.solver_of(item) != Some(solver_id) {
            continue;
        }
        if item.replicator.is_some() {
            // An Instancer: each of its copies is a body (stage 5).
            if let Err(e) =
                crate::physics_replica_adapter::add_replicas(&start, item, body, &mut out)
            {
                out.problems.push(format!("{}: {e}", item.name));
            }
            continue;
        }
        match add_body(&start, item, body, &mut out) {
            Ok(()) if body.role == BodyRole::Kinematic => kinematic.push(item.id),
            Ok(()) => {}
            Err(e) => out.problems.push(format!("{}: {e}", item.name)),
        }
    }
    let patterns = crate::physics_replica_links::patterns(&start);
    for item in &start.items {
        let Some(c) = item.physics_constraint() else {
            continue;
        };
        if patterns.contains(&item.id) {
            continue;
        }
        if let Err(e) = add_constraint(&start, item, c, &mut out) {
            out.problems.push(format!("{}: {e}", item.name));
        }
    }
    drop_lost_leads(&start, &mut out);
    crate::physics_cloth_adapter::add_cloths(&start, scene, solver_id, &mut out)?;
    crate::physics_continua_adapter::add_continua(&start, solver_id, &mut out)?;
    // After the liquids, before the particles: emitters may emit from it.
    crate::physics::physics_whitewater_adapter::add_whitewaters(&start, &mut out);
    // After the cloths, Material Bodies and whitewater: emitters may emit
    // from them.
    crate::physics_particle_adapter::add_particles(&start, scene, solver_id, &mut out)?;
    crate::physics_continua_adapter::add_takes(&start, solver_id, &mut out);
    crate::physics::physics_world_adapter::add_worlds(&start, scene, solver_id, &mut out);
    crate::physics_smoke_adapter::add_smokes(&start, scene, solver_id, &mut out)?;
    crate::physics_force_adapter::add_forces_and_goals(&start, scene, &mut out)?;
    crate::physics::physics_water_adapter::add_floats(&start, &mut out);
    if let Some(keyed) = start.item(solver_id).and_then(Item::dynamics_solver) {
        crate::physics::physics_rules_adapter::add_rules(scene, solver_id, &keyed.rules, &mut out)?;
    }
    let constraints =
        crate::physics::physics_constraint_tracks::TrackBuilder::new(&start, &out.setup);
    let (kinematic_tracks, constraint_tracks) =
        animated_tracks(scene, &out.setup.settings, &kinematic, constraints, &start)?;
    out.setup.kinematic_tracks = kinematic_tracks;
    out.setup.constraint_tracks = constraint_tracks;
    if !out.reshapes.is_empty() {
        out.setup.shape_hook_key = Some(out.reshapes.key());
    }
    Ok(Some(out))
}

/// Adds the constraint on `item` when its body A belongs to this setup.
/// A constraint whose bodies are elsewhere is left to their solver.
/// A constraint that follows one this solver doesn't have (or one that
/// can't be followed) follows nothing, and says so.
fn drop_lost_leads(scene: &Scene, out: &mut SolverSetup) {
    let constraints = out.setup.constraints.clone();
    for c in &mut out.setup.constraints {
        let Some(f) = c.follows else {
            continue;
        };
        let mut alone = constraints.clone();
        alone.retain(|o| o.id == c.id || o.id == f.lead);
        for o in &mut alone {
            if o.id == f.lead {
                o.follows = None;
            }
        }
        if op::validate_follows(&alone).is_err() {
            c.follows = None;
            let name = |id: u64| {
                scene
                    .item(id)
                    .map_or_else(|| id.to_string(), |i| i.name.clone())
            };
            out.problems.push(format!(
                "{}: can't follow {} (it isn't a hinge, slider or free custom constraint of this solver)",
                name(c.id.0),
                name(f.lead.0)
            ));
        }
    }
    // What is left can still go round in a circle.
    if let Err(e) = op::validate_follows(&out.setup.constraints) {
        for c in &mut out.setup.constraints {
            c.follows = None;
        }
        out.problems
            .push(format!("Constraints that follow each other: {e}"));
    }
}

fn add_constraint(
    scene: &Scene,
    item: &Item,
    c: &PhysicsConstraint,
    out: &mut SolverSetup,
) -> Result<()> {
    let in_setup = |id: u64| out.scales.contains_key(&id);
    let Some(a) = c.body_a else {
        return Err("pick its Body A".into());
    };
    if !in_setup(a) {
        // Not a body of this solver (or left out with its own problem).
        return Ok(());
    }
    if c.body_b == Some(a) {
        return Err("Body A and Body B are the same item".into());
    }
    if let Some(b) = c.body_b
        && !in_setup(b)
    {
        return Err("its Body B isn't a body of this solver".into());
    }
    if c.kind.has_free_axis() && c.limited && c.lower > c.upper {
        return Err("its lower limit is above its upper limit".into());
    }
    if c.kind == ConstraintType::Custom
        && let Some(k) = crate::physics_constraint_axes::flipped_limits(&c.axes)
    {
        let axis = crate::physics_constraint_axes::AXIS_LABELS[k];
        return Err(format!("its {axis} lower limit is above its upper limit"));
    }
    let world = scene.world_matrix(item.id)?;
    let (_, rotation, position) = world.to_scale_rotation_translation();
    let rotation = if rotation.is_finite() && rotation.length() > 0.5 {
        rotation.normalize()
    } else {
        DQuat::IDENTITY
    };
    let kind = solver_kind(c, position);
    out.setup.constraints.push(op::ConstraintDesc {
        id: op::ConstraintId(item.id),
        body_a: op::BodyId(a),
        body_b: c.body_b.map(op::BodyId),
        frame: pose(position, rotation),
        kind,
        break_force: c.break_force.map(|v| v as f32),
        break_torque: c.break_torque.map(|v| v as f32),
        collide_connected: c.collide,
        follows: c.follow.map(|lead| op::Follow {
            lead: op::ConstraintId(lead),
            ratio: c.follow_ratio as f32,
        }),
    });
    let (_, a_rotation, a_position) = world_parts(scene, a)?;
    let a_start = DMat4::from_rotation_translation(a_rotation, a_position);
    out.followers.push((item.id, a, a_start.inverse() * world));
    Ok(())
}

/// The solver kind of `c`, whose frame is at `position` (a spring's
/// rest length, when it has none of its own, is how far it reaches).
pub(crate) fn solver_kind(c: &PhysicsConstraint, position: DVec3) -> op::ConstraintKind {
    let limits = |c: &PhysicsConstraint| c.limited.then_some([c.lower as f32, c.upper as f32]);
    let motor = |c: &PhysicsConstraint| {
        c.motor.then_some(op::Motor {
            velocity: c.motor_speed as f32,
            max_force: c.motor_force as f32,
        })
    };
    match c.kind {
        ConstraintType::Fixed => op::ConstraintKind::Fixed,
        ConstraintType::Bond => op::ConstraintKind::Bond,
        ConstraintType::Custom => op::ConstraintKind::Custom {
            axes: crate::physics_constraint_axes::solver_axes(&c.axes),
        },
        ConstraintType::Ball => op::ConstraintKind::Ball,
        ConstraintType::Hinge => op::ConstraintKind::Hinge {
            limits: limits(c),
            motor: motor(c),
        },
        ConstraintType::Slider => op::ConstraintKind::Slider {
            limits: limits(c),
            motor: motor(c),
        },
        ConstraintType::Spring => op::ConstraintKind::Spring {
            anchor_b: c.spring_end.as_vec3().to_array(),
            rest_length: c
                .rest_length
                .unwrap_or_else(|| position.distance(c.spring_end)) as f32,
            stiffness: c.stiffness as f32,
            damping: c.damping as f32,
        },
    }
}

fn solver_settings(scene: &Scene, solver: &DynamicsSolver) -> Result<op::SolverSettings> {
    let (start, end) = solver_range(scene, solver);
    let frame = |f: i64| i32::try_from(f).map_err(|_| "The solver's frame range is too large");
    let rate = scene.time.rate;
    let (Ok(num), Ok(den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
        return Err("The scene's frame rate can't be simulated".into());
    };
    Ok(op::SolverSettings {
        frame_start: frame(start)?,
        frame_end: frame(end)?,
        frame_rate: op::FrameRate { num, den },
        substeps: solver.substeps,
        iterations: solver.iterations,
        gravity: solver.gravity.as_vec3().to_array(),
        seed: solver.seed,
        checkpoint_interval: solver.checkpoint_interval,
        method: match solver.method {
            crate::physics_items::SolverMethod::Rapier => op::SolverMethod::Rapier,
            crate::physics_items::SolverMethod::Avbd => op::SolverMethod::Avbd,
        },
        compute: match solver.compute {
            crate::physics_items::SolverCompute::Cpu => op::Compute::Cpu,
            crate::physics_items::SolverCompute::Gpu => op::Compute::Gpu,
        },
        time_scale: steady_time_scale(solver.time_scale),
    })
}

/// A Time Scale that doesn't change: none at real time, so the setup
/// (and its hash) is what it was before slow motion.
fn steady_time_scale(scale: f64) -> Vec<f32> {
    if scale == 1.0 {
        Vec::new()
    } else {
        vec![clamp_time_scale(scale)]
    }
}

/// Keys may overshoot between them; the solver takes only the range.
fn clamp_time_scale(scale: f64) -> f32 {
    let range = crate::physics_items::TIME_SCALE_RANGE;
    scale.clamp(*range.start(), *range.end()) as f32
}

/// A keyed Time Scale (physics_channels.rs) is read on every frame, so a
/// run can ease into slow motion and out: one value per step, the first
/// for the step into the frame after the start. Unkeyed it stays as
/// `solver_settings` set it.
fn add_time_scale_track(scene: &Scene, solver_id: u64, settings: &mut op::SolverSettings) {
    let key = crate::animation::ChannelKey::new(solver_id, "solverTimeScale");
    if !scene.animation.channels.contains_key(&key) {
        return;
    }
    let rate = scene.time.rate;
    let scales: Vec<f32> = (settings.frame_start + 1..=settings.frame_end)
        .map(|frame| {
            let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
            let solver = posed.item(solver_id).and_then(Item::dynamics_solver);
            clamp_time_scale(solver.map_or(1.0, |s| s.time_scale))
        })
        .collect();
    settings.time_scale = if scales.iter().all(|&v| v == 1.0) {
        Vec::new()
    } else if scales.windows(2).all(|w| w[0] == w[1]) {
        scales[..1].to_vec()
    } else {
        scales
    };
}

/// An item's world placement split into scale, turn and position.
pub(crate) fn world_parts(scene: &Scene, id: u64) -> Result<(DVec3, DQuat, DVec3)> {
    let world = scene.world_matrix(id)?;
    let (scale, rotation, position) = world.to_scale_rotation_translation();
    if !scale.is_finite() || scale.abs().min_element() < MIN_SCALE || scale.min_element() < 0.0 {
        return Err("its scale is zero or negative, so it has no shape to collide with".into());
    }
    Ok((scale, rotation.normalize(), position))
}

fn add_body(scene: &Scene, item: &Item, body: &PhysicsBody, out: &mut SolverSetup) -> Result<()> {
    let (scale, rotation, position) = world_parts(scene, item.id)?;
    if body.reshape && body.role != BodyRole::Collider {
        return add_reshaping_body(scene, item, body, (scale, rotation, position), out);
    }
    let (shape, offset) = collider_shape(item, body, scale)?;
    push_body(item.id, body, pose(position, rotation), shape, offset, out);
    out.scales.insert(item.id, scale);
    Ok(())
}

/// A body with Reshape Each Frame on: its collider is the hull of its
/// points, which its Mesh Stack changes after every frame.
fn add_reshaping_body(
    scene: &Scene,
    item: &Item,
    body: &PhysicsBody,
    (scale, rotation, position): (DVec3, DQuat, DVec3),
    out: &mut SolverSetup,
) -> Result<()> {
    let shape = crate::physics::physics_reshape::body_shape(&item.mesh, scale);
    if shape.points.len() < 4 || shape.faces.is_empty() {
        return Err("Reshape Each Frame needs a mesh with polygons".into());
    }
    let hull = op::ColliderShape::ConvexHull {
        points: shape.points.clone(),
    };
    push_body(
        item.id,
        body,
        pose(position, rotation),
        hull,
        op::Pose::IDENTITY,
        out,
    );
    if let Some(last) = out.setup.bodies.last_mut() {
        last.reshape = Some(shape);
    }
    out.scales.insert(item.id, scale);
    out.reshapes.add(scene, item, scale);
    Ok(())
}

/// Adds body `id` with `body`'s settings, its start pose and one collider.
pub(crate) fn push_body(
    id: u64,
    body: &PhysicsBody,
    start_pose: op::Pose,
    shape: op::ColliderShape,
    offset: op::Pose,
    out: &mut SolverSetup,
) {
    let id = op::BodyId(id);
    out.setup.bodies.push(op::BodyDesc {
        id,
        kind: match body.role {
            BodyRole::Dynamic => op::BodyKind::Dynamic,
            BodyRole::Kinematic => op::BodyKind::Kinematic,
            BodyRole::Collider => op::BodyKind::Static,
        },
        mass: match body.mass_mode {
            MassMode::Density => op::MassSpec::Density(body.density as f32),
            MassMode::Mass => op::MassSpec::Mass(body.mass as f32),
        },
        start_pose,
        start_velocity: op::Velocity {
            linear: body.velocity.as_vec3().to_array(),
            angular: body.spin.as_vec3().to_array(),
        },
        may_sleep: body.may_sleep,
        start_asleep: body.start_asleep,
        linear_damping: body.linear_damping as f32,
        angular_damping: body.angular_damping as f32,
        gravity_scale: body.gravity_scale as f32,
        temperature: body.temperature as f32,
        reshape: None,
    });
    out.setup.colliders.push(op::ColliderDesc {
        body: id,
        shape,
        offset,
        friction: body.friction as f32,
        restitution: body.restitution as f32,
        margin: body.margin as f32,
        group: op::CollisionGroup {
            member: body.group,
            filter: body.filter,
        },
    });
}

pub(crate) fn pose(position: DVec3, rotation: DQuat) -> op::Pose {
    op::Pose {
        position: position.as_vec3().to_array(),
        rotation: rotation.as_quat().to_array(),
    }
}

/// The item's points (scaled into world size, in its own axes) and its
/// polygons as triangles.
pub(crate) fn scaled_mesh(item: &Item, scale: DVec3) -> (Vec<op::Vec3>, Vec<[u32; 3]>) {
    let mesh = &item.mesh;
    let points = mesh
        .vertices
        .iter()
        .map(|p| (*p * scale).as_vec3().to_array())
        .collect();
    let mut triangles = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if face.vertices.len() < 3 || mesh.is_polyline(f) {
            continue;
        }
        let first = face.vertices[0];
        for pair in face.vertices[1..].windows(2) {
            triangles.push([first, pair[0], pair[1]]);
        }
    }
    (points, triangles)
}

/// The collider for `body` on `item` and where its centre sits in the
/// item's (scaled) space.
fn collider_shape(
    item: &Item,
    body: &PhysicsBody,
    scale: DVec3,
) -> Result<(op::ColliderShape, op::Pose)> {
    let (points, triangles) = scaled_mesh(item, scale);
    if points.is_empty() {
        return Ok(sized_primitive(body.shape, body.size * scale));
    }
    shape_from_points(
        body.shape,
        body.role == BodyRole::Dynamic,
        points,
        triangles,
    )
}

/// The collider `choice` makes of `points` (and `triangles`, for the mesh
/// shapes), in the body's own scaled space; `moves` for a dynamic body.
pub(crate) fn shape_from_points(
    choice: ColliderChoice,
    moves: bool,
    points: Vec<op::Vec3>,
    triangles: Vec<[u32; 3]>,
) -> Result<(op::ColliderShape, op::Pose)> {
    let (lo, hi) = bounds(&points);
    let centre = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(DVec3::splat(MIN_HALF_EXTENT));
    let at = op::Pose::at(centre.as_vec3().to_array());
    Ok(match choice {
        ColliderChoice::Auto => {
            if let Some(fit) = op::fit::fit_primitive(&points, op::fit::DEFAULT_FIT_TOLERANCE) {
                fit
            } else if moves || triangles.is_empty() {
                (op::ColliderShape::ConvexHull { points }, op::Pose::IDENTITY)
            } else {
                (
                    op::ColliderShape::TriMesh { points, triangles },
                    op::Pose::IDENTITY,
                )
            }
        }
        ColliderChoice::Box => (box_shape(half), at),
        ColliderChoice::Sphere => (sphere_shape(half), at),
        ColliderChoice::Capsule => (capsule_shape(half), at),
        ColliderChoice::ConvexHull => {
            (op::ColliderShape::ConvexHull { points }, op::Pose::IDENTITY)
        }
        ColliderChoice::Mesh if moves => {
            return Err("a dynamic body can't use the Mesh shape".into());
        }
        ColliderChoice::Mesh | ColliderChoice::Decomposition if triangles.is_empty() => {
            return Err("it has no polygons for a mesh shape".into());
        }
        ColliderChoice::Mesh => (
            op::ColliderShape::TriMesh { points, triangles },
            op::Pose::IDENTITY,
        ),
        ColliderChoice::Decomposition => (
            op::ColliderShape::ConvexDecomposition { points, triangles },
            op::Pose::IDENTITY,
        ),
    })
}

/// A locator's collider: a primitive `size` wide (a box for anything
/// that needs a mesh).
fn sized_primitive(choice: ColliderChoice, size: DVec3) -> (op::ColliderShape, op::Pose) {
    let half = (size * 0.5).max(DVec3::splat(MIN_HALF_EXTENT));
    let shape = match choice {
        ColliderChoice::Sphere => sphere_shape(half),
        ColliderChoice::Capsule => capsule_shape(half),
        _ => box_shape(half),
    };
    (shape, op::Pose::IDENTITY)
}

fn box_shape(half: DVec3) -> op::ColliderShape {
    op::ColliderShape::Box {
        half_extents: half.as_vec3().to_array(),
    }
}

fn sphere_shape(half: DVec3) -> op::ColliderShape {
    op::ColliderShape::Sphere {
        radius: half.max_element() as f32,
    }
}

/// Along the item's Y axis, as wide as the wider of X and Z.
fn capsule_shape(half: DVec3) -> op::ColliderShape {
    let radius = half.x.max(half.z);
    op::ColliderShape::Capsule {
        half_height: (half.y - radius).max(0.0) as f32,
        radius: radius as f32,
    }
}

fn bounds(points: &[op::Vec3]) -> (DVec3, DVec3) {
    points.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| {
            let p = glam::Vec3::from_array(*p).as_dvec3();
            (lo.min(p), hi.max(p))
        },
    )
}

/// Each animated kinematic body's world pose at every frame of the range
/// (KinematicTrack), and the settings of the constraints that change
/// (physics_constraint_tracks.rs); a body that doesn't move gets none and
/// stays at its start pose. `start` is the scene at the start frame.
fn animated_tracks(
    scene: &Scene,
    settings: &op::SolverSettings,
    bodies: &[u64],
    mut constraints: crate::physics::physics_constraint_tracks::TrackBuilder,
    start: &Scene,
) -> Result<(Vec<op::KinematicTrack>, Vec<op::ConstraintTrack>)> {
    if scene.animation.channels.is_empty() || (bodies.is_empty() && constraints.is_empty()) {
        constraints.add_frame(start);
        return Ok((Vec::new(), constraints.finish(settings.frame_start)));
    }
    let rate = scene.time.rate;
    let mut poses: BTreeMap<u64, Vec<op::Pose>> = BTreeMap::new();
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        for &id in bodies {
            let (_, rotation, position) = world_parts(&posed, id)?;
            poses.entry(id).or_default().push(pose(position, rotation));
        }
        constraints.add_frame(&posed);
    }
    let kinematic = poses
        .into_iter()
        .filter(|(_, track)| track.windows(2).any(|w| w[0] != w[1]))
        .map(|(id, track)| op::KinematicTrack {
            body: op::BodyId(id),
            first_frame: settings.frame_start,
            poses: track,
        })
        .collect();
    Ok((kinematic, constraints.finish(settings.frame_start)))
}

/// The first frame whose kinematic poses or constraint settings differ
/// between two setups of one solver, or `None` when every track is the
/// same.
pub fn first_track_change(old: &op::SimSetup, new: &op::SimSetup) -> Option<i32> {
    let constraints = crate::physics::physics_constraint_tracks::first_constraint_change(old, new);
    let poses = first_pose_change(old, new);
    match (poses, constraints) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The first frame whose kinematic poses differ between two setups.
fn first_pose_change(old: &op::SimSetup, new: &op::SimSetup) -> Option<i32> {
    let start = new.settings.frame_start;
    let end = new.settings.frame_end;
    let pose_of = |setup: &op::SimSetup, body: op::BodyId, frame: i32| {
        setup
            .kinematic_tracks
            .iter()
            .find(|t| t.body == body)
            .and_then(|t| t.pose_at(frame))
            .or_else(|| {
                setup
                    .bodies
                    .iter()
                    .find(|b| b.id == body)
                    .map(|b| b.start_pose)
            })
    };
    let bodies: Vec<op::BodyId> = old
        .kinematic_tracks
        .iter()
        .chain(&new.kinematic_tracks)
        .map(|t| t.body)
        .collect();
    (start..=end).find(|&f| {
        bodies
            .iter()
            .any(|&b| pose_of(old, b, f) != pose_of(new, b, f))
    })
}

/// The world matrix a solver pose shows: its position and turn with the
/// body's own scale.
pub fn world_from_pose(pose: &op::Pose, scale: DVec3) -> DMat4 {
    let rotation = DQuat::from_array(pose.rotation.map(f64::from)).normalize();
    let position = DVec3::from_array(pose.position.map(f64::from));
    DMat4::from_scale_rotation_translation(scale, rotation, position)
}
