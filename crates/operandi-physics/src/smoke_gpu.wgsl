// Smoke advection on the graphics card (stage 9; smoke_gpu.rs). The same
// MacCormack step as smoke_advect.rs: trace each node back with a midpoint
// step, sample there (forward), trace forward from the node, sample the
// forward result there and add half the round trip's error, or keep the
// forward sample where that leaves the range it read. Two passes, because
// the second reads the first one's result at other nodes.

struct Params {
    // The box's voxels along x, y, z (w: the sides clean, still air comes
    // in through, bit s for side s = -x, +x, -y, +y, -z, +z), and the field's nodes.
    n: vec4<u32>,
    size: vec4<u32>,
    // Where node 0 sits, in voxels; w: the step in seconds.
    offset: vec4<f32>,
    // x: 1 / voxel size; y: how many nodes the field has.
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> u: array<f32>;
@group(0) @binding(2) var<storage, read> v: array<f32>;
@group(0) @binding(3) var<storage, read> w: array<f32>;
@group(0) @binding(4) var<storage, read> src: array<f32>;
@group(0) @binding(5) var<storage, read_write> forward: array<f32>;
@group(0) @binding(6) var<storage, read_write> range: array<vec2<f32>>;
@group(0) @binding(7) var<storage, read_write> out: array<f32>;

struct Stencil {
    base: u32,
    step: vec3<u32>,
    frac: vec3<f32>,
};

// The eight nodes around `g` (voxels from the corner) in a field of `size`
// nodes whose node 0 sits at `offset`; clamped to the field.
fn stencil(size: vec3<u32>, offset: vec3<f32>, g: vec3<f32>) -> Stencil {
    var s: Stencil;
    let stride = vec3<u32>(1u, size.x, size.x * size.y);
    s.base = 0u;
    for (var a = 0u; a < 3u; a++) {
        let top = size[a] - 1u;
        let x = min(max(g[a] - offset[a], 0.0), f32(top));
        var i0 = u32(x);
        if (top > 0u) {
            i0 = min(i0, top - 1u);
            s.step[a] = stride[a];
        } else {
            i0 = 0u;
            s.step[a] = 0u;
        }
        s.base += i0 * stride[a];
        s.frac[a] = min(x - f32(i0), 1.0);
    }
    return s;
}

fn blend(s: Stencil, c: array<f32, 8>) -> f32 {
    let fx = s.frac.x;
    let x0 = c[0] + (c[1] - c[0]) * fx;
    let x1 = c[2] + (c[3] - c[2]) * fx;
    let x2 = c[4] + (c[5] - c[4]) * fx;
    let x3 = c[6] + (c[7] - c[6]) * fx;
    let y0 = x0 + (x1 - x0) * s.frac.y;
    let y1 = x2 + (x3 - x2) * s.frac.y;
    return y0 + (y1 - y0) * s.frac.z;
}

fn corners_u(s: Stencil) -> array<f32, 8> {
    let b = s.base; let x = s.step.x; let y = s.step.y; let z = s.step.z;
    return array<f32, 8>(u[b], u[b + x], u[b + y], u[b + x + y],
        u[b + z], u[b + x + z], u[b + y + z], u[b + x + y + z]);
}
fn corners_v(s: Stencil) -> array<f32, 8> {
    let b = s.base; let x = s.step.x; let y = s.step.y; let z = s.step.z;
    return array<f32, 8>(v[b], v[b + x], v[b + y], v[b + x + y],
        v[b + z], v[b + x + z], v[b + y + z], v[b + x + y + z]);
}
fn corners_w(s: Stencil) -> array<f32, 8> {
    let b = s.base; let x = s.step.x; let y = s.step.y; let z = s.step.z;
    return array<f32, 8>(w[b], w[b + x], w[b + y], w[b + x + y],
        w[b + z], w[b + x + z], w[b + y + z], w[b + x + y + z]);
}
fn corners_src(s: Stencil) -> array<f32, 8> {
    let b = s.base; let x = s.step.x; let y = s.step.y; let z = s.step.z;
    return array<f32, 8>(src[b], src[b + x], src[b + y], src[b + x + y],
        src[b + z], src[b + x + z], src[b + y + z], src[b + x + y + z]);
}
fn corners_forward(s: Stencil) -> array<f32, 8> {
    let b = s.base; let x = s.step.x; let y = s.step.y; let z = s.step.z;
    return array<f32, 8>(forward[b], forward[b + x], forward[b + y], forward[b + x + y],
        forward[b + z], forward[b + x + z], forward[b + y + z], forward[b + x + y + z]);
}

// Voxels per second at `g`.
fn velocity(g: vec3<f32>) -> vec3<f32> {
    let n = p.n.xyz;
    let su = stencil(n + vec3<u32>(1u, 0u, 0u), vec3<f32>(0.0, 0.5, 0.5), g);
    let sv = stencil(n + vec3<u32>(0u, 1u, 0u), vec3<f32>(0.5, 0.0, 0.5), g);
    let sw = stencil(n + vec3<u32>(0u, 0u, 1u), vec3<f32>(0.5, 0.5, 0.0), g);
    let per_voxel = p.extra.x;
    return vec3<f32>(
        blend(su, corners_u(su)) * per_voxel,
        blend(sv, corners_v(sv)) * per_voxel,
        blend(sw, corners_w(sw)) * per_voxel,
    );
}

fn trace_from(g: vec3<f32>, v0: vec3<f32>, dt: f32) -> vec3<f32> {
    let mid = g - 0.5 * dt * v0;
    let v1 = velocity(mid);
    return g - dt * v1;
}

fn node_of(i: u32) -> vec3<f32> {
    let size = p.size.xyz;
    let ijk = vec3<u32>(i % size.x, (i / size.x) % size.y, i / (size.x * size.y));
    return vec3<f32>(ijk) + p.offset.xyz;
}

fn index(id: vec3<u32>) -> u32 {
    // Up to 65535 × 64 nodes per row of workgroups; more rows along y.
    return id.x + id.y * 65535u * 64u;
}

// Whether `g` (voxels from the box's corner) lies past an open side, where
// the air is clean (smoke_advect.rs `Ambient`).
fn past_open_side(g: vec3<f32>) -> bool {
    let n = vec3<f32>(p.n.xyz);
    for (var a = 0u; a < 3u; a++) {
        if ((p.n.w & (1u << (2u * a))) != 0u && g[a] < 0.0) { return true; }
        if ((p.n.w & (1u << (2u * a + 1u))) != 0u && g[a] > n[a]) { return true; }
    }
    return false;
}

@compute @workgroup_size(64)
fn forward_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= u32(p.extra.y)) { return; }
    let g = node_of(i);
    let back = trace_from(g, velocity(g), p.offset.w);
    if (past_open_side(back)) {
        forward[i] = 0.0;
        range[i] = vec2<f32>(0.0, 0.0);
        return;
    }
    let s = stencil(p.size.xyz, p.offset.xyz, back);
    let c = corners_src(s);
    var lo = c[0];
    var hi = c[0];
    for (var k = 1u; k < 8u; k++) {
        lo = min(lo, c[k]);
        hi = max(hi, c[k]);
    }
    forward[i] = blend(s, c);
    range[i] = vec2<f32>(lo, hi);
}

@compute @workgroup_size(64)
fn correct_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = index(id);
    if (i >= u32(p.extra.y)) { return; }
    let g = node_of(i);
    let ahead = trace_from(g, velocity(g), -p.offset.w);
    let s = stencil(p.size.xyz, p.offset.xyz, ahead);
    let round_trip = blend(s, corners_forward(s));
    let r = range[i];
    let sharpened = forward[i] + 0.5 * (src[i] - round_trip);
    let outside = sharpened < r.x || sharpened > r.y;
    out[i] = select(sharpened, forward[i], outside);
}
