// Particles on the graphics card (physics stage 7): one thread runs one
// particle through every substep of a frame, the same steps as
// particle_world.rs on the CPU (move, collide, age). Particles never touch
// each other, so they need nothing from their neighbours. The CPU emits
// them, applies the system's particle limit and puts hits and deaths in
// order afterwards (particle_gpu.rs).

struct Params {
    // Gravity times its scale times the substep, as the CPU adds it.
    gravity: vec3<f32>,
    // 1 / (1 + drag * h).
    drag: f32,
    h: f32,
    substeps: u32,
    colliders: u32,
    count: u32,
    bounce: f32,
    friction: f32,
    // Bit 0: collide, bit 1: roll, bit 2: die on hit.
    flags: u32,
    hit_capacity: u32,
}

struct Particle {
    pos: vec3<f32>,
    radius: f32,
    vel: vec3<f32>,
    age: f32,
    rot: vec4<f32>,
    spin: vec3<f32>,
    lifetime: f32,
    // The substep it is born in, the substep it dies in (NONE: lives
    // on), and why (0: a hit with Die on Hit, 1: old age).
    birth: u32,
    death: u32,
    cause: u32,
    _pad0: u32,
    death_pos: vec3<f32>,
    _pad1: f32,
}

// One collider at one substep: its pose, its body's velocity and its shape
// (kind 0: sphere of radius a; 1: box of half sizes size; 2: capsule of
// half height a and radius b along local y).
struct Collider {
    pos: vec3<f32>,
    kind: u32,
    rot: vec4<f32>,
    lin: vec3<f32>,
    a: f32,
    ang: vec3<f32>,
    b: f32,
    size: vec3<f32>,
    _pad: f32,
}

struct Hit {
    pos: vec3<f32>,
    substep: u32,
    particle: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

const NONE: u32 = 0xffffffffu;
const EPSILON: f32 = 1.1920929e-7;
const HIT_SPEED: f32 = 0.5;
const ROLL_SHARE: f32 = 0.2857142857;
// Rolling resistance as a share of Friction (ROLL_RESIST in particle_world.rs).
const ROLL_RESIST: f32 = 0.2;

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(2) var<storage, read> colliders: array<Collider>;
@group(0) @binding(3) var<storage, read_write> hits: array<Hit>;
@group(0) @binding(4) var<storage, read_write> hit_count: atomic<u32>;

fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = cross(q.xyz, v) * 2.0;
    return v + t * q.w + cross(q.xyz, t);
}

fn integrate(q: vec4<f32>, w: vec3<f32>, h: f32) -> vec4<f32> {
    if (all(w == vec3<f32>(0.0))) {
        return q;
    }
    let half_h = 0.5 * h;
    let dq = vec4<f32>(
        half_h * (w.x * q.w + w.y * q.z - w.z * q.y),
        half_h * (w.y * q.w + w.z * q.x - w.x * q.z),
        half_h * (w.z * q.w + w.x * q.y - w.y * q.x),
        half_h * (-w.x * q.x - w.y * q.y - w.z * q.z),
    );
    let n = q + dq;
    return n / sqrt(dot(n, n));
}

// The nearest point on the shape's surface, in its own space, and whether
// the point is inside (parry's project_local_point with solid = false).
struct Projection {
    point: vec3<f32>,
    inside: bool,
}

fn project_ball(p: vec3<f32>, r: f32) -> Projection {
    let d2 = dot(p, p);
    return Projection(p * (r / sqrt(d2)), d2 <= r * r);
}

fn project_box(p: vec3<f32>, half: vec3<f32>) -> Projection {
    let shift = max(-half - p, vec3<f32>(0.0)) - max(p - half, vec3<f32>(0.0));
    if (any(shift != vec3<f32>(0.0))) {
        return Projection(p + shift, false);
    }
    // Inside: out through the nearest face (ties to x, then y; a zero
    // coordinate counts as negative, as in parry).
    let sgn = select(vec3<f32>(-1.0), vec3<f32>(1.0), p > vec3<f32>(0.0));
    let diff = half - sgn * p;
    var out = p;
    if (diff.x <= diff.y && diff.x <= diff.z) {
        out.x = p.x + diff.x * sgn.x;
    } else if (diff.y <= diff.x && diff.y <= diff.z) {
        out.y = p.y + diff.y * sgn.y;
    } else {
        out.z = p.z + diff.z * sgn.z;
    }
    return Projection(out, true);
}

fn project_capsule(p: vec3<f32>, half_height: f32, r: f32) -> Projection {
    let on_axis = vec3<f32>(0.0, clamp(p.y, -half_height, half_height), 0.0);
    let d = p - on_axis;
    let dist = length(d);
    if (dist >= EPSILON) {
        return Projection(on_axis + d / dist * r, dist <= r);
    }
    return Projection(on_axis + vec3<f32>(r, 0.0, 0.0), true);
}

fn project(c: Collider, x: vec3<f32>) -> Projection {
    let q = c.rot;
    let local = rotate(vec4<f32>(-q.xyz, q.w), x - c.pos);
    var proj: Projection;
    if (c.kind == 0u) {
        proj = project_ball(local, c.a);
    } else if (c.kind == 1u) {
        proj = project_box(local, c.size);
    } else {
        proj = project_capsule(local, c.a, c.b);
    }
    return Projection(c.pos + rotate(q, proj.point), proj.inside);
}

// Pushes the particle out of every collider and bounces it off; true when
// it came in faster than HIT_SPEED.
fn collide(p: ptr<function, Particle>, k: u32) -> bool {
    let roll = (params.flags & 2u) != 0u;
    let radius = (*p).radius;
    var x = (*p).pos;
    var v = (*p).vel;
    var hit = false;
    for (var c = 0u; c < params.colliders; c++) {
        let col = colliders[k * params.colliders + c];
        let proj = project(col, x);
        let offset = x - proj.point;
        let distance = length(offset);
        var normal: vec3<f32>;
        var depth: f32;
        if (proj.inside) {
            if (distance <= EPSILON) {
                continue;
            }
            normal = -offset / distance;
            depth = radius + distance;
        } else if (distance < radius && distance > EPSILON) {
            normal = offset / distance;
            depth = radius - distance;
        } else {
            continue;
        }
        x += normal * depth;
        let body_v = col.lin + cross(col.ang, proj.point - col.pos);
        let rel = v - body_v;
        let vn = dot(rel, normal);
        if (vn >= 0.0) {
            continue;
        }
        if (-vn > HIT_SPEED) {
            hit = true;
        }
        var tangent = rel - normal * vn;
        let most = params.friction * (1.0 + params.bounce) * -vn;
        if (roll) {
            let w = (*p).spin;
            let touch = -normal * radius;
            var slip = tangent + cross(w, touch);
            slip = slip - normal * dot(slip, normal);
            let slip_len = length(slip);
            if (slip_len > EPSILON) {
                let j = min(slip_len * ROLL_SHARE, most);
                let dir = slip / slip_len;
                (*p).spin = w + cross(touch, -dir * j) * (2.5 / (radius * radius));
                tangent = tangent - dir * j;
            }
            // Rolling resistance slows the roll and the turn alike.
            let t_len = length(tangent);
            if (t_len > EPSILON) {
                let keep = (t_len - min(ROLL_RESIST * most, t_len)) / t_len;
                (*p).spin = (*p).spin * keep;
                tangent = tangent * keep;
            }
        } else {
            let t_len = length(tangent);
            if (t_len > EPSILON) {
                tangent = tangent * ((t_len - min(most, t_len)) / t_len);
            }
        }
        v = body_v + tangent - normal * (vn * params.bounce);
    }
    (*p).pos = x;
    (*p).vel = v;
    return hit;
}

@compute @workgroup_size(64)
fn step_frame(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= params.count) {
        return;
    }
    var p = particles[i];
    p.death = NONE;
    let h = params.h;
    for (var k = p.birth; k < params.substeps; k++) {
        // Gravity, drag and the move.
        let v = (p.vel + params.gravity) * params.drag;
        p.vel = v;
        p.pos = p.pos + v * h;
        p.rot = integrate(p.rot, p.spin, h);
        if ((params.flags & 1u) != 0u && collide(&p, k)) {
            let slot = atomicAdd(&hit_count, 1u);
            if (slot < params.hit_capacity) {
                hits[slot] = Hit(p.pos, k, i, 0u, 0u, 0u);
            }
            if ((params.flags & 4u) != 0u) {
                p.death = k;
                p.cause = 0u;
                p.death_pos = p.pos;
                break;
            }
        }
        p.age = p.age + h;
        if (p.lifetime > 0.0 && p.age >= p.lifetime) {
            p.death = k;
            p.cause = 1u;
            p.death_pos = p.pos;
            break;
        }
    }
    particles[i] = p;
}
