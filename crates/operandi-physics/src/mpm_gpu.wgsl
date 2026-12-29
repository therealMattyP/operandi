// Position-based MPM on the graphics card (`mpm_gpu.rs`): the same
// substep as `pb_substep` in `mpm_world.rs` with the constraints of
// `mpm_pb.rs`, adapted from EA SEED's pbmpm (BSD-3-Clause, see
// `mpm_pb.rs` and LICENSES/BSD-3-Clause-pbmpm.txt).
//
// Units on the card: a point's displacement `d` is in cells per substep
// (v·dt/dx), its deformation displacement `dd` is C·dt (no unit), grid
// offsets are in cells. P2G adds fixed-point integers, so the sums don't
// depend on the order threads run in: the same card and driver give the
// same result every time.

struct Params {
    dims: vec3<u32>,
    points: u32,
    origin: vec3<f32>,
    dx: f32,
    // A point's share of a cell (its mass on the grid).
    share: f32,
    // 0 liquid, 1 snow, 2 Drucker-Prager (sand, soil), 3 elastic.
    law: u32,
    friction: f32,
    // The share of a liquid's symmetric displacement viscosity takes.
    viscous: f32,
    // Gravity's displacement added each substep, cells.
    gravity: vec3<f32>,
    // Snow's critical compression and stretch; DP's alpha and cohesion.
    law_a: f32,
    law_b: f32,
    nodes: u32,
    // The adhesion: displacement (cells) taken off a node of unit mass
    // leaving a body it touches (`stick` in mpm_world.rs).
    grip: f32,
    // Snow's hardening (0 for the other laws).
    law_c: f32,
};

struct Step {
    contact_start: u32,
    contact_count: u32,
    pad0: u32,
    pad1: u32,
};

// A grid node next to up to two bodies: their outward normals with the
// node's signed distance from the surface in w (cells, negative inside)
// and the bodies' surface displacements there (cells per substep); a zero
// normal is none.
struct Contact {
    node: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
    n0: vec4<f32>,
    s0: vec4<f32>,
    n1: vec4<f32>,
    s1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> sub: Step;
// 28 floats a point: x (m) 0..3, d 3..6, dd 6..15, F 15..24, plastic 24.
@group(0) @binding(2) var<storage, read_write> pts: array<f32>;
// Four fixed-point integers a node: momentum x, y, z and mass.
@group(0) @binding(3) var<storage, read_write> sums: array<atomic<i32>>;
// Displacement (cells) and mass per node.
@group(0) @binding(4) var<storage, read_write> grid: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> contacts: array<Contact>;
// Per node, 1 + its contact's index this substep, or 0 for none.
@group(0) @binding(6) var<storage, read_write> lookup: array<u32>;

const STRIDE: u32 = 28u;
const FIXED: f32 = 1.0e7;
const ELASTIC_RELAXATION: f32 = 1.5;
const LIQUID_RELAXATION: f32 = 1.5;
const GRAIN_DAMPING: f32 = 0.01;
const MIN_LIQUID_J: f32 = 0.05;
const MAX_LIQUID_J: f32 = 5.0;
const MIN_SIGMA: f32 = 0.1;
// Grains squeezed further forget the rest (GRAIN_MIN_STRETCH in mpm_pb.rs).
const GRAIN_MIN_SIGMA: f32 = 0.6;
const MAX_SIGMA: f32 = 1.0e4;
const SNOW_JP_MIN: f32 = 0.6;
const SNOW_JP_MAX: f32 = 20.0;
const MIN_STRETCH: f32 = 1.0e-6;
const CONE_SCALE: f32 = 2.0;
const GRID_VOLUME_MIX: f32 = 0.1;
const WALL_CELLS: u32 = 2u;
const TINY: f32 = 1.0e-9;

fn point_index(id: vec3<u32>) -> u32 {
    // Dispatches are 2D when there are more than 65,535 groups of points.
    return id.x + id.y * 65535u * 64u;
}

fn load3(at: u32) -> vec3<f32> {
    return vec3<f32>(pts[at], pts[at + 1u], pts[at + 2u]);
}

fn store3(at: u32, v: vec3<f32>) {
    pts[at] = v.x;
    pts[at + 1u] = v.y;
    pts[at + 2u] = v.z;
}

fn load_m(at: u32) -> mat3x3<f32> {
    return mat3x3<f32>(load3(at), load3(at + 3u), load3(at + 6u));
}

fn store_m(at: u32, m: mat3x3<f32>) {
    store3(at, m[0]);
    store3(at + 3u, m[1]);
    store3(at + 6u, m[2]);
}

fn trace(m: mat3x3<f32>) -> f32 {
    return m[0].x + m[1].y + m[2].z;
}

fn diag(v: vec3<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(vec3<f32>(v.x, 0.0, 0.0), vec3<f32>(0.0, v.y, 0.0), vec3<f32>(0.0, 0.0, v.z));
}

fn ident() -> mat3x3<f32> {
    return diag(vec3<f32>(1.0));
}

// ---- 3×3 SVD: Jacobi eigenvectors of FᵀF, as `svd3` in mpm_material.rs.

struct Svd {
    u: mat3x3<f32>,
    s: vec3<f32>,
    v: mat3x3<f32>,
};

fn rotate_jacobi(a_in: mat3x3<f32>, v_in: mat3x3<f32>, p: u32, q: u32) -> array<mat3x3<f32>, 2> {
    var a = a_in;
    var v = v_in;
    let apq = a[q][p];
    if (apq == 0.0) {
        return array<mat3x3<f32>, 2>(a, v);
    }
    let theta = (a[q][q] - a[p][p]) / (2.0 * apq);
    let t = sign(theta) / (abs(theta) + sqrt(theta * theta + 1.0));
    let t2 = select(t, 1.0, theta == 0.0);
    let c = 1.0 / sqrt(t2 * t2 + 1.0);
    let s = t2 * c;
    // Columns p and q (A·J).
    let cp = a[p];
    let cq = a[q];
    a[p] = c * cp - s * cq;
    a[q] = s * cp + c * cq;
    // Rows p and q (Jᵀ·A).
    for (var k = 0u; k < 3u; k++) {
        let rp = a[k][p];
        let rq = a[k][q];
        a[k][p] = c * rp - s * rq;
        a[k][q] = s * rp + c * rq;
    }
    let vp = v[p];
    let vq = v[q];
    v[p] = c * vp - s * vq;
    v[q] = s * vp + c * vq;
    return array<mat3x3<f32>, 2>(a, v);
}

fn any_square_to(a: vec3<f32>) -> vec3<f32> {
    let other = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(a.x) < 0.9);
    return normalize(cross(a, other));
}

fn svd3(f: mat3x3<f32>) -> Svd {
    var a = transpose(f) * f;
    var v = ident();
    let scale = max(abs(a[0].x) + abs(a[1].y) + abs(a[2].z), 1.0e-30);
    for (var sweep = 0u; sweep < 8u; sweep++) {
        let off = a[1].x * a[1].x + a[2].x * a[2].x + a[2].y * a[2].y;
        if (off <= 1.0e-14 * scale * scale) {
            break;
        }
        var r = rotate_jacobi(a, v, 0u, 1u);
        r = rotate_jacobi(r[0], r[1], 0u, 2u);
        r = rotate_jacobi(r[0], r[1], 1u, 2u);
        a = r[0];
        v = r[1];
    }
    // Largest first.
    var vals = vec3<f32>(a[0].x, a[1].y, a[2].z);
    var cols = v;
    for (var i = 0u; i < 2u; i++) {
        for (var j = 0u; j < 2u - i; j++) {
            if (vals[j] < vals[j + 1u]) {
                let tv = vals[j];
                vals[j] = vals[j + 1u];
                vals[j + 1u] = tv;
                let tc = cols[j];
                cols[j] = cols[j + 1u];
                cols[j + 1u] = tc;
            }
        }
    }
    if (determinant(cols) < 0.0) {
        cols[2] = -cols[2];
    }
    let fv0 = f * cols[0];
    let fv1 = f * cols[1];
    let fv2 = f * cols[2];
    var u0 = vec3<f32>(1.0, 0.0, 0.0);
    if (length(fv0) > 1.0e-12) {
        u0 = normalize(fv0);
    }
    let rest = fv1 - dot(u0, fv1) * u0;
    var u1 = any_square_to(u0);
    if (length(rest) > 1.0e-12) {
        u1 = normalize(rest);
    }
    let u2 = cross(u0, u1);
    var res: Svd;
    res.u = mat3x3<f32>(u0, u1, u2);
    res.s = vec3<f32>(dot(u0, fv0), dot(u1, fv1), dot(u2, fv2));
    res.v = cols;
    return res;
}

// ---- The materials (mpm_pb.rs).

fn relax_toward(goal: mat3x3<f32>, f: mat3x3<f32>, d: mat3x3<f32>) -> mat3x3<f32> {
    let wanted = goal * inverse3(f) - ident();
    return d + (wanted - d) * ELASTIC_RELAXATION;
}

fn inverse3(m: mat3x3<f32>) -> mat3x3<f32> {
    let a = m[0];
    let b = m[1];
    let c = m[2];
    let r0 = cross(b, c);
    let r1 = cross(c, a);
    let r2 = cross(a, b);
    let inv_det = 1.0 / dot(r2, c);
    return transpose(mat3x3<f32>(r0, r1, r2)) * inv_det;
}

fn constrain(f: mat3x3<f32>, plastic: f32, d_in: mat3x3<f32>) -> mat3x3<f32> {
    var d = d_in;
    if (params.law == 0u) {
        d = d - (d + transpose(d)) * (0.5 * params.viscous);
        let alpha = (1.0 / plastic - trace(d) - 1.0) / 3.0;
        return d + diag(vec3<f32>(LIQUID_RELAXATION * alpha));
    }
    let trial = (ident() + d) * f;
    let svd = svd3(trial);
    if (params.law == 1u || params.law == 3u) {
        return relax_toward(svd.u * transpose(svd.v), f, d);
    }
    var s = svd.s;
    if (plastic == 1.0) {
        s = max(s, vec3<f32>(1.0));
    }
    d = relax_toward(svd.u * diag(s) * transpose(svd.v), f, d);
    return d - (d + transpose(d)) * (0.5 * GRAIN_DAMPING);
}

struct Settled {
    f: mat3x3<f32>,
    plastic: f32,
};

fn exp3(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(exp(v.x), exp(v.y), exp(v.z));
}

fn settle(f: mat3x3<f32>, plastic: f32, d: mat3x3<f32>) -> Settled {
    var res: Settled;
    if (params.law == 0u) {
        res.f = ident();
        res.plastic = clamp(plastic * (1.0 + trace(d)), MIN_LIQUID_J, MAX_LIQUID_J);
        return res;
    }
    let svd = svd3((ident() + d) * f);
    let smallest = select(MIN_SIGMA, GRAIN_MIN_SIGMA, params.law == 2u);
    var s = clamp(svd.s, vec3<f32>(smallest), vec3<f32>(MAX_SIGMA));
    var p = plastic;
    if (params.law == 1u) {
        // Packed snow's tensile strength doesn't harden (`snow_yield`).
        let packed = exp(params.law_c * (1.0 - clamp(plastic, SNOW_JP_MIN, SNOW_JP_MAX)));
        let stretch = params.law_b / max(packed, 1.0);
        let clamped = clamp(s, vec3<f32>(1.0 - params.law_a), vec3<f32>(1.0 + stretch));
        let ratio = (s.x * s.y * s.z) / (clamped.x * clamped.y * clamped.z);
        let jp = plastic * ratio;
        p = clamp(jp, SNOW_JP_MIN, SNOW_JP_MAX);
        // Past the plastic ratio's range the rest stays elastic
        // (`snow_yield` in mpm_material.rs).
        s = clamped * pow(jp / p, 1.0 / 3.0);
    } else if (params.law == 3u) {
        // Elastic: nothing is given up.
    } else {
        let alpha = params.law_a;
        let cohesion = params.law_b;
        let e = log(max(abs(s), vec3<f32>(MIN_STRETCH))) - vec3<f32>(cohesion);
        let tr = e.x + e.y + e.z;
        if (tr >= 0.0) {
            s = exp3(vec3<f32>(cohesion));
            p = exp(0.5 * tr);
        } else {
            let dev = e - vec3<f32>(tr / 3.0);
            let dev_len = length(dev);
            let gamma = dev_len + CONE_SCALE * tr * alpha;
            var proj = e;
            if (gamma > 0.0 && dev_len > 0.0) {
                proj = e - dev * (gamma / dev_len);
            }
            s = exp3(proj + vec3<f32>(cohesion));
            p = 1.0;
        }
    }
    res.f = svd.u * diag(s) * transpose(svd.v);
    res.plastic = p;
    return res;
}

// ---- Stencils.

struct Stencil {
    base: vec3<u32>,
    f: vec3<f32>,
    w: array<vec3<f32>, 3>,
};

fn stencil(x: vec3<f32>) -> Stencil {
    let cells = (x - params.origin) / params.dx;
    let top = vec3<f32>(params.dims) - vec3<f32>(3.0);
    let b = min(max(floor(cells - vec3<f32>(0.5)), vec3<f32>(0.0)), top);
    let f = cells - b;
    var s: Stencil;
    s.base = vec3<u32>(b);
    s.f = f;
    s.w[0] = 0.5 * (vec3<f32>(1.5) - f) * (vec3<f32>(1.5) - f);
    s.w[1] = vec3<f32>(0.75) - (f - vec3<f32>(1.0)) * (f - vec3<f32>(1.0));
    s.w[2] = 0.5 * (f - vec3<f32>(0.5)) * (f - vec3<f32>(0.5));
    return s;
}

fn node_index(n: vec3<u32>) -> u32 {
    return (n.z * params.dims.y + n.y) * params.dims.x + n.x;
}

fn fixed(v: f32) -> i32 {
    return i32(clamp(v * FIXED, -2.0e9, 2.0e9));
}

// ---- Kernels.

// Gravity on every point at the start of a substep.
@compute @workgroup_size(64)
fn begin(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = point_index(id);
    if (i >= params.points) {
        return;
    }
    let at = i * STRIDE;
    store3(at + 3u, load3(at + 3u) + params.gravity);
}

// The material's constraint on a point, then its P2G.
@compute @workgroup_size(64)
fn p2g(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = point_index(id);
    if (i >= params.points) {
        return;
    }
    let at = i * STRIDE;
    let x = load3(at);
    let d = load3(at + 3u);
    let dd = constrain(load_m(at + 15u), pts[at + 24u], load_m(at + 6u));
    store_m(at + 6u, dd);
    var s = stencil(x);
    for (var k = 0u; k < 3u; k++) {
        for (var j = 0u; j < 3u; j++) {
            for (var l = 0u; l < 3u; l++) {
                let weight = s.w[l].x * s.w[j].y * s.w[k].z * params.share;
                let off = vec3<f32>(f32(l), f32(j), f32(k)) - s.f;
                let m = (d + dd * off) * weight;
                let n = node_index(s.base + vec3<u32>(l, j, k)) * 4u;
                atomicAdd(&sums[n], fixed(m.x));
                atomicAdd(&sums[n + 1u], fixed(m.y));
                atomicAdd(&sums[n + 2u], fixed(m.z));
                atomicAdd(&sums[n + 3u], fixed(weight));
            }
        }
    }
}

fn coulomb(v: vec3<f32>, surface: vec3<f32>, n: vec3<f32>, friction: f32) -> vec3<f32> {
    let relative = v - surface;
    let into = dot(relative, n);
    if (into >= 0.0) {
        return v;
    }
    let slide = relative - n * into;
    let slide_len = length(slide);
    var kept = vec3<f32>(0.0);
    if (slide_len > -friction * into && slide_len > TINY) {
        kept = slide * (1.0 + friction * into / slide_len);
    }
    return surface + kept;
}

// Momentum to displacement, and the domain's walls.
@compute @workgroup_size(64)
fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = point_index(id);
    if (n >= params.nodes) {
        return;
    }
    let mass = f32(atomicLoad(&sums[n * 4u + 3u])) / FIXED;
    if (mass <= 0.0) {
        grid[n] = vec4<f32>(0.0);
        return;
    }
    var v = vec3<f32>(
        f32(atomicLoad(&sums[n * 4u])),
        f32(atomicLoad(&sums[n * 4u + 1u])),
        f32(atomicLoad(&sums[n * 4u + 2u])),
    ) / FIXED / mass;
    let at = vec3<u32>(n % params.dims.x, (n / params.dims.x) % params.dims.y, n / (params.dims.x * params.dims.y));
    for (var a = 0u; a < 3u; a++) {
        var normal = vec3<f32>(0.0);
        if (at[a] < WALL_CELLS && v[a] < 0.0) {
            normal[a] = 1.0;
        } else if (at[a] + WALL_CELLS >= params.dims[a] && v[a] > 0.0) {
            normal[a] = -1.0;
        }
        if (any(normal != vec3<f32>(0.0))) {
            v = coulomb(v, vec3<f32>(0.0), normal, params.friction);
        }
    }
    grid[n] = vec4<f32>(v, mass);
}

// A node `gap` cells in front of a surface (moving `surface`) may close
// the gap but not cross it; one inside may not move further in. Coulomb
// friction takes `friction` times what is stopped off the slide.
fn coulomb_gap(v: vec3<f32>, surface: vec3<f32>, n: vec3<f32>, gap: f32, friction: f32) -> vec3<f32> {
    let relative = v - surface;
    let normal_part = dot(relative, n);
    let room = max(gap, 0.0);
    let into = normal_part + room;
    if (into >= 0.0) {
        return v;
    }
    let slide = relative - n * normal_part;
    let slide_len = length(slide);
    var kept = vec3<f32>(0.0);
    if (slide_len > -friction * into && slide_len > TINY) {
        kept = slide * (1.0 + friction * into / slide_len);
    }
    return surface - n * room + kept;
}

// `coulomb_gap` for a node on or inside a surface that holds it: up to
// `pull` of its displacement away from it is taken off, that hold presses
// like a normal force for the friction, and what it doesn't spend pulling
// back holds the node against sliding (`stick` in mpm_world.rs).
fn stick_gap(v: vec3<f32>, surface: vec3<f32>, n: vec3<f32>, gap: f32, friction: f32, pull: f32) -> vec3<f32> {
    if (gap > 0.0 || pull <= 0.0) {
        return coulomb_gap(v, surface, n, gap, friction);
    }
    let relative = v - surface;
    let away = dot(relative, n);
    let held = clamp(away, 0.0, pull);
    let pressed = max(-away, 0.0);
    let slide = relative - n * away;
    let slide_len = length(slide);
    let grip = friction * (held + pressed) + (pull - held);
    var kept = vec3<f32>(0.0);
    if (slide_len > grip && slide_len > TINY) {
        kept = slide * (1.0 - grip / slide_len);
    }
    return surface + n * (max(away, 0.0) - held) + kept;
}

// Nodes next to bodies may not move into them.
@compute @workgroup_size(64)
fn collide(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = point_index(id);
    if (e >= sub.contact_count) {
        return;
    }
    let c = contacts[sub.contact_start + e];
    let node = grid[c.node];
    if (node.w <= 0.0) {
        return;
    }
    var v = node.xyz;
    let pull = params.grip / node.w;
    if (any(c.n0.xyz != vec3<f32>(0.0))) {
        v = stick_gap(v, c.s0.xyz, c.n0.xyz, c.n0.w, params.friction, pull);
    }
    if (any(c.n1.xyz != vec3<f32>(0.0))) {
        v = stick_gap(v, c.s1.xyz, c.n1.xyz, c.n1.w, params.friction, pull);
    }
    grid[c.node] = vec4<f32>(v, node.w);
}

// Marks this substep's contact nodes for the points (`integrate`).
@compute @workgroup_size(64)
fn mark(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = point_index(id);
    if (e >= sub.contact_count) {
        return;
    }
    let index = sub.contact_start + e;
    lookup[contacts[index].node] = index + 1u;
}

// A point that ended up inside a body goes back onto its surface, without
// displacement into it. The nodes around it that touch a body each give
// the body's surface as a plane (their normal and distance). The point is
// inside only when it is behind every one of them (a node deep in a thin
// body can name the far face), and then goes out through the nearest. The
// CPU path projects onto the body itself (`keep_out_of_bodies`).
fn keep_out(x_in: vec3<f32>, d_in: vec3<f32>, at: u32) -> vec3<f32> {
    var x = x_in;
    let cells = (x - params.origin) / params.dx;
    let top = vec3<f32>(params.dims) - vec3<f32>(2.0);
    let base = vec3<u32>(clamp(floor(cells), vec3<f32>(0.0), top));
    var nearest = -1.0e30;
    var outside = false;
    var normal = vec3<f32>(0.0);
    var surface = vec3<f32>(0.0);
    for (var c = 0u; c < 8u; c++) {
        let corner = base + vec3<u32>(c & 1u, (c >> 1u) & 1u, (c >> 2u) & 1u);
        let found = lookup[node_index(corner)];
        if (found == 0u) {
            continue;
        }
        let contact = contacts[found - 1u];
        let offset = cells - vec3<f32>(corner);
        for (var k = 0u; k < 2u; k++) {
            let n = select(contact.n0, contact.n1, k == 1u);
            let s = select(contact.s0, contact.s1, k == 1u);
            if (all(n.xyz == vec3<f32>(0.0))) {
                continue;
            }
            let depth = n.w + dot(n.xyz, offset);
            outside = outside || depth >= 0.0;
            if (depth > nearest) {
                nearest = depth;
                normal = n.xyz;
                surface = s.xyz;
            }
        }
    }
    if (!outside && nearest > -1.0e30) {
        x -= normal * (nearest * params.dx);
        store3(at, x);
        store3(at + 3u, coulomb_gap(d_in, surface, normal, 0.0, params.friction));
    }
    return x;
}

// G2P: a point's displacement and deformation displacement from the grid.
@compute @workgroup_size(64)
fn g2p(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = point_index(id);
    if (i >= params.points) {
        return;
    }
    let at = i * STRIDE;
    var s = stencil(load3(at));
    var d = vec3<f32>(0.0);
    var cols = mat3x3<f32>(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    var fill = 0.0;
    for (var k = 0u; k < 3u; k++) {
        for (var j = 0u; j < 3u; j++) {
            for (var l = 0u; l < 3u; l++) {
                let weight = s.w[l].x * s.w[j].y * s.w[k].z;
                let off = vec3<f32>(f32(l), f32(j), f32(k)) - s.f;
                let node = grid[node_index(s.base + vec3<u32>(l, j, k))];
                let wd = node.xyz * weight;
                d += wd;
                cols[0] += wd * off.x;
                cols[1] += wd * off.y;
                cols[2] += wd * off.z;
                fill += node.w * weight;
            }
        }
    }
    store3(at + 3u, d);
    store_m(at + 6u, cols * 4.0);
    if (params.law == 0u) {
        let seen = 1.0 / max(fill, TINY);
        if (seen < 1.0) {
            let j = pts[at + 24u];
            pts[at + 24u] = j + (seen - j) * GRID_VOLUME_MIX;
        }
    }
}

// The points move and their deformation settles; they stay a cell
// inside the domain.
@compute @workgroup_size(64)
fn integrate(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = point_index(id);
    if (i >= params.points) {
        return;
    }
    let at = i * STRIDE;
    let lo = params.origin + vec3<f32>(params.dx);
    let hi = params.origin + (vec3<f32>(params.dims) - vec3<f32>(2.0)) * params.dx;
    let d = load3(at + 3u);
    let moved = load3(at) + d * params.dx;
    store3(at, moved);
    let x = clamp(keep_out(moved, d, at), lo, hi);
    store3(at, x);
    let settled = settle(load_m(at + 15u), pts[at + 24u], load_m(at + 6u));
    store_m(at + 15u, settled.f);
    pts[at + 24u] = settled.plastic;
}
