// Cloth on the graphics card (cloth_gpu.rs): a VBD cloth's whole frame,
// every substep, the same steps as `step_cloth` in cloth_world.rs:
// gravity and the air, pins, contact planes, Vertex Block Descent, the
// self-collision passes, the bodies and the velocities.
//
// What differs from the CPU, because the card runs points side by side:
// - VBD visits the points one colour at a time (the paper's graph
//   colouring: no two points of a colour share a spring), every point of a
//   colour at once, which is Gauss-Seidel in colour order instead of point
//   order.
// - Self-collision is Jacobi: every pair works out its push from the same
//   positions, the pushes on each point are summed and averaged, and the
//   passes repeat `iterations` times a substep. The sums are fixed-point
//   integers, so the order threads add them in doesn't change the bits.
// - Triangles are kept out of the bodies (the CPU's `collide_spans`)
//   with contacts worked out here, not by parry: exact for spheres and
//   capsules, by separating axes for boxes. Their pushes are averaged
//   like the self-collision's.
//
// Operandi's own code.

struct Params {
    n: u32,
    tris: u32,
    edges: u32,
    pins: u32,
    colliders: u32,
    passes: u32,
    // Bit 0: bodies, bit 1: self-collision, bit 2: the air.
    flags: u32,
    // Buckets of the grid, a power of two.
    table: u32,
    capacity: u32,
    colors: u32,
    iterations: u32,
    _pad0: u32,
    h: f32,
    keep: f32,
    thickness: f32,
    gap: f32,
    // Gravity times its scale times h: the velocity it adds a substep.
    gravity: vec4<f32>,
    friction: f32,
    drag_normal: f32,
    drag_tangent: f32,
    // The surface passes' grid cell.
    surf_cell: f32,
    // Where each list starts in `data`.
    o_spring_start: u32,
    o_springs: u32,
    o_reach: u32,
    o_rest: u32,
    o_order: u32,
    o_tri_start: u32,
    o_tri_list: u32,
    o_tris: u32,
    o_edges: u32,
    o_colliders: u32,
    o_pins: u32,
    o_poses: u32,
    o_forces: u32,
    o_times: u32,
    o_shapes: u32,
    forces: u32,
}

// Per dispatch: the substep, and for VBD the colour's points in `order`.
struct Dispatch {
    k: u32,
    first: u32,
    count: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> job: Dispatch;
// Everything fixed through the frame, as words (floats by bitcast).
@group(0) @binding(2) var<storage, read> data: array<u32>;
// Per point, regions of `n` (`X` ... `SOLVED`).
@group(0) @binding(3) var<storage, read_write> state: array<vec4<f32>>;
// Per point, fixed-point sums: push x, y, z and how many pushes; then the
// share of it that only undoes an old overlap, x, y, z.
@group(0) @binding(4) var<storage, read_write> acc: array<atomic<i32>>;
// The grid: counts, starts, cursors and block sums per bucket, a flag,
// then the entries (an element and its cell, four words each).
@group(0) @binding(5) var<storage, read_write> grid: array<atomic<u32>>;

// Regions of `state`: position (w: inverse mass), velocity (w: mass),
// at the substep's start, where nothing holding the points takes them,
// the contact plane (normal, offset; a zero normal is none), before the
// surface passes, a scratch velocity change or push, the gathered
// "still" share of the surface pushes, and where the springs' solve left
// the points (before self-collision).
const X: u32 = 0u;
const V: u32 = 1u;
const PREV: u32 = 2u;
const PRED: u32 = 3u;
const PLANE: u32 = 4u;
const BEFORE: u32 = 5u;
const SCRATCH: u32 = 6u;
const STILL: u32 = 7u;
const SOLVED: u32 = 8u;

const TINY: f32 = 1.0e-9;
const SINGULAR: f32 = 1.0e-12;
const BACKTRACKS: u32 = 6u;
const CONTACT: f32 = 1.0e3;
const CONTACT_REACH: f32 = 2.0;
// The share of a contact plane's load friction counts here. At the CPU's
// full share a heap with self-collision keeps trembling on the card (about
// 1.3 m/s where the CPU's rests; the cause is not found); at a half it
// rests, and an upright sheet stands as on the CPU. Provisional.
const CARRIED: f32 = 0.5;
const TOUCH_SLACK: f32 = 0.01;
const EPSILON: f32 = 1.1920929e-7;
// Fixed-point steps per metre of the sums (about 60 nm; sums to 128 m).
const FIXED: f32 = 16777216.0;
// Cells one element may cover; more and the frame goes back to the CPU.
const MAX_CELLS: i32 = 64;
const BLOCK: u32 = 256u;
const FLAG_OVERFLOW: u32 = 1u;

fn index(id: vec3<u32>) -> u32 {
    return id.x + id.y * 65535u * 64u;
}

fn at(region: u32, i: u32) -> vec4<f32> {
    return state[region * params.n + i];
}

fn put(region: u32, i: u32, v: vec4<f32>) {
    state[region * params.n + i] = v;
}

fn pos(i: u32) -> vec3<f32> {
    return state[X * params.n + i].xyz;
}

fn prev_of(i: u32) -> vec3<f32> {
    return state[PREV * params.n + i].xyz;
}

fn inv_mass(i: u32) -> f32 {
    return state[X * params.n + i].w;
}

fn word_f(i: u32) -> f32 {
    return bitcast<f32>(data[i]);
}

fn word_v3(i: u32) -> vec3<f32> {
    return vec3<f32>(word_f(i), word_f(i + 1u), word_f(i + 2u));
}

fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = cross(q.xyz, v) * 2.0;
    return v + t * q.w + cross(q.xyz, t);
}

// ---------------------------------------------------------------- forces

// The forces as `forces.rs` works them out for a point of the cloth
// (`force_on`; Surface forces stay on the CPU), 20 words each.
fn corner_noise(x: i32, y: i32, z: i32, lo: u32, hi: u32) -> f32 {
    var n = bitcast<u32>(x) * 0x8da6b343u + bitcast<u32>(y) * 0xd8163841u
        + bitcast<u32>(z) * 0xcb1ab31fu + lo + hi;
    n ^= n >> 15u;
    n *= 0x2c1b3c6du;
    n ^= n >> 12u;
    n *= 0x297a2d39u;
    n ^= n >> 15u;
    return f32(n >> 8u) / 16777216.0 * 2.0 - 1.0;
}

fn value_noise(p: vec3<f32>, lo: u32, hi: u32) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let s = f * f * (3.0 - 2.0 * f);
    let c = vec3<i32>(cell);
    let c00 = mix(corner_noise(c.x, c.y, c.z, lo, hi), corner_noise(c.x + 1, c.y, c.z, lo, hi), s.x);
    let c10 = mix(corner_noise(c.x, c.y + 1, c.z, lo, hi), corner_noise(c.x + 1, c.y + 1, c.z, lo, hi), s.x);
    let c01 = mix(corner_noise(c.x, c.y, c.z + 1, lo, hi), corner_noise(c.x + 1, c.y, c.z + 1, lo, hi), s.x);
    let c11 = mix(corner_noise(c.x, c.y + 1, c.z + 1, lo, hi), corner_noise(c.x + 1, c.y + 1, c.z + 1, lo, hi), s.x);
    return mix(mix(c00, c10, s.y), mix(c01, c11, s.y), s.z);
}

// A 64-bit seed (lo, hi) plus `k`, wrapping.
fn seed_plus(lo: u32, hi: u32, k: u32) -> vec2<u32> {
    let l = lo + k;
    return vec2<u32>(l, hi + select(0u, 1u, l < lo));
}

fn fbm(p: vec3<f32>, octaves: u32, lo: u32, hi: u32) -> f32 {
    var total = 0.0;
    var amp = 1.0;
    var freq = 1.0;
    var norm = 0.0;
    let count = clamp(octaves, 1u, 8u);
    for (var o = 0u; o < count; o++) {
        let s = seed_plus(lo, hi, o * 977u);
        total += amp * value_noise(p * freq, s.x, s.y);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    return total / norm;
}

fn falloff_weight(region: u32, curve: u32, shape: vec3<f32>, p: vec3<f32>) -> f32 {
    let small = 1.17549435e-38;
    var t = 0.0;
    if (region == 1u) {
        t = length(p) / max(shape.x, small);
    } else if (region == 2u) {
        let r = abs(p) / max(shape, vec3<f32>(small));
        t = max(max(r.x, r.y), r.z);
    } else if (region == 3u) {
        t = max(length(p.xz) / max(shape.x, small), abs(p.y) / max(shape.y, small));
    } else {
        t = max(p.y, 0.0) / max(shape.x, small);
    }
    var w = 0.0;
    if (t < 1.0) {
        let c = clamp(t, 0.0, 1.0);
        let s = 1.0 - c;
        let kind = curve & 255u;
        if (kind == 0u) {
            w = s;
        } else if (kind == 1u) {
            w = 1.0 - c * c;
        } else if (kind == 2u) {
            w = s * s;
        } else {
            w = 1.0 - (3.0 * c * c - 2.0 * c * c * c);
        }
    }
    if ((curve >> 8u) != 0u) {
        return 1.0 - w;
    }
    return w;
}

fn safe_normal(v: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if (l > 1.0e-9) {
        return v / l;
    }
    return vec3<f32>(0.0);
}

// The velocity change of the forces on a point at `x` moving at `v` with
// `mass`, over a substep, at simulated time `time`.
// The air the Wind forces blow at `x`, which a cloth with air drag
// pushes against (`ForceField::wind_air`).
fn wind_air(x: vec3<f32>) -> vec3<f32> {
    var air = vec3<f32>(0.0);
    for (var k = 0u; k < params.forces; k++) {
        let base = params.o_forces + 20u * k;
        if (data[base] != 1u || word_f(base + 7u) <= 0.0) {
            continue;
        }
        let region = data[base + 2u];
        let q = vec4<f32>(word_f(base + 8u), word_f(base + 9u), word_f(base + 10u), word_f(base + 11u));
        var weight = 1.0;
        if (region != 0u) {
            let local = rotate(vec4<f32>(-q.xyz, q.w), x - word_v3(base + 4u));
            weight = falloff_weight(region, data[base + 3u], word_v3(base + 17u), local);
        }
        air += rotate(q, vec3<f32>(0.0, 1.0, 0.0)) * (word_f(base + 12u) * max(weight, 0.0));
    }
    return air;
}

// The forces' push on one point; with `by_air` (the cloth has air drag)
// the winds move its air instead of pulling it.
fn force_push(x: vec3<f32>, v: vec3<f32>, mass: f32, time: f32, by_air: bool) -> vec3<f32> {
    var push = vec3<f32>(0.0);
    for (var k = 0u; k < params.forces; k++) {
        let base = params.o_forces + 20u * k;
        let kind = data[base];
        if (by_air && kind == 1u) {
            continue;
        }
        let per_mass = data[base + 1u] != 0u;
        let region = data[base + 2u];
        let pos = word_v3(base + 4u);
        let strength = word_f(base + 7u);
        let q = vec4<f32>(word_f(base + 8u), word_f(base + 9u), word_f(base + 10u), word_f(base + 11u));
        let local = rotate(vec4<f32>(-q.xyz, q.w), x - pos);
        var weight = 1.0;
        if (region != 0u) {
            weight = falloff_weight(region, data[base + 3u], word_v3(base + 17u), local);
        }
        if (weight <= 0.0 || strength == 0.0) {
            continue;
        }
        let s = strength * weight;
        let axis = rotate(q, vec3<f32>(0.0, 1.0, 0.0));
        let offset = x - pos;
        var lin = vec3<f32>(0.0);
        if (kind == 0u) {
            lin = axis * s;
        } else if (kind == 1u) {
            let relative = axis * word_f(base + 12u) - v;
            lin = relative * select(s * mass, s, per_mass);
        } else if (kind == 2u) {
            lin = safe_normal(offset) * s;
        } else if (kind == 3u) {
            let soft = word_f(base + 12u);
            let r2 = dot(offset, offset) + soft * soft;
            if (r2 <= 0.0) {
                continue;
            }
            lin = safe_normal(offset) * (-s / r2);
        } else if (kind == 4u) {
            lin = v * -s;
        } else if (kind == 5u) {
            let radial = offset - axis * dot(offset, axis);
            let around = safe_normal(cross(axis, radial));
            let inward = clamp(word_f(base + 12u), 0.0, 1.0);
            lin = (around * (1.0 - inward) + safe_normal(radial) * -inward) * s;
        } else {
            let frequency = word_f(base + 12u);
            let octaves = data[base + 13u];
            let lo = data[base + 14u];
            let hi = data[base + 15u];
            let drift = axis * (word_f(base + 16u) * time);
            let at = (x - drift) * frequency;
            let s1 = seed_plus(lo, hi, 1u);
            let s2 = seed_plus(lo, hi, 2u);
            lin = vec3<f32>(fbm(at, octaves, lo, hi), fbm(at, octaves, s1.x, s1.y), fbm(at, octaves, s2.x, s2.y)) * s;
        }
        push += lin * select(params.h / mass, params.h, per_mass);
    }
    return push;
}

// The forces and the air on each point (the air from the triangles
// around it, in triangle order as the CPU adds it), into SCRATCH; gravity
// is added in `integrate`.
@compute @workgroup_size(64)
fn aero(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    var dv = vec3<f32>(0.0);
    if (params.forces > 0u) {
        let mass = max(at(V, i).w, TINY);
        dv += force_push(pos(i), at(V, i).xyz, mass, word_f(params.o_times + job.k), (params.flags & 4u) != 0u);
    }
    if ((params.flags & 4u) != 0u) {
        let lo_s = data[params.o_tri_start + i];
        let hi_s = data[params.o_tri_start + i + 1u];
        let w = inv_mass(i);
        for (var s = lo_s; s < hi_s; s++) {
            let t = data[params.o_tri_list + s];
            let base = params.o_tris + 4u * t;
            let ia = data[base];
            let ib = data[base + 1u];
            let ic = data[base + 2u];
            let a = pos(ia);
            let c = cross(pos(ib) - a, pos(ic) - a);
            let twice = length(c);
            if (twice <= TINY) {
                continue;
            }
            let nrm = c / twice;
            let area = 0.5 * twice;
            let vel = (at(V, ia).xyz - wind_air(a) + at(V, ib).xyz - wind_air(pos(ib))
                + at(V, ic).xyz - wind_air(pos(ic))) / 3.0;
            let vn = dot(vel, nrm);
            let tangent = vel - nrm * vn;
            let force = (nrm * (-params.drag_normal * area * vn)
                - tangent * (params.drag_tangent * area)) / 3.0;
            dv += force * (w * params.h);
        }
    }
    put(SCRATCH, i, vec4<f32>(dv, 0.0));
}

// Gravity and the air's change of velocity, then a step along it.
@compute @workgroup_size(64)
fn integrate(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let x = at(X, i);
    var v = at(V, i);
    put(PREV, i, x);
    if (x.w > 0.0) {
        let dv = params.gravity.xyz + at(SCRATCH, i).xyz;
        let nv = (v.xyz + dv) * params.keep;
        v = vec4<f32>(nv, v.w);
        put(V, i, v);
        put(X, i, vec4<f32>(x.xyz + nv * params.h, x.w));
    }
}

// Pinned points ride on the pin frame's pose at this substep.
@compute @workgroup_size(64)
fn pins(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = index(id);
    if (p >= params.pins) {
        return;
    }
    let base = params.o_pins + 4u * p;
    let i = data[base];
    let local = word_v3(base + 1u);
    let pose = params.o_poses + 8u * job.k;
    let t = word_v3(pose);
    let q = vec4<f32>(word_f(pose + 4u), word_f(pose + 5u), word_f(pose + 6u), word_f(pose + 7u));
    let x = at(X, i);
    put(X, i, vec4<f32>(rotate(q, local) + t, x.w));
}

// ---------------------------------------------------------------- bodies

// One collider at one substep, as `particle_gpu.wgsl` has it: kind 0 a
// sphere of radius a, 1 a box of half sizes `size`, 2 a capsule of half
// height a and radius b along local y; 3 a hull, 4 a triangle mesh and 5
// a convex decomposition, of bounding radius a, their words at `shape`
// in the shapes' words (`cloth_gpu_shapes.rs`). 20 words.
struct Collider {
    pos: vec3<f32>,
    kind: u32,
    rot: vec4<f32>,
    lin: vec3<f32>,
    a: f32,
    ang: vec3<f32>,
    b: f32,
    size: vec3<f32>,
    shape: u32,
}

fn collider(c: u32) -> Collider {
    let base = params.o_colliders + 20u * (job.k * params.colliders + c);
    var out: Collider;
    out.pos = word_v3(base);
    out.kind = data[base + 3u];
    out.rot = vec4<f32>(word_f(base + 4u), word_f(base + 5u), word_f(base + 6u), word_f(base + 7u));
    out.lin = word_v3(base + 8u);
    out.a = word_f(base + 11u);
    out.ang = word_v3(base + 12u);
    out.b = word_f(base + 15u);
    out.size = word_v3(base + 16u);
    out.shape = data[base + 19u];
    return out;
}

// Whether `x` is too far from a mesh shape to touch it within `reach`
// (its bounding sphere), which the projection then needn't look at.
fn beyond(c: Collider, x: vec3<f32>, reach: f32) -> bool {
    return c.kind >= 3u && length(x - c.pos) > c.a + reach;
}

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
    } else if (c.kind == 2u) {
        proj = project_capsule(local, c.a, c.b);
    } else if (c.kind == 3u) {
        proj = project_hull(hull_at(c.shape), local);
    } else if (c.kind == 4u) {
        proj = Projection(nearest_on_mesh(hull_at(c.shape), local), false);
    } else {
        proj = project_parts(c.shape, local);
    }
    return Projection(c.pos + rotate(q, proj.point), proj.inside);
}

// Where nothing holds the points (for VBD and friction), and for VBD each
// point's nearest body surface within twice the thickness, as a plane at
// the thickness (`contact_planes`).
@compute @workgroup_size(64)
fn planes(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let x = at(X, i);
    put(PRED, i, x);
    var plane = vec4<f32>(0.0);
    if ((params.flags & 1u) != 0u && x.w > 0.0) {
        let r = params.thickness;
        let reach = CONTACT_REACH * max(r, TINY);
        var best = 3.4e38;
        for (var c = 0u; c < params.colliders; c++) {
            let col = collider(c);
            if (beyond(col, x.xyz, reach)) {
                continue;
            }
            let proj = project(col, x.xyz);
            let offset = x.xyz - proj.point;
            let distance = length(offset);
            if (distance <= TINY || (!proj.inside && distance > reach)) {
                continue;
            }
            let normal = select(offset, -offset, proj.inside) / distance;
            let side_dist = select(distance, -distance, proj.inside);
            if (side_dist < best) {
                best = side_dist;
                plane = vec4<f32>(normal, dot(normal, proj.point) + r);
            }
        }
    }
    put(PLANE, i, plane);
}

// Pushes points out of bodies to the thickness and takes friction off
// their slide along the body (`collide`, points only).
@compute @workgroup_size(64)
fn bodies(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let x4 = at(X, i);
    if (x4.w <= 0.0) {
        return;
    }
    var x = x4.xyz;
    let r = params.thickness;
    let reach = r * (1.0 + TOUCH_SLACK);
    let prev = prev_of(i);
    let predicted = at(PRED, i).xyz;
    for (var c = 0u; c < params.colliders; c++) {
        let col = collider(c);
        if (beyond(col, x, reach)) {
            continue;
        }
        let proj = project(col, x);
        let offset = x - proj.point;
        let distance = length(offset);
        var normal: vec3<f32>;
        var depth: f32;
        if (proj.inside) {
            if (distance <= TINY) {
                continue;
            }
            normal = -offset / distance;
            depth = r + distance;
        } else if (distance < reach && distance > TINY) {
            normal = offset / distance;
            depth = max(r - distance, 0.0);
        } else {
            continue;
        }
        x += normal * depth;
        let into = max(-dot(normal, predicted - prev), 0.0);
        // Under a loaded spot the contact plane carried the cloth above
        // too: its penalty force as a distance a substep (`collide`), in
        // part (`CARRIED`).
        let plane = at(PLANE, i);
        var carried = 0.0;
        if (any(plane.xyz != vec3<f32>(0.0))) {
            carried = CARRIED * CONTACT * max(plane.w - dot(plane.xyz, at(SOLVED, i).xyz), 0.0);
        }
        let held = max(max(into, depth), carried);
        let surface = (col.lin + cross(col.ang, proj.point - col.pos)) * params.h;
        let moved = x - prev - surface;
        let slide = moved - normal * dot(moved, normal);
        let slide_len = length(slide);
        if (slide_len > TINY) {
            let stop = min(params.friction * held, slide_len);
            x -= slide * (stop / slide_len);
        }
    }
    put(X, i, vec4<f32>(x, x4.w));
}

// ---------------------------------------------------------------- spans

// Where a triangle comes within the thickness of a body: the place on it
// (as weights of its corners), the way out and how far (`span_contact`,
// which asks parry; here a sphere and a capsule exactly, a box by
// separating axes).
struct Span {
    weights: vec3<f32>,
    normal: vec3<f32>,
    depth: f32,
    hit: bool,
}

fn no_span() -> Span {
    return Span(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, false);
}

fn face_normal(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> vec3<f32> {
    let n = cross(b - a, c - a);
    let l = length(n);
    if (l <= TINY) {
        return vec3<f32>(0.0);
    }
    return n / l;
}

// A body whose core (a point, or a segment for a capsule) is `gap` from
// the triangle at weights `w`, `towards` pointing from the triangle to it.
fn rounded_span(w: vec3<f32>, towards: vec3<f32>, gap: f32, radius: f32) -> Span {
    let dist = gap - radius;
    let r = params.thickness;
    if (dist >= r) {
        return no_span();
    }
    return Span(w, -towards, r - dist, true);
}

fn sphere_span(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, centre: vec3<f32>, radius: f32) -> Span {
    let w = closest_on_triangle(centre, a, b, c);
    let q = a * w.x + b * w.y + c * w.z;
    let d = centre - q;
    let l = length(d);
    if (l > TINY) {
        return rounded_span(w, d / l, l, radius);
    }
    let n = face_normal(a, b, c);
    if (all(n == vec3<f32>(0.0))) {
        return no_span();
    }
    return rounded_span(w, n, 0.0, radius);
}

fn capsule_span(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, s0: vec3<f32>, s1: vec3<f32>, radius: f32) -> Span {
    // The nearest of: each end of the axis to the triangle, and each of the
    // triangle's edges to the axis.
    var best_w = closest_on_triangle(s0, a, b, c);
    var best_q = a * best_w.x + b * best_w.y + c * best_w.z;
    var best_s = s0;
    let w1 = closest_on_triangle(s1, a, b, c);
    let q1 = a * w1.x + b * w1.y + c * w1.z;
    if (length(s1 - q1) < length(best_s - best_q)) {
        best_w = w1;
        best_q = q1;
        best_s = s1;
    }
    let corners = array<vec3<f32>, 3>(a, b, c);
    for (var e = 0u; e < 3u; e++) {
        let p0 = corners[e];
        let p1 = corners[(e + 1u) % 3u];
        let st = closest_on_segments(p0, p1, s0, s1);
        let q = mix(p0, p1, st.x);
        let s = mix(s0, s1, st.y);
        if (length(s - q) < length(best_s - best_q)) {
            var w = vec3<f32>(0.0);
            w[e] = 1.0 - st.x;
            w[(e + 1u) % 3u] = st.x;
            best_w = w;
            best_q = q;
            best_s = s;
        }
    }
    let n = face_normal(a, b, c);
    // Through the face: the axis crosses the triangle's plane inside it.
    let h0 = dot(s0 - a, n);
    let h1 = dot(s1 - a, n);
    if (any(n != vec3<f32>(0.0)) && h0 * h1 < 0.0) {
        let x = mix(s0, s1, h0 / (h0 - h1));
        let w = closest_on_triangle(x, a, b, c);
        if (w.x > TINY && w.y > TINY && w.z > TINY) {
            // Out the side the nearer end is on.
            let towards = select(-n, n, abs(h0) < abs(h1) == (h0 > 0.0));
            return rounded_span(w, towards, 0.0, radius);
        }
    }
    let d = best_s - best_q;
    let l = length(d);
    if (l > TINY) {
        return rounded_span(best_w, d / l, l, radius);
    }
    if (all(n == vec3<f32>(0.0))) {
        return no_span();
    }
    return rounded_span(best_w, n, 0.0, radius);
}

// The separating axis two shapes are furthest apart along (least deep):
// how far, which way, and whether the triangle is on its plus side.
struct Sat {
    apart: f32,
    axis: vec3<f32>,
    side: f32,
}

fn no_sat() -> Sat {
    return Sat(-3.4e38, vec3<f32>(0.0), 1.0);
}

// `best`, or the triangle's separation along `along` from a body lying
// from `lo` to `hi` along it when that is further.
fn sat_axis(best: Sat, axis: vec3<f32>, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, lo: f32, hi: f32) -> Sat {
    let pa = dot(a, axis);
    let pb = dot(b, axis);
    let pc = dot(c, axis);
    // Apart along the axis, the triangle on its plus side or minus side.
    let plus = min(min(pa, pb), pc) - hi;
    let minus = lo - max(max(pa, pb), pc);
    let apart = max(plus, minus);
    if (apart > best.apart) {
        return Sat(apart, axis, select(-1.0, 1.0, plus >= minus));
    }
    return best;
}

// The span of the best axis: on the triangle the corners nearest the body
// along it (averaged where they tie, as along a face or an edge).
fn sat_span(best: Sat, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Span {
    let rr = params.thickness;
    if (best.apart >= rr || all(best.axis == vec3<f32>(0.0))) {
        return no_span();
    }
    // The way out is the side the triangle is on; its corners furthest
    // the other way are the ones touching.
    let out = best.axis * best.side;
    let p = vec3<f32>(dot(a, out), dot(b, out), dot(c, out));
    let low = min(min(p.x, p.y), p.z);
    let tie = 1.0e-5;
    var w = select(vec3<f32>(0.0), vec3<f32>(1.0), p <= vec3<f32>(low + tie));
    w = w / (w.x + w.y + w.z);
    return Span(w, out, rr - best.apart, true);
}

// A box of half sizes `half` at the origin against a triangle in the box's
// space, by its 13 separating axes.
fn box_span(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, half: vec3<f32>) -> Span {
    let edges = array<vec3<f32>, 3>(b - a, c - b, a - c);
    var axes: array<vec3<f32>, 13>;
    axes[0] = vec3<f32>(1.0, 0.0, 0.0);
    axes[1] = vec3<f32>(0.0, 1.0, 0.0);
    axes[2] = vec3<f32>(0.0, 0.0, 1.0);
    axes[3] = cross(edges[0], edges[1]);
    for (var i = 0u; i < 3u; i++) {
        for (var j = 0u; j < 3u; j++) {
            axes[4u + 3u * i + j] = cross(edges[i], axes[j]);
        }
    }
    var best = no_sat();
    for (var k = 0u; k < 13u; k++) {
        let l = length(axes[k]);
        if (l <= 1.0e-6) {
            continue;
        }
        let axis = axes[k] / l;
        let r = dot(half, abs(axis));
        best = sat_axis(best, axis, a, b, c, -r, r);
    }
    return sat_span(best, a, b, c);
}

fn span_with(col: Collider, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Span {
    if (col.kind == 0u) {
        return sphere_span(a, b, c, col.pos, col.a);
    }
    if (col.kind == 2u) {
        let up = rotate(col.rot, vec3<f32>(0.0, col.a, 0.0));
        return capsule_span(a, b, c, col.pos - up, col.pos + up, col.b);
    }
    let q = col.rot;
    let inv = vec4<f32>(-q.xyz, q.w);
    let la = rotate(inv, a - col.pos);
    let lb = rotate(inv, b - col.pos);
    let lc = rotate(inv, c - col.pos);
    var s: Span;
    if (col.kind == 1u) {
        s = box_span(la, lb, lc, col.size);
    } else {
        // Not within the thickness of the bounding sphere: no touch.
        let w = closest_on_triangle(vec3<f32>(0.0), la, lb, lc);
        if (length(la * w.x + lb * w.y + lc * w.z) > col.a + params.thickness) {
            return no_span();
        }
        if (col.kind == 3u) {
            s = sat_span(hull_sat(hull_at(col.shape), la, lb, lc), la, lb, lc);
        } else if (col.kind == 4u) {
            s = sat_span(mesh_sat(hull_at(col.shape), la, lb, lc), la, lb, lc);
        } else {
            s = sat_span(parts_sat(col.shape, la, lb, lc), la, lb, lc);
        }
    }
    s.normal = rotate(q, s.normal);
    return s;
}

// Per triangle, pushed out of every body to the thickness at its nearest
// place and braked by friction there (`Contact::resolve`); the pushes on
// each point are summed and averaged in `apply_surfaces`.
@compute @workgroup_size(64)
fn spans(@builtin(global_invocation_id) id: vec3<u32>) {
    let ti = index(id);
    if (ti >= params.tris) {
        return;
    }
    let t = tri(ti);
    let w = vec3<f32>(inv_mass(t.x), inv_mass(t.y), inv_mass(t.z));
    if (w.x + w.y + w.z <= 0.0) {
        return;
    }
    let a = pos(t.x);
    let b = pos(t.y);
    let c = pos(t.z);
    for (var k = 0u; k < params.colliders; k++) {
        let col = collider(k);
        let s = span_with(col, a, b, c);
        if (!s.hit || s.depth <= 0.0) {
            continue;
        }
        let sum = dot(w * s.weights, s.weights);
        if (sum <= TINY) {
            continue;
        }
        let point = a * s.weights.x + b * s.weights.y + c * s.weights.z;
        let before = prev_of(t.x) * s.weights.x + prev_of(t.y) * s.weights.y + prev_of(t.z) * s.weights.z;
        let surface = (col.lin + cross(col.ang, point - col.pos)) * params.h;
        let moved = point - before - surface;
        let slide = moved - s.normal * dot(moved, s.normal);
        let slide_len = length(slide);
        var shift = s.normal * s.depth;
        if (slide_len > TINY) {
            shift -= slide * (min(params.friction * s.depth, slide_len) / slide_len);
        }
        for (var i = 0u; i < 3u; i++) {
            let wi = w[i] * s.weights[i];
            if (wi <= 0.0) {
                continue;
            }
            add_push(t[i], shift * (wi / sum));
            add_count(t[i]);
        }
    }
}

// ---------------------------------------------------------------- meshes

// A hull's or a mesh's words (`cloth_gpu_shapes.rs`): counts, then where
// its points, planes, edges and triangles start in `data`.
struct Hull {
    points: u32,
    faces: u32,
    edges: u32,
    tris: u32,
    o_points: u32,
    o_planes: u32,
    o_edges: u32,
    o_tris: u32,
}

fn hull_at(shape: u32) -> Hull {
    let base = params.o_shapes + shape;
    let points = data[base];
    let faces = data[base + 1u];
    let edges = data[base + 2u];
    let o_points = base + 4u;
    let o_planes = o_points + 3u * points;
    let o_edges = o_planes + 4u * faces;
    let o_tris = o_edges + 3u * edges;
    return Hull(points, faces, edges, data[base + 3u], o_points, o_planes, o_edges, o_tris);
}

fn hull_corner(h: Hull, t: u32, k: u32) -> vec3<f32> {
    return word_v3(h.o_tris + 9u * t + 3u * k);
}

// The nearest place on the shape's triangles to `p`.
fn nearest_on_mesh(h: Hull, p: vec3<f32>) -> vec3<f32> {
    var best = 3.4e38;
    var near = p;
    for (var t = 0u; t < h.tris; t++) {
        let a = hull_corner(h, t, 0u);
        let b = hull_corner(h, t, 1u);
        let c = hull_corner(h, t, 2u);
        let w = closest_on_triangle(p, a, b, c);
        let q = a * w.x + b * w.y + c * w.z;
        let d = dot(p - q, p - q);
        if (d < best) {
            best = d;
            near = q;
        }
    }
    return near;
}

// As parry projects a point on a convex shape (not solid): inside, onto
// the nearest face's plane; outside, onto the nearest place on it.
fn project_hull(h: Hull, p: vec3<f32>) -> Projection {
    var most = -3.4e38;
    var normal = vec3<f32>(0.0);
    for (var f = 0u; f < h.faces; f++) {
        let at = h.o_planes + 4u * f;
        let n = word_v3(at);
        let out = dot(n, p) - word_f(at + 3u);
        if (out > most) {
            most = out;
            normal = n;
        }
    }
    if (h.faces > 0u && most <= 0.0) {
        return Projection(p - normal * most, true);
    }
    return Projection(nearest_on_mesh(h, p), false);
}

fn part_at(shape: u32, k: u32) -> Hull {
    return hull_at(data[params.o_shapes + shape + 4u + k]);
}

// A decomposition: the projection on its nearest part, as parry has it.
fn project_parts(shape: u32, p: vec3<f32>) -> Projection {
    let parts = data[params.o_shapes + shape];
    var best = 3.4e38;
    var out = Projection(p, false);
    for (var k = 0u; k < parts; k++) {
        let proj = project_hull(part_at(shape, k), p);
        let d = length(proj.point - p);
        if (d < best) {
            best = d;
            out = proj;
        }
    }
    return out;
}

// The hull's extent along `axis`.
fn hull_extent(h: Hull, axis: vec3<f32>) -> vec2<f32> {
    var lo = 3.4e38;
    var hi = -3.4e38;
    for (var v = 0u; v < h.points; v++) {
        let d = dot(word_v3(h.o_points + 3u * v), axis);
        lo = min(lo, d);
        hi = max(hi, d);
    }
    return vec2<f32>(lo, hi);
}

fn hull_axis(best: Sat, along: vec3<f32>, h: Hull, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Sat {
    let l = length(along);
    if (l <= 1.0e-6) {
        return best;
    }
    let axis = along / l;
    let e = hull_extent(h, axis);
    return sat_axis(best, axis, a, b, c, e.x, e.y);
}

// A triangle against a hull by separating axes: the triangle's normal,
// the hull's faces' normals, and each edge of one across each of the other.
fn hull_sat(h: Hull, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Sat {
    var best = hull_axis(no_sat(), cross(b - a, c - a), h, a, b, c);
    for (var f = 0u; f < h.faces; f++) {
        best = hull_axis(best, word_v3(h.o_planes + 4u * f), h, a, b, c);
    }
    let sides = array<vec3<f32>, 3>(b - a, c - b, a - c);
    for (var e = 0u; e < h.edges; e++) {
        let d = word_v3(h.o_edges + 3u * e);
        for (var i = 0u; i < 3u; i++) {
            best = hull_axis(best, cross(sides[i], d), h, a, b, c);
        }
    }
    return best;
}

// A decomposition: its part the triangle is deepest in (least apart), as
// parry picks among a composite shape's contacts.
fn parts_sat(shape: u32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Sat {
    let parts = data[params.o_shapes + shape];
    var best = Sat(3.4e38, vec3<f32>(0.0), 1.0);
    for (var k = 0u; k < parts; k++) {
        let s = hull_sat(part_at(shape, k), a, b, c);
        if (s.apart < best.apart && any(s.axis != vec3<f32>(0.0))) {
            best = s;
        }
    }
    return best;
}

fn tri_axis(best: Sat, along: vec3<f32>, p: array<vec3<f32>, 3>, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Sat {
    let l = length(along);
    if (l <= 1.0e-6) {
        return best;
    }
    let axis = along / l;
    let d = vec3<f32>(dot(p[0], axis), dot(p[1], axis), dot(p[2], axis));
    return sat_axis(best, axis, a, b, c, min(min(d.x, d.y), d.z), max(max(d.x, d.y), d.z));
}

// A triangle against a mesh: of the mesh's triangles near it, the one it
// is deepest in (least apart), each by 11 separating axes.
fn mesh_sat(h: Hull, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> Sat {
    let r = params.thickness;
    let lo = min(min(a, b), c) - vec3<f32>(r);
    let hi = max(max(a, b), c) + vec3<f32>(r);
    let sides = array<vec3<f32>, 3>(b - a, c - b, a - c);
    let normal = cross(sides[0], sides[1]);
    var best = Sat(3.4e38, vec3<f32>(0.0), 1.0);
    for (var t = 0u; t < h.tris; t++) {
        let p = array<vec3<f32>, 3>(hull_corner(h, t, 0u), hull_corner(h, t, 1u), hull_corner(h, t, 2u));
        if (any(min(min(p[0], p[1]), p[2]) > hi) || any(max(max(p[0], p[1]), p[2]) < lo)) {
            continue;
        }
        let edges = array<vec3<f32>, 3>(p[1] - p[0], p[2] - p[1], p[0] - p[2]);
        var s = tri_axis(no_sat(), normal, p, a, b, c);
        s = tri_axis(s, cross(edges[0], edges[1]), p, a, b, c);
        for (var i = 0u; i < 3u; i++) {
            for (var j = 0u; j < 3u; j++) {
                s = tri_axis(s, cross(sides[i], edges[j]), p, a, b, c);
            }
        }
        if (s.apart < best.apart && any(s.axis != vec3<f32>(0.0))) {
            best = s;
        }
    }
    return best;
}

@compute @workgroup_size(64)
fn velocity(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let v = (pos(i) - prev_of(i)) / params.h;
    put(V, i, vec4<f32>(v, at(V, i).w));
}

// ---------------------------------------------------------------- VBD

// A spring: the other point, rest length, stiffness, 1 if it is an edge.
fn spring(s: u32) -> vec4<f32> {
    let base = params.o_springs + 4u * s;
    return vec4<f32>(bitcast<f32>(data[base]), word_f(base + 1u), word_f(base + 2u), bitcast<f32>(data[base + 3u]));
}

fn other(s: u32) -> u32 {
    return data[params.o_springs + 4u * s];
}

fn outer(u: vec3<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(u * u.x, u * u.y, u * u.z);
}

fn energy_at(i: u32, p: vec3<f32>, inertia: f32, y: vec3<f32>, plane: vec4<f32>, k_contact: f32) -> f32 {
    let d = p - y;
    var e = 0.5 * inertia * dot(d, d);
    if (any(plane.xyz != vec3<f32>(0.0))) {
        let gap = min(dot(plane.xyz, p) - plane.w, 0.0);
        e += 0.5 * k_contact * gap * gap;
    }
    let lo_s = data[params.o_spring_start + i];
    let hi_s = data[params.o_spring_start + i + 1u];
    for (var s = lo_s; s < hi_s; s++) {
        let base = params.o_springs + 4u * s;
        let j = data[base];
        let stretch = length(p - pos(j)) - word_f(base + 1u);
        e += 0.5 * word_f(base + 2u) * stretch * stretch;
    }
    return e;
}

// One point of a colour: a Newton step on its block, bounded and
// backtracked as `cloth_vbd::descend` does it.
@compute @workgroup_size(64)
fn vbd(@builtin(global_invocation_id) id: vec3<u32>) {
    let t = index(id);
    if (t >= job.count) {
        return;
    }
    let i = data[params.o_order + job.first + t];
    let x4 = at(X, i);
    if (x4.w <= 0.0) {
        return;
    }
    let xi = x4.xyz;
    let inertia = at(V, i).w / (params.h * params.h);
    let y = at(PRED, i).xyz;
    let plane = at(PLANE, i);
    let k_contact = inertia * CONTACT;
    var force = (y - xi) * inertia;
    var hessian = mat3x3<f32>(vec3<f32>(inertia, 0.0, 0.0), vec3<f32>(0.0, inertia, 0.0), vec3<f32>(0.0, 0.0, inertia));
    let d0 = xi - y;
    var before = 0.5 * inertia * dot(d0, d0);
    if (any(plane.xyz != vec3<f32>(0.0))) {
        let gap = dot(plane.xyz, xi) - plane.w;
        if (gap < 0.0) {
            force -= plane.xyz * (k_contact * gap);
            hessian += outer(plane.xyz) * k_contact;
        }
        let g = min(gap, 0.0);
        before += 0.5 * k_contact * g * g;
    }
    let lo_s = data[params.o_spring_start + i];
    let hi_s = data[params.o_spring_start + i + 1u];
    let eye = mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
    for (var s = lo_s; s < hi_s; s++) {
        let base = params.o_springs + 4u * s;
        let j = data[base];
        let rest = word_f(base + 1u);
        let k = word_f(base + 2u);
        let d = xi - pos(j);
        let len = length(d);
        let stretch = len - rest;
        before += 0.5 * k * stretch * stretch;
        if (len <= TINY) {
            continue;
        }
        let u = d / len;
        force -= u * (k * stretch);
        let along = outer(u);
        let across = max(1.0 - rest / len, 0.0);
        hessian += (along + (eye - along) * across) * k;
    }
    let det = determinant(hessian);
    if (abs(det) <= SINGULAR) {
        return;
    }
    // The inverse by cofactors.
    let a = hessian[0];
    let b = hessian[1];
    let c = hessian[2];
    let r0 = cross(b, c);
    let r1 = cross(c, a);
    let r2 = cross(a, b);
    // The cofactor rows of the inverse, built as columns: transposed back.
    let inv_t = mat3x3<f32>(r0, r1, r2) * (1.0 / det);
    var newton = transpose(inv_t) * force;
    let reach = word_f(params.o_reach + i);
    let nl = length(newton);
    if (nl > reach) {
        newton = newton * (reach / nl);
    }
    var scale = 1.0;
    for (var tries = 0u; tries < BACKTRACKS; tries++) {
        let tried = xi + newton * scale;
        if (energy_at(i, tried, inertia, y, plane, k_contact) <= before) {
            put(X, i, vec4<f32>(tried, x4.w));
            return;
        }
        scale *= 0.5;
    }
}

// ---------------------------------------------------------------- grid

fn counts_at() -> u32 { return 0u; }
fn starts_at() -> u32 { return params.table; }
fn cursors_at() -> u32 { return 2u * params.table; }
fn blocks_at() -> u32 { return 3u * params.table; }
fn flag_at() -> u32 { return 3u * params.table + params.table / BLOCK + 1u; }
fn entries_at() -> u32 { return flag_at() + 4u; }

fn bucket(c: vec3<i32>) -> u32 {
    let h = (c.x * 92837111) ^ (c.y * 689287499) ^ (c.z * 283923481);
    return bitcast<u32>(h) & (params.table - 1u);
}

fn cell_of(p: vec3<f32>, size: f32) -> vec3<i32> {
    return vec3<i32>(floor(p / size));
}

fn overflow() {
    atomicOr(&grid[flag_at()], FLAG_OVERFLOW);
}

// Counts (`scatter` false) or files (true) an element under every cell
// its box covers.
fn insert(e: u32, lo: vec3<f32>, hi: vec3<f32>, size: f32, scatter: bool) {
    let clo = cell_of(lo, size);
    let chi = cell_of(hi, size);
    let span = chi - clo + vec3<i32>(1);
    if (span.x * span.y * span.z > MAX_CELLS) {
        overflow();
        return;
    }
    for (var i = clo.x; i <= chi.x; i++) {
        for (var j = clo.y; j <= chi.y; j++) {
            for (var k = clo.z; k <= chi.z; k++) {
                let c = vec3<i32>(i, j, k);
                let b = bucket(c);
                if (!scatter) {
                    atomicAdd(&grid[counts_at() + b], 1u);
                } else {
                    let slot = atomicAdd(&grid[cursors_at() + b], 1u);
                    let e_at = atomicLoad(&grid[starts_at() + b]) + slot;
                    if (e_at >= params.capacity) {
                        overflow();
                        continue;
                    }
                    let w = entries_at() + 4u * e_at;
                    atomicStore(&grid[w], e);
                    atomicStore(&grid[w + 1u], bitcast<u32>(i));
                    atomicStore(&grid[w + 2u], bitcast<u32>(j));
                    atomicStore(&grid[w + 3u], bitcast<u32>(k));
                }
            }
        }
    }
}

// Prefix sums of the counts, in blocks of BLOCK buckets.
@compute @workgroup_size(64)
fn scan_blocks(@builtin(global_invocation_id) id: vec3<u32>) {
    let b = index(id);
    let blocks = params.table / BLOCK + 1u;
    if (b >= blocks) {
        return;
    }
    var sum = 0u;
    let end = min((b + 1u) * BLOCK, params.table);
    for (var i = b * BLOCK; i < end; i++) {
        sum += atomicLoad(&grid[counts_at() + i]);
    }
    atomicStore(&grid[blocks_at() + b], sum);
}

@compute @workgroup_size(1)
fn scan_top() {
    let blocks = params.table / BLOCK + 1u;
    var run = 0u;
    for (var b = 0u; b < blocks; b++) {
        let s = atomicLoad(&grid[blocks_at() + b]);
        atomicStore(&grid[blocks_at() + b], run);
        run += s;
    }
}

@compute @workgroup_size(64)
fn scan_down(@builtin(global_invocation_id) id: vec3<u32>) {
    let b = index(id);
    let blocks = params.table / BLOCK + 1u;
    if (b >= blocks) {
        return;
    }
    var run = atomicLoad(&grid[blocks_at() + b]);
    let end = min((b + 1u) * BLOCK, params.table);
    for (var i = b * BLOCK; i < end; i++) {
        atomicStore(&grid[starts_at() + i], run);
        atomicStore(&grid[cursors_at() + i], 0u);
        run += atomicLoad(&grid[counts_at() + i]);
    }
}

// Where the entries of cell `c`'s bucket start and how many there are;
// the bucket may hold other cells' entries too (`entry` tells them apart).
fn bucket_from(c: vec3<i32>) -> u32 {
    return atomicLoad(&grid[starts_at() + bucket(c)]);
}

fn bucket_count(c: vec3<i32>) -> u32 {
    return atomicLoad(&grid[counts_at() + bucket(c)]);
}

// The element at entry `s` if it was filed under cell `c`, else NONE.
fn entry(s: u32, c: vec3<i32>) -> u32 {
    let w = entries_at() + 4u * s;
    let cell = vec3<i32>(
        bitcast<i32>(atomicLoad(&grid[w + 1u])),
        bitcast<i32>(atomicLoad(&grid[w + 2u])),
        bitcast<i32>(atomicLoad(&grid[w + 3u])),
    );
    if (any(cell != c)) {
        return NONE;
    }
    return atomicLoad(&grid[w]);
}

const NONE: u32 = 0xffffffffu;

// ---------------------------------------------------------------- sums

fn fixed(v: f32) -> i32 {
    return i32(round(clamp(v, -127.0, 127.0) * FIXED));
}

fn add_push(i: u32, d: vec3<f32>) {
    atomicAdd(&acc[8u * i], fixed(d.x));
    atomicAdd(&acc[8u * i + 1u], fixed(d.y));
    atomicAdd(&acc[8u * i + 2u], fixed(d.z));
}

fn add_still(i: u32, d: vec3<f32>) {
    atomicAdd(&acc[8u * i + 4u], fixed(d.x));
    atomicAdd(&acc[8u * i + 5u], fixed(d.y));
    atomicAdd(&acc[8u * i + 6u], fixed(d.z));
}

fn add_count(i: u32) {
    atomicAdd(&acc[8u * i + 3u], 1);
}

fn take(i: u32, k: u32) -> f32 {
    return f32(atomicExchange(&acc[8u * i + k], 0)) / FIXED;
}

// ---------------------------------------------------------------- points

// Points closer than twice the thickness that share no edge push apart,
// each point summing its own pushes (`self_collide`).
@compute @workgroup_size(64)
fn bin_points(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let p = pos(i);
    insert(i, p, p, params.gap, false);
}

@compute @workgroup_size(64)
fn file_points(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let p = pos(i);
    insert(i, p, p, params.gap, true);
}

fn shares_edge(a: u32, b: u32) -> bool {
    let lo_s = data[params.o_spring_start + a];
    let hi_s = data[params.o_spring_start + a + 1u];
    for (var s = lo_s; s < hi_s; s++) {
        let base = params.o_springs + 4u * s;
        if (data[base] == b && data[base + 3u] != 0u) {
            return true;
        }
    }
    return false;
}

fn rest_of(i: u32) -> vec4<f32> {
    let base = params.o_rest + 4u * i;
    return vec4<f32>(word_f(base), word_f(base + 1u), word_f(base + 2u), bitcast<f32>(data[base + 3u]));
}

fn piece(i: u32) -> u32 {
    return data[params.o_rest + 4u * i + 3u];
}

@compute @workgroup_size(64)
fn point_pairs(@builtin(global_invocation_id) id: vec3<u32>) {
    let a = index(id);
    if (a >= params.n) {
        return;
    }
    let wa = inv_mass(a);
    var push = vec3<f32>(0.0);
    var count = 0u;
    let cell = params.gap;
    let xa = pos(a);
    let home = cell_of(xa, cell);
    let ra = rest_of(a);
    for (var dx = -1; dx <= 1; dx++) {
        for (var dy = -1; dy <= 1; dy++) {
            for (var dz = -1; dz <= 1; dz++) {
                let c = home + vec3<i32>(dx, dy, dz);
                let lo_s = bucket_from(c);
                let hi_s = lo_s + bucket_count(c);
                for (var s = lo_s; s < hi_s; s++) {
                    let b = entry(s, c);
                    if (b == NONE || b == a) {
                        continue;
                    }
                    let rb = rest_of(b);
                    if (piece(a) == piece(b) && length(ra.xyz - rb.xyz) < cell) {
                        continue;
                    }
                    if (shares_edge(a, b)) {
                        continue;
                    }
                    let wb = inv_mass(b);
                    let ws = wa + wb;
                    if (ws <= TINY) {
                        continue;
                    }
                    let d = xa - pos(b);
                    let dist = length(d);
                    if (dist < cell && dist > TINY) {
                        push += d / dist * (cell - dist) * (wa / ws);
                        count += 1u;
                    }
                }
            }
        }
    }
    put(SCRATCH, a, vec4<f32>(push, f32(count)));
}

@compute @workgroup_size(64)
fn apply_points(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let s = at(SCRATCH, i);
    if (s.w > 0.0) {
        let x = at(X, i);
        put(X, i, vec4<f32>(x.xyz + s.xyz / s.w, x.w));
    }
}

// ---------------------------------------------------------------- surfaces

fn swept_lo(i: u32) -> vec3<f32> {
    return min(pos(i), prev_of(i));
}

fn swept_hi(i: u32) -> vec3<f32> {
    return max(pos(i), prev_of(i));
}

fn tri(t: u32) -> vec3<u32> {
    let base = params.o_tris + 4u * t;
    return vec3<u32>(data[base], data[base + 1u], data[base + 2u]);
}

fn edge(e: u32) -> vec2<u32> {
    let base = params.o_edges + 4u * e;
    return vec2<u32>(data[base], data[base + 1u]);
}

// Where the springs' solve left the points, for friction under load.
@compute @workgroup_size(64)
fn solved(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    put(SOLVED, i, at(X, i));
}

// Marks the surface passes' start (for the "still" share) and clears it.
@compute @workgroup_size(64)
fn surfaces_begin(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    put(BEFORE, i, at(X, i));
    put(STILL, i, vec4<f32>(0.0));
}

@compute @workgroup_size(64)
fn bin_paths(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let pad = vec3<f32>(0.5 * params.gap);
    insert(i, swept_lo(i) - pad, swept_hi(i) + pad, params.surf_cell, false);
}

@compute @workgroup_size(64)
fn file_paths(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let pad = vec3<f32>(0.5 * params.gap);
    insert(i, swept_lo(i) - pad, swept_hi(i) + pad, params.surf_cell, true);
}

fn edge_lo(e: u32) -> vec3<f32> {
    let p = edge(e);
    return min(swept_lo(p.x), swept_lo(p.y)) - vec3<f32>(0.5 * params.gap);
}

fn edge_hi(e: u32) -> vec3<f32> {
    let p = edge(e);
    return max(swept_hi(p.x), swept_hi(p.y)) + vec3<f32>(0.5 * params.gap);
}

@compute @workgroup_size(64)
fn bin_edges(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = index(id);
    if (e >= params.edges) {
        return;
    }
    insert(e, edge_lo(e), edge_hi(e), params.surf_cell, false);
}

@compute @workgroup_size(64)
fn file_edges(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = index(id);
    if (e >= params.edges) {
        return;
    }
    insert(e, edge_lo(e), edge_hi(e), params.surf_cell, true);
}

fn closest_on_triangle(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> vec3<f32> {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if (d1 <= 0.0 && d2 <= 0.0) {
        return vec3<f32>(1.0, 0.0, 0.0);
    }
    let bp = p - b;
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if (d3 >= 0.0 && d4 <= d3) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if (vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0) {
        let v = d1 / (d1 - d3);
        return vec3<f32>(1.0 - v, v, 0.0);
    }
    let cp = p - c;
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if (d6 >= 0.0 && d5 <= d6) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if (vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0) {
        let w = d2 / (d2 - d6);
        return vec3<f32>(1.0 - w, 0.0, w);
    }
    let va = d3 * d6 - d5 * d4;
    if (va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0) {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return vec3<f32>(0.0, 1.0 - w, w);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    return vec3<f32>(1.0 - v - w, v, w);
}

fn closest_on_segments(p0: vec3<f32>, p1: vec3<f32>, q0: vec3<f32>, q1: vec3<f32>) -> vec2<f32> {
    let d1 = p1 - p0;
    let d2 = q1 - q0;
    let r = p0 - q0;
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    if (a <= TINY && e <= TINY) {
        return vec2<f32>(0.0, 0.0);
    }
    if (a <= TINY) {
        return vec2<f32>(0.0, clamp(f / e, 0.0, 1.0));
    }
    let c = dot(d1, r);
    if (e <= TINY) {
        return vec2<f32>(clamp(-c / a, 0.0, 1.0), 0.0);
    }
    let b = dot(d1, d2);
    let denom = a * e - b * b;
    var s = 0.0;
    if (denom > TINY) {
        s = clamp((b * f - c * e) / denom, 0.0, 1.0);
    }
    var t = (b * s + f) / e;
    if (t < 0.0) {
        t = 0.0;
        s = clamp(-c / a, 0.0, 1.0);
    } else if (t > 1.0) {
        t = 1.0;
        s = clamp((b - c) / a, 0.0, 1.0);
    }
    return vec2<f32>(s, t);
}

// One contact on four points `ids` with gradient weights `k`: held apart
// by `depth` along `n`, the share undoing an old overlap gathered as
// still, and friction on their slide (`separate`, `hold_still`, `rub`).
fn contact(ids: vec4<u32>, k: vec4<f32>, n: vec3<f32>, depth: f32, before: f32) {
    var w = vec4<f32>(inv_mass(ids.x), inv_mass(ids.y), inv_mass(ids.z), inv_mass(ids.w));
    let sum = dot(w * k, k);
    if (sum <= TINY) {
        return;
    }
    let lambda = depth / sum;
    let overlap = clamp(params.gap - before, 0.0, depth);
    let held = overlap / sum;
    // Friction from the slide this substep across `n`.
    var slid = vec3<f32>(0.0);
    for (var c = 0u; c < 4u; c++) {
        slid += (pos(ids[c]) - prev_of(ids[c])) * k[c];
    }
    let slide = slid - n * dot(n, slid);
    let len = length(slide);
    var rub = vec3<f32>(0.0);
    if (params.friction > 0.0 && len > TINY) {
        let stop = min(params.friction * depth, len);
        rub = -slide / len * (stop / sum);
    }
    for (var c = 0u; c < 4u; c++) {
        if (w[c] <= 0.0 || k[c] == 0.0) {
            continue;
        }
        let i = ids[c];
        let share = k[c] * w[c];
        add_push(i, n * (lambda * share) + rub * share);
        if (held > 0.0) {
            add_still(i, n * (held * share));
        }
        add_count(i);
    }
}

fn point_triangle(p: u32, t: vec3<u32>) {
    let xp = pos(p);
    let a = pos(t.x);
    let b = pos(t.y);
    let cc = pos(t.z);
    let w = closest_on_triangle(xp, a, b, cc);
    let q = a * w.x + b * w.y + cc * w.z;
    let now = xp - q;
    let normal = cross(b - a, cc - a);
    if (length(normal) <= TINY) {
        return;
    }
    let pa = prev_of(t.x);
    let pb = prev_of(t.y);
    let pc = prev_of(t.z);
    let start = prev_of(p) - (pa * w.x + pb * w.y + pc * w.z);
    let before_side = dot(cross(pb - pa, pc - pa), start);
    var facing = dot(normal, now);
    if (abs(before_side) > TINY) {
        facing = before_side;
    }
    let inside = w.x > TINY && w.y > TINY && w.z > TINY;
    // Off the face, held apart along the line between them, as edges are.
    var n: vec3<f32>;
    if (!inside) {
        if (length(start) > TINY) {
            n = normalize(start);
        } else if (length(now) > TINY) {
            n = normalize(now);
        } else {
            return;
        }
    } else {
        n = normalize(normal) * select(-1.0, 1.0, facing >= 0.0);
    }
    let along = dot(n, now);
    if (along >= params.gap) {
        return;
    }
    let travel = length(xp - prev_of(p)) + length(q - (pa * w.x + pb * w.y + pc * w.z));
    let crossed = along < 0.0 && inside && length(now) <= travel + params.gap;
    if (length(now) >= params.gap && !crossed) {
        return;
    }
    let rp = rest_of(p).xyz;
    let ra = rest_of(t.x).xyz;
    let rb = rest_of(t.y).xyz;
    let rc = rest_of(t.z).xyz;
    let joined = piece(p) == piece(t.x);
    let rw = closest_on_triangle(rp, ra, rb, rc);
    let near = ra * rw.x + rb * rw.y + rc * rw.z;
    if (joined && length(rp - near) < params.gap) {
        return;
    }
    let ids = vec4<u32>(p, t.x, t.y, t.z);
    let k = vec4<f32>(1.0, -w.x, -w.y, -w.z);
    contact(ids, k, n, params.gap - along, dot(n, start));
}

fn box_cell_lo(lo_a: vec3<f32>, lo_b: vec3<f32>) -> vec3<i32> {
    return cell_of(max(lo_a, lo_b), params.surf_cell);
}

// Per triangle, the points whose paths come near it; each pair is taken
// once, in the cell holding the low corner of where their boxes overlap.
@compute @workgroup_size(64)
fn triangle_pairs(@builtin(global_invocation_id) id: vec3<u32>) {
    let ti = index(id);
    if (ti >= params.tris) {
        return;
    }
    let t = tri(ti);
    let pad = vec3<f32>(0.5 * params.gap);
    let lo = min(min(swept_lo(t.x), swept_lo(t.y)), swept_lo(t.z)) - pad;
    let hi = max(max(swept_hi(t.x), swept_hi(t.y)), swept_hi(t.z)) + pad;
    let clo = cell_of(lo, params.surf_cell);
    let chi = cell_of(hi, params.surf_cell);
    let span = chi - clo + vec3<i32>(1);
    if (span.x * span.y * span.z > MAX_CELLS) {
        overflow();
        return;
    }
    for (var i = clo.x; i <= chi.x; i++) {
        for (var j = clo.y; j <= chi.y; j++) {
            for (var kk = clo.z; kk <= chi.z; kk++) {
                let c = vec3<i32>(i, j, kk);
                let lo_s = bucket_from(c);
                let hi_s = lo_s + bucket_count(c);
                for (var s = lo_s; s < hi_s; s++) {
                    let p = entry(s, c);
                    if (p == NONE || p == t.x || p == t.y || p == t.z) {
                        continue;
                    }
                    let plo = swept_lo(p) - pad;
                    let phi = swept_hi(p) + pad;
                    if (any(max(lo, plo) > min(hi, phi))) {
                        continue;
                    }
                    if (any(box_cell_lo(lo, plo) != c)) {
                        continue;
                    }
                    point_triangle(p, t);
                }
            }
        }
    }
}

fn edge_edge(e: vec2<u32>, f: vec2<u32>) {
    let p0 = pos(e.x);
    let p1 = pos(e.y);
    let q0 = pos(f.x);
    let q1 = pos(f.y);
    let st = closest_on_segments(p0, p1, q0, q1);
    let now = mix(p0, p1, st.x) - mix(q0, q1, st.y);
    let start = mix(prev_of(e.x), prev_of(e.y), st.x) - mix(prev_of(f.x), prev_of(f.y), st.y);
    let travel = length(start - now);
    let crossed = dot(start, now) < 0.0 && length(now) <= travel + params.gap;
    if (length(now) >= params.gap && !crossed) {
        return;
    }
    var n: vec3<f32>;
    if (length(start) > TINY) {
        n = normalize(start);
    } else if (length(now) > TINY) {
        n = normalize(now);
    } else {
        return;
    }
    let along = dot(n, now);
    if (along >= params.gap) {
        return;
    }
    let r0 = rest_of(e.x).xyz;
    let r1 = rest_of(e.y).xyz;
    let r2 = rest_of(f.x).xyz;
    let r3 = rest_of(f.y).xyz;
    let rst = closest_on_segments(r0, r1, r2, r3);
    let joined = piece(e.x) == piece(f.x);
    if (joined && length(mix(r0, r1, rst.x) - mix(r2, r3, rst.y)) < params.gap) {
        return;
    }
    let ids = vec4<u32>(e.x, e.y, f.x, f.y);
    let k = vec4<f32>(1.0 - st.x, st.x, -(1.0 - st.y), -st.y);
    contact(ids, k, n, params.gap - along, dot(n, start));
}

@compute @workgroup_size(64)
fn edge_pairs(@builtin(global_invocation_id) id: vec3<u32>) {
    let ei = index(id);
    if (ei >= params.edges) {
        return;
    }
    let e = edge(ei);
    let lo = edge_lo(ei);
    let hi = edge_hi(ei);
    let clo = cell_of(lo, params.surf_cell);
    let chi = cell_of(hi, params.surf_cell);
    let span = chi - clo + vec3<i32>(1);
    if (span.x * span.y * span.z > MAX_CELLS) {
        overflow();
        return;
    }
    for (var i = clo.x; i <= chi.x; i++) {
        for (var j = clo.y; j <= chi.y; j++) {
            for (var kk = clo.z; kk <= chi.z; kk++) {
                let c = vec3<i32>(i, j, kk);
                let lo_s = bucket_from(c);
                let hi_s = lo_s + bucket_count(c);
                for (var s = lo_s; s < hi_s; s++) {
                    let fi = entry(s, c);
                    if (fi == NONE || fi <= ei) {
                        continue;
                    }
                    let f = edge(fi);
                    if (f.x == e.x || f.x == e.y || f.y == e.x || f.y == e.y) {
                        continue;
                    }
                    let flo = edge_lo(fi);
                    let fhi = edge_hi(fi);
                    if (any(max(lo, flo) > min(hi, fhi))) {
                        continue;
                    }
                    if (any(box_cell_lo(lo, flo) != c)) {
                        continue;
                    }
                    edge_edge(e, f);
                }
            }
        }
    }
}

// Each point moves by the mean of its pushes; the still share is kept
// for `surfaces_end`.
@compute @workgroup_size(64)
fn apply_surfaces(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let count = atomicExchange(&acc[8u * i + 3u], 0);
    let push = vec3<f32>(take(i, 0u), take(i, 1u), take(i, 2u));
    let still = vec3<f32>(take(i, 4u), take(i, 5u), take(i, 6u));
    if (count > 0) {
        let x = at(X, i);
        let m = 1.0 / f32(count);
        put(X, i, vec4<f32>(x.xyz + push * m, x.w));
        put(STILL, i, at(STILL, i) + vec4<f32>(still * m, 0.0));
    }
}

// The surface passes' moves that only undid an old overlap leave the
// velocity alone: the substep's start moves with them (`held_share`).
@compute @workgroup_size(64)
fn surfaces_end(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= params.n) {
        return;
    }
    let moved = pos(i) - at(BEFORE, i).xyz;
    let still = at(STILL, i).xyz;
    let len2 = dot(moved, moved);
    if (len2 <= 1.0e-20) {
        return;
    }
    let share = moved * clamp(dot(still, moved) / len2, 0.0, 1.0);
    let p = at(PREV, i);
    put(PREV, i, vec4<f32>(p.xyz + share, p.w));
}
