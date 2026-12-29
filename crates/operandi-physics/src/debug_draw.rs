//! Debug drawing: what physics wants shown over the viewport for one frame
//! (collider outlines, contacts, velocities, sleeping bodies). Physics says
//! what; core decides how it looks. Outlines are worked out once per setup
//! and only placed per frame.

use std::f32::consts::{PI, TAU};

use crate::collider_mesh::{shape_mesh, unique_edges};
use crate::constraint::{ConstraintDesc, ConstraintKind};
use crate::results::{
    BodyState, Contact, DebugArrow, DebugDraw, DebugDrawOptions, DebugKind, DebugLine, DebugPoint,
    FrameState,
};
use crate::setup::{BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, Pose, Quat, Vec3};
use crate::simulation::Simulation;

/// Straight pieces per full circle of a sphere or capsule outline.
const CIRCLE_SEGMENTS: usize = 24;
/// Length of a contact normal arrow, metres.
const CONTACT_NORMAL_LENGTH: f32 = 0.2;
/// A velocity arrow shows how far the body goes in this time, seconds.
const VELOCITY_ARROW_SECONDS: f32 = 0.1;
/// Slower than this (m/s) gets no velocity arrow.
const VELOCITY_ARROW_MIN_SPEED: f32 = 1.0e-3;
/// Length of a hinge's or slider's axis line, metres.
const CONSTRAINT_AXIS_LENGTH: f32 = 0.5;

impl Simulation {
    /// The debug drawing of a cached frame (valid or stale); `None` when the
    /// frame is missing.
    pub fn debug_draw(&self, frame: i32, options: DebugDrawOptions) -> Option<DebugDraw> {
        let view = self.frame(frame)?;
        let mut draw = DebugDraw::default();
        let outlines = self
            .outlines
            .get_or_init(|| self.setup.colliders.iter().map(outline).collect());
        for body in &view.state.bodies {
            let kind = self.body_desc(body.id).map(|b| b.kind);
            if options.colliders {
                let range = self.collider_range(body.id);
                for (collider, local) in self.setup.colliders[range.clone()]
                    .iter()
                    .zip(&outlines[range])
                {
                    collider_lines(&mut draw, body, collider, local);
                }
            }
            if options.velocities && kind == Some(BodyKind::Dynamic) {
                velocity_arrow(&mut draw, body);
            }
            if options.sleep && body.asleep {
                draw.points.push(DebugPoint {
                    at: body.pose.position,
                    kind: DebugKind::Sleep,
                    body: body.id,
                });
            }
        }
        if options.contacts {
            for contact in view.contacts {
                contact_marks(&mut draw, contact);
            }
        }
        if options.constraints {
            for c in &self.setup.constraints {
                if view.state.broken.binary_search(&c.id).is_err() {
                    self.constraint_lines(&mut draw, c, view.state);
                }
            }
        }
        Some(draw)
    }

    /// A line from each body to its end of the joint, and a hinge's or
    /// slider's axis.
    fn constraint_lines(&self, draw: &mut DebugDraw, c: &ConstraintDesc, state: &FrameState) {
        // Where a point fixed to `body` at the start is now.
        let follow = |body: BodyId, p: Vec3| -> Option<(Vec3, Vec3, Quat)> {
            let start = self.body_desc(body)?.start_pose;
            let now = state.body(body)?.pose;
            let local = rotate(conjugate(start.rotation), sub(p, start.position));
            let turn = quat_mul(now.rotation, conjugate(start.rotation));
            Some((transform(now, local), now.position, turn))
        };
        let Some((anchor_a, origin_a, turn_a)) = follow(c.body_a, c.frame.position) else {
            return;
        };
        let line = |draw: &mut DebugDraw, from: Vec3, to: Vec3, body: BodyId| {
            draw.lines.push(DebugLine {
                from,
                to,
                kind: DebugKind::Constraint,
                body,
            });
        };
        line(draw, origin_a, anchor_a, c.body_a);
        let end_b = match c.kind {
            ConstraintKind::Spring { anchor_b, .. } => anchor_b,
            _ => c.frame.position,
        };
        if let Some(b) = c.body_b
            && let Some((anchor_b, origin_b, _)) = follow(b, end_b)
        {
            line(draw, origin_b, anchor_b, b);
            if matches!(c.kind, ConstraintKind::Spring { .. }) {
                line(draw, anchor_a, anchor_b, c.body_a);
            }
        }
        if matches!(
            c.kind,
            ConstraintKind::Hinge { .. }
                | ConstraintKind::Slider { .. }
                | ConstraintKind::Custom { .. }
        ) {
            let axis = rotate(quat_mul(turn_a, c.frame.rotation), X);
            let half = scale(axis, CONSTRAINT_AXIS_LENGTH * 0.5);
            line(draw, sub(anchor_a, half), add(anchor_a, half), c.body_a);
        }
    }

    fn body_desc(&self, id: BodyId) -> Option<&BodyDesc> {
        let bodies = &self.setup.bodies;
        bodies
            .binary_search_by_key(&id, |b| b.id)
            .ok()
            .map(|i| &bodies[i])
    }

    /// The colliders of `body`: the setup is normalised, so they sit
    /// together, sorted by body.
    fn collider_range(&self, body: BodyId) -> std::ops::Range<usize> {
        let colliders = &self.setup.colliders;
        colliders.partition_point(|c| c.body < body)..colliders.partition_point(|c| c.body <= body)
    }
}

fn velocity_arrow(draw: &mut DebugDraw, body: &BodyState) {
    let v = body.velocity.linear;
    if length(v) < VELOCITY_ARROW_MIN_SPEED {
        return;
    }
    let from = body.pose.position;
    draw.arrows.push(DebugArrow {
        from,
        to: add(from, scale(v, VELOCITY_ARROW_SECONDS)),
        kind: DebugKind::Velocity,
        body: body.id,
    });
}

fn contact_marks(draw: &mut DebugDraw, contact: &Contact) {
    let body = contact.bodies[0];
    draw.points.push(DebugPoint {
        at: contact.point,
        kind: DebugKind::Contact,
        body,
    });
    draw.arrows.push(DebugArrow {
        from: contact.point,
        to: add(contact.point, scale(contact.normal, CONTACT_NORMAL_LENGTH)),
        kind: DebugKind::Contact,
        body,
    });
}

/// The outline of one collider in its own space. Computed once per setup:
/// a hull's edges cost a hull build.
pub(crate) fn outline(collider: &ColliderDesc) -> Vec<Segment> {
    let mut local = Vec::new();
    match &collider.shape {
        ColliderShape::Box { half_extents } => box_edges(&mut local, *half_extents),
        ColliderShape::Sphere { radius } => {
            for (u, v) in [(X, Y), (Y, Z), (Z, X)] {
                arc(&mut local, [0.0; 3], u, v, *radius, 0.0, TAU);
            }
        }
        ColliderShape::Capsule {
            half_height,
            radius,
        } => capsule_lines(&mut local, *half_height, *radius),
        ColliderShape::ConvexHull { .. }
        | ColliderShape::TriMesh { .. }
        | ColliderShape::ConvexDecomposition { .. } => {
            let mesh = shape_mesh(&collider.shape);
            let point = |i: u32| mesh.points[i as usize];
            local.extend(
                unique_edges(&mesh)
                    .into_iter()
                    .map(|(a, b)| (point(a), point(b))),
            );
        }
    }
    local
}

/// One collider's outline placed in world space.
fn collider_lines(
    draw: &mut DebugDraw,
    body: &BodyState,
    collider: &ColliderDesc,
    local: &[Segment],
) {
    let pose = compose(body.pose, collider.offset);
    draw.lines.extend(local.iter().map(|&(a, b)| DebugLine {
        from: transform(pose, a),
        to: transform(pose, b),
        kind: DebugKind::Collider,
        body: body.id,
    }));
}

const X: Vec3 = [1.0, 0.0, 0.0];
const Y: Vec3 = [0.0, 1.0, 0.0];
const Z: Vec3 = [0.0, 0.0, 1.0];

pub(crate) type Segment = (Vec3, Vec3);

fn box_edges(out: &mut Vec<Segment>, h: Vec3) {
    let corner = |i: usize| -> Vec3 {
        let sign = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
        [sign(1) * h[0], sign(2) * h[1], sign(4) * h[2]]
    };
    // Corners differ in one bit along an edge.
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                out.push((corner(i), corner(i | bit)));
            }
        }
    }
}

fn capsule_lines(out: &mut Vec<Segment>, half_height: f32, radius: f32) {
    for end in [-1.0, 1.0] {
        let centre = scale(Y, end * half_height);
        arc(out, centre, Z, X, radius, 0.0, TAU);
        // Half circles over the cap, facing away from the middle.
        let (from, to) = if end > 0.0 { (0.0, PI) } else { (PI, TAU) };
        arc(out, centre, X, Y, radius, from, to);
        arc(out, centre, Z, Y, radius, from, to);
    }
    for side in [X, Z, scale(X, -1.0), scale(Z, -1.0)] {
        let offset = scale(side, radius);
        out.push((
            add(offset, scale(Y, -half_height)),
            add(offset, scale(Y, half_height)),
        ));
    }
}

/// A circular arc around `centre` in the plane of `u` and `v`.
fn arc(out: &mut Vec<Segment>, centre: Vec3, u: Vec3, v: Vec3, radius: f32, from: f32, to: f32) {
    let steps = ((to - from) / TAU * CIRCLE_SEGMENTS as f32).ceil().max(1.0) as usize;
    let point = |angle: f32| {
        let (sin, cos) = angle.sin_cos();
        add(centre, add(scale(u, radius * cos), scale(v, radius * sin)))
    };
    for i in 0..steps {
        let a = from + (to - from) * i as f32 / steps as f32;
        let b = from + (to - from) * (i + 1) as f32 / steps as f32;
        out.push((point(a), point(b)));
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn conjugate(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn length(a: Vec3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `q` applied to `v`: v + 2w(u×v) + 2u×(u×v), with u the vector part.
fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let u = [q[0], q[1], q[2]];
    let uv = cross(u, v);
    let uuv = cross(u, uv);
    add(v, add(scale(uv, 2.0 * q[3]), scale(uuv, 2.0)))
}

fn quat_mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn transform(pose: Pose, p: Vec3) -> Vec3 {
    add(pose.position, rotate(pose.rotation, p))
}

/// `child` (relative to `parent`) in the parent's space.
fn compose(parent: Pose, child: Pose) -> Pose {
    Pose {
        position: transform(parent, child.position),
        rotation: quat_mul(parent.rotation, child.rotation),
    }
}
