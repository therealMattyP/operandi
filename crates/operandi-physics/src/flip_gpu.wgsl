// The FLIP liquid's particle transfers on the graphics card (stage 10):
// particle to grid (FLIP and APIC), each face gathering from the
// particles in the voxels around it, and grid to particle with the
// particles' midpoint (RK2) hops. The same steps as `flip_grid.rs`,
// `flip_apic.rs` and `FlipWorld::move_particles`; bodies and walls stay
// on the CPU (`flip_gpu.rs`).
//
// The face velocities of the three axes sit one after another in one
// array (x faces, then y from `faces.y`, then z from `faces.z`).

const WORKGROUP: u32 = 64u;
const ROW_GROUPS: u32 = 65535u;
// Floats per particle going up: position, velocity, velocity gradient.
const IN_WORDS: u32 = 15u;
// Floats per particle coming back: position, velocity, gradient, and the
// low and high corners of the box its hops stayed in.
const OUT_WORDS: u32 = 21u;
// How far inside its outermost faces, in voxels, a clamped gradient
// sample sits (`flip_apic.rs`).
const EDGE: f32 = 1.0e-4;
const MAX_HOPS: u32 = 32u;
// The level set (`flip_level.rs`): how far a particle counts, how far
// past the surface it is worked out, in voxels, and the voxel flags.
const KERNEL_REACH: f32 = 2.0;
const SPAN: i32 = 2;
const FAR: f32 = 3.0;
const LEVEL_BAND: u32 = 1u;
const LEVEL_LIQUID: u32 = 2u;
const LEVEL_FILLED: u32 = 4u;

struct Params {
    n: vec3<u32>,
    count: u32,
    origin: vec3<f32>,
    dx: f32,
    h: f32,
    ratio: f32,
    cfl: f32,
    apic: u32,
    // The level set's closed walls (bit per wall, -X first) and radius
    // in voxels.
    closed: u32,
    radius: f32,
    // Where the y and z faces start.
    faces_y: u32,
    faces_z: u32,
    faces_total: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> particles: array<f32>;
// Where each voxel's particles start (one more entry than voxels, each
// offset past the starts), then the particles in voxel order.
@group(0) @binding(2) var<storage, read> cells: array<u32>;
// Per face its velocity (out of the sums, or the projected one going up).
@group(0) @binding(3) var<storage, read_write> vel: array<f32>;
// Per face whether a particle reached it.
@group(0) @binding(4) var<storage, read_write> known: array<u32>;
// The velocity before forces and pressure, per face.
@group(0) @binding(5) var<storage, read> old: array<f32>;
@group(0) @binding(6) var<storage, read_write> moved: array<f32>;

fn thread(id: vec3<u32>) -> u32 {
    return id.x + id.y * ROW_GROUPS * WORKGROUP;
}

fn face_size(axis: u32) -> vec3<u32> {
    var size = params.n;
    size[axis] = size[axis] + 1u;
    return size;
}

fn face_start(axis: u32) -> u32 {
    if (axis == 1u) {
        return params.faces_y;
    }
    if (axis == 2u) {
        return params.faces_z;
    }
    return 0u;
}

fn node_offset(axis: u32) -> vec3<f32> {
    var offset = vec3<f32>(0.5);
    offset[axis] = 0.0;
    return offset;
}

fn grid_point(p: vec3<f32>) -> vec3<f32> {
    return (p - params.origin) / params.dx;
}

fn position(i: u32) -> vec3<f32> {
    let b = i * IN_WORDS;
    return vec3<f32>(particles[b], particles[b + 1u], particles[b + 2u]);
}

fn velocity(i: u32) -> vec3<f32> {
    let b = i * IN_WORDS + 3u;
    return vec3<f32>(particles[b], particles[b + 1u], particles[b + 2u]);
}

fn gradient_row(i: u32, axis: u32) -> vec3<f32> {
    let b = i * IN_WORDS + 6u + 3u * axis;
    return vec3<f32>(particles[b], particles[b + 1u], particles[b + 2u]);
}

// ---- Particle to grid.

// The voxels a face's particles can be in: two along its axis, three
// across.
fn gather_range(axis: u32, at: u32, along: u32) -> vec2<i32> {
    if (axis == along) {
        return vec2<i32>(i32(at) - 1, i32(at));
    }
    return vec2<i32>(i32(at) - 1, i32(at) + 1);
}

// What particle i gives the face at `at` across `axis`: its weight and
// its weighted value, as `corners_of` with `spread` and `to_grid_affine`
// (zero weight when the face isn't one of its eight).
fn gift(i: u32, axis: u32, at: vec3<u32>) -> vec2<f32> {
    let g = grid_point(position(i));
    let x = g - node_offset(axis);
    let f = floor(x);
    let base = vec3<i32>(f);
    let frac = x - f;
    var weight = 1.0;
    var delta = vec3<f32>(0.0);
    for (var a = 0u; a < 3u; a++) {
        let up = i32(at[a]) - base[a];
        if (up != 0 && up != 1) {
            return vec2<f32>(0.0);
        }
        weight = weight * select(1.0 - frac[a], frac[a], up == 1);
        delta[a] = f32(up) - frac[a];
    }
    var value = velocity(i)[axis];
    if (params.apic != 0u) {
        let row = gradient_row(i, axis);
        let step = row.x * delta.x + row.y * delta.y + row.z * delta.z;
        value = value + step * params.dx;
    }
    return vec2<f32>(weight, weight * value);
}

// Each face's weighted mean velocity from the particles in the voxels
// around it (`cells`: each voxel's first entry, then the particles in
// voxel order), and whether it got any weight.
@compute @workgroup_size(64)
fn to_grid(@builtin(global_invocation_id) id: vec3<u32>) {
    let face = thread(id);
    if (face >= params.faces_total) {
        return;
    }
    var axis = 0u;
    var local = face;
    if (face >= params.faces_z) {
        axis = 2u;
        local = face - params.faces_z;
    } else if (face >= params.faces_y) {
        axis = 1u;
        local = face - params.faces_y;
    }
    let size = face_size(axis);
    let at = vec3<u32>(local % size.x, (local / size.x) % size.y, local / (size.x * size.y));
    let n = vec3<i32>(params.n);
    let rx = gather_range(axis, at.x, 0u);
    let ry = gather_range(axis, at.y, 1u);
    let rz = gather_range(axis, at.z, 2u);
    var weight = 0.0;
    var sum = 0.0;
    var reached = false;
    for (var k = max(rz.x, 0); k <= min(rz.y, n.z - 1); k++) {
        for (var j = max(ry.x, 0); j <= min(ry.y, n.y - 1); j++) {
            for (var i = max(rx.x, 0); i <= min(rx.y, n.x - 1); i++) {
                let c = u32(i + n.x * (j + n.y * k));
                for (var e = cells[c]; e < cells[c + 1u]; e++) {
                    let w = gift(cells[e], axis, at);
                    if (w.x > 0.0) {
                        weight = weight + w.x;
                        sum = sum + w.y;
                        reached = true;
                    }
                }
            }
        }
    }
    if (!reached || weight <= 0.0) {
        vel[face] = 0.0;
        known[face] = 0u;
        return;
    }
    vel[face] = sum / weight;
    known[face] = 1u;
}

// ---- Grid to particle.

fn read(field: u32, axis: u32, at: u32) -> f32 {
    let k = face_start(axis) + at;
    if (field == 0u) {
        return vel[k];
    }
    return old[k];
}

// A trilinear sample of the faces across `axis` at `g`, clamped to the
// grid, as `smoke_advect::sample` (`field` 0 the new velocity, 1 the old).
fn sample(field: u32, axis: u32, g: vec3<f32>) -> f32 {
    let size = face_size(axis);
    let offset = node_offset(axis);
    let stride = vec3<u32>(1u, size.x, size.x * size.y);
    var base = 0u;
    var step = vec3<u32>(0u);
    var frac = vec3<f32>(0.0);
    for (var a = 0u; a < 3u; a++) {
        let top = size[a] - 1u;
        let x = min(max(g[a] - offset[a], 0.0), f32(top));
        let i0 = min(u32(x), select(top - 1u, 0u, top == 0u));
        base = base + i0 * stride[a];
        step[a] = select(0u, stride[a], top > 0u);
        frac[a] = min(x - f32(i0), 1.0);
    }
    let c0 = read(field, axis, base);
    let c1 = read(field, axis, base + step.x);
    let c2 = read(field, axis, base + step.y);
    let c3 = read(field, axis, base + step.x + step.y);
    let c4 = read(field, axis, base + step.z);
    let c5 = read(field, axis, base + step.x + step.z);
    let c6 = read(field, axis, base + step.y + step.z);
    let c7 = read(field, axis, base + step.x + step.y + step.z);
    let x0 = c0 + (c1 - c0) * frac.x;
    let x1 = c2 + (c3 - c2) * frac.x;
    let x2 = c4 + (c5 - c4) * frac.x;
    let x3 = c6 + (c7 - c6) * frac.x;
    let y0 = x0 + (x1 - x0) * frac.y;
    let y1 = x2 + (x3 - x2) * frac.y;
    return y0 + (y1 - y0) * frac.z;
}

fn velocity_at(field: u32, g: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(sample(field, 0u, g), sample(field, 1u, g), sample(field, 2u, g));
}

// The gradient of the new velocity's component `axis` at `g`, 1/s, as
// `flip_apic::affine_at`.
fn gradient_at(axis: u32, g: vec3<f32>) -> vec3<f32> {
    let size = face_size(axis);
    let offset = node_offset(axis);
    var inside = vec3<bool>(true);
    var at = vec3<f32>(0.0);
    for (var b = 0u; b < 3u; b++) {
        let top = f32(size[b] - 1u);
        let x = g[b] - offset[b];
        inside[b] = top > 0.0 && x >= 0.0 && x < top;
        at[b] = clamp(x, 0.0, max(top - EDGE, 0.0)) + offset[b];
    }
    let x = at - offset;
    let f = floor(x);
    let base = vec3<i32>(f);
    let frac = x - f;
    var out = vec3<f32>(0.0);
    for (var corner = 0u; corner < 8u; corner++) {
        let up = vec3<bool>((corner & 1u) == 1u, ((corner >> 1u) & 1u) == 1u, ((corner >> 2u) & 1u) == 1u);
        var face = 0u;
        var stride = 1u;
        var ok = true;
        for (var a = 0u; a < 3u; a++) {
            let c = base[a] + select(0, 1, up[a]);
            if (c < 0 || c >= i32(size[a])) {
                ok = false;
                break;
            }
            face = face + u32(c) * stride;
            stride = stride * size[a];
        }
        if (!ok) {
            continue;
        }
        let factor = select(vec3<f32>(1.0) - frac, frac, up);
        let sign = select(vec3<f32>(-1.0), vec3<f32>(1.0), up);
        let gradient = vec3<f32>(
            sign.x * factor.y * factor.z,
            sign.y * factor.x * factor.z,
            sign.z * factor.x * factor.y,
        );
        let u = vel[face_start(axis) + face];
        for (var b = 0u; b < 3u; b++) {
            if (inside[b]) {
                out[b] = out[b] + gradient[b] * u;
            }
        }
    }
    return out / params.dx;
}

// Hops for a particle that moves `distance` metres in a step, none longer
// than `longest` (`hops_for`).
fn hops_for(distance: f32, longest: f32) -> u32 {
    if (longest <= 0.0 || distance <= longest) {
        return 1u;
    }
    let hops = ceil(distance / longest);
    if (hops < 1.0e9) {
        return clamp(u32(hops), 1u, MAX_HOPS);
    }
    return 1u;
}

@compute @workgroup_size(64)
fn to_particles(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = thread(id);
    if (i >= params.count) {
        return;
    }
    var p = position(i);
    let g = grid_point(p);
    let pic = velocity_at(0u, g);
    var v = pic;
    var c0 = vec3<f32>(0.0);
    var c1 = vec3<f32>(0.0);
    var c2 = vec3<f32>(0.0);
    if (params.apic != 0u) {
        c0 = gradient_at(0u, g);
        c1 = gradient_at(1u, g);
        c2 = gradient_at(2u, g);
    } else {
        let before = velocity_at(1u, g);
        let r = params.ratio;
        v = r * (velocity(i) + pic - before) + (1.0 - r) * pic;
    }
    let distance = sqrt(pic.x * pic.x + pic.y * pic.y + pic.z * pic.z) * params.h;
    let hops = hops_for(distance, params.cfl * params.dx);
    let hop = params.h / f32(hops);
    var lo = p;
    var hi = p;
    for (var n = 0u; n < hops; n++) {
        var k1 = pic;
        if (n > 0u) {
            k1 = velocity_at(0u, grid_point(p));
        }
        let mid = p + 0.5 * hop * k1;
        let k2 = velocity_at(0u, grid_point(mid));
        p = p + hop * k2;
        lo = min(lo, p);
        hi = max(hi, p);
    }
    let b = i * OUT_WORDS;
    let out = array<f32, 21>(
        p.x, p.y, p.z, v.x, v.y, v.z,
        c0.x, c0.y, c0.z, c1.x, c1.y, c1.z, c2.x, c2.y, c2.z,
        lo.x, lo.y, lo.z, hi.x, hi.y, hi.z,
    );
    for (var k = 0u; k < OUT_WORDS; k++) {
        moved[b + k] = out[k];
    }
}

// ---- The level set.

// The particles' weighted sum and weight around one voxel centre.
struct Average {
    weight: f32,
    mean: vec3<f32>,
}

fn add_point(acc: ptr<function, Average>, p: vec3<f32>, centre: vec3<f32>, reach: f32) {
    let e = p - centre;
    let s2 = (e.x * e.x + e.y * e.y + e.z * e.z) / (reach * reach);
    if (s2 < 1.0) {
        let o = 1.0 - s2;
        let w = o * o * o;
        (*acc).weight = (*acc).weight + w;
        (*acc).mean = (*acc).mean + w * p;
    }
}

// The point and its mirror images in the closed walls near the centre
// (each non-empty set of them, one wall per axis at most).
fn add_mirrored(acc: ptr<function, Average>, p: vec3<f32>, centre: vec3<f32>, reach: f32,
                walls: vec3<f32>, has: vec3<bool>) {
    add_point(acc, p, centre, reach);
    for (var f = 1u; f < 8u; f++) {
        var ok = true;
        var q = p;
        for (var a = 0u; a < 3u; a++) {
            if (((f >> a) & 1u) == 1u) {
                if (!has[a]) {
                    ok = false;
                } else {
                    q[a] = 2.0 * walls[a] - p[a];
                }
            }
        }
        if (ok) {
            add_point(acc, q, centre, reach);
        }
    }
}

// The averaged-position surface at each band voxel's centre, as
// `flip_level::raw_phi` (`known` holds the flags, `vel` gets the values).
@compute @workgroup_size(64)
fn level(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = thread(id);
    if (c >= params.faces_total) {
        return;
    }
    let dx = params.dx;
    let far = FAR * dx;
    let flags = known[c];
    if ((flags & LEVEL_BAND) == 0u) {
        vel[c] = select(far, -far, (flags & LEVEL_LIQUID) != 0u);
        return;
    }
    let n = params.n;
    let ijk = vec3<u32>(c % n.x, (c / n.x) % n.y, c / (n.x * n.y));
    let centre = params.origin + (vec3<f32>(ijk) + vec3<f32>(0.5)) * dx;
    let reach = KERNEL_REACH * dx;
    var walls = vec3<f32>(0.0);
    var has = vec3<bool>(false);
    for (var a = 0u; a < 3u; a++) {
        let lo = params.origin[a];
        let hi = lo + f32(n[a]) * dx;
        if (((params.closed >> (2u * a)) & 1u) == 1u && centre[a] - lo < reach) {
            walls[a] = lo;
            has[a] = true;
        } else if (((params.closed >> (2u * a + 1u)) & 1u) == 1u && hi - centre[a] < reach) {
            walls[a] = hi;
            has[a] = true;
        }
    }
    let lo = max(vec3<i32>(ijk) - vec3<i32>(SPAN), vec3<i32>(0));
    let hi = min(vec3<i32>(ijk) + vec3<i32>(SPAN), vec3<i32>(n) - vec3<i32>(1));
    var acc = Average(0.0, vec3<f32>(0.0));
    for (var k = lo.z; k <= hi.z; k++) {
        for (var j = lo.y; j <= hi.y; j++) {
            for (var i = lo.x; i <= hi.x; i++) {
                let m = u32(i) + n.x * (u32(j) + n.y * u32(k));
                for (var e = cells[m]; e < cells[m + 1u]; e++) {
                    add_mirrored(&acc, position(cells[e]), centre, reach, walls, has);
                }
                // A filled voxel stands in with eight points laid out 2x2x2.
                if ((known[m] & LEVEL_FILLED) != 0u) {
                    for (var sub = 0u; sub < 8u; sub++) {
                        let s = vec3<f32>(f32(sub & 1u), f32((sub >> 1u) & 1u), f32((sub >> 2u) & 1u));
                        let at = vec3<f32>(f32(i), f32(j), f32(k)) + vec3<f32>(0.25) + 0.5 * s;
                        add_mirrored(&acc, params.origin + at * dx, centre, reach, walls, has);
                    }
                }
            }
        }
    }
    if (acc.weight > 0.0) {
        let e = acc.mean / acc.weight - centre;
        let dist = sqrt(e.x * e.x + e.y * e.y + e.z * e.z);
        vel[c] = clamp(dist - params.radius * dx, -far, far);
    } else {
        vel[c] = far;
    }
}
