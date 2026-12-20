//! The smoke grid's layout and advection (stage 9).
//!
//! The grid is a MAC (staggered) grid, as in Harlow and Welch 1965 and
//! Fedkiw, Stam and Jensen 2001: density, temperature and fuel sit at
//! voxel centres, each velocity component on the faces across its axis.
//! Fields move with the air by semi-Lagrangian advection (Stam 1999),
//! tracing back with a midpoint (second-order Runge-Kutta) step, and are
//! sharpened with the MacCormack correction of Selle, Fedkiw, Kim, Liu and
//! Osher 2008 ("An Unconditionally Stable MacCormack Method"): advect
//! forward, advect the result back, add half the round trip's error, and
//! clamp to the values the forward step read so nothing overshoots.
//!
//! Each node's new value depends only on the old fields, so the nodes are
//! shared out over threads in fixed blocks ([`par_map`]) and the result is
//! the same bit for bit whatever the thread count.

/// The grid of one domain: voxels along x, y and z, their size and the
/// world position of the near corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dims {
    pub n: [usize; 3],
    pub dx: f32,
    pub origin: [f32; 3],
}

impl Dims {
    pub fn cells(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    pub fn cell(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.n[0] * (j + self.n[1] * k)
    }

    /// The voxel's place along x, y and z: the inverse of [`Dims::cell`].
    pub fn ijk(&self, c: usize) -> [usize; 3] {
        [
            c % self.n[0],
            (c / self.n[0]) % self.n[1],
            c / (self.n[0] * self.n[1]),
        ]
    }

    /// The nodes of the faces across `axis`: one more along that axis.
    pub fn face_size(&self, axis: usize) -> [usize; 3] {
        let mut size = self.n;
        size[axis] += 1;
        size
    }

    /// Where node `(i, j, k)` of a field sits, in voxels from the corner:
    /// cell-centred axes are half a voxel in.
    pub fn node_offset(axis: Option<usize>) -> [f32; 3] {
        let mut offset = [0.5; 3];
        if let Some(a) = axis {
            offset[a] = 0.0;
        }
        offset
    }

    pub fn world(&self, offset: [f32; 3], i: usize, j: usize, k: usize) -> [f32; 3] {
        let ijk = [i, j, k];
        [0, 1, 2].map(|a| self.origin[a] + (ijk[a] as f32 + offset[a]) * self.dx)
    }

    pub fn cell_centre(&self, i: usize, j: usize, k: usize) -> [f32; 3] {
        self.world([0.5; 3], i, j, k)
    }
}

/// One field on the grid: its values, nodes per axis and where node 0
/// sits (see [`Dims::node_offset`]).
#[derive(Clone, Copy)]
pub(crate) struct Field<'a> {
    pub data: &'a [f32],
    pub size: [usize; 3],
    pub offset: [f32; 3],
}

/// The eight nodes around a point and its place between them.
struct Stencil {
    /// Index of the near corner, and the steps to the next node along
    /// x, y and z (zero where the field has one node that way).
    base: usize,
    step: [usize; 3],
    frac: [f32; 3],
}

impl Stencil {
    /// `g` in voxels from the grid's corner; clamped to the field.
    #[inline(always)]
    fn new(f: &Field, g: [f32; 3]) -> Stencil {
        let stride = [1, f.size[0], f.size[0] * f.size[1]];
        let mut base = 0;
        let mut step = [0usize; 3];
        let mut frac = [0f32; 3];
        for a in 0..3 {
            let top = f.size[a] - 1;
            // max/min rather than clamp: no range assert in the hot
            // loop (and a NaN lands on node 0).
            let x = (g[a] - f.offset[a]).max(0.0).min(top as f32);
            let i0 = (x as usize).min(top.saturating_sub(1));
            base += i0 * stride[a];
            step[a] = if top > 0 { stride[a] } else { 0 };
            frac[a] = (x - i0 as f32).min(1.0);
        }
        Stencil { base, step, frac }
    }

    /// The eight values, x fastest.
    #[inline(always)]
    fn corners(&self, data: &[f32]) -> [f32; 8] {
        let [sx, sy, sz] = self.step;
        // One bounds check for the whole stencil.
        let d = &data[self.base..=self.base + sx + sy + sz];
        [
            d[0],
            d[sx],
            d[sy],
            d[sx + sy],
            d[sz],
            d[sx + sz],
            d[sy + sz],
            d[sx + sy + sz],
        ]
    }

    #[inline(always)]
    fn blend(&self, c: &[f32; 8]) -> f32 {
        let [fx, fy, fz] = self.frac;
        let x = |a: f32, b: f32| a + (b - a) * fx;
        let (x0, x1, x2, x3) = (x(c[0], c[1]), x(c[2], c[3]), x(c[4], c[5]), x(c[6], c[7]));
        let y0 = x0 + (x1 - x0) * fy;
        let y1 = x2 + (x3 - x2) * fy;
        y0 + (y1 - y0) * fz
    }
}

/// A trilinear sample of a field at `g` (in voxels from the grid's
/// corner), clamped to the grid.
#[inline(always)]
pub(crate) fn sample(f: &Field, g: [f32; 3]) -> f32 {
    let st = Stencil::new(f, g);
    st.blend(&st.corners(f.data))
}

/// The same, with the smallest and largest of the eight values it blends.
fn sample_range(f: &Field, g: [f32; 3]) -> (f32, f32, f32) {
    let st = Stencil::new(f, g);
    let c = st.corners(f.data);
    let lo = c.iter().fold(f32::INFINITY, |m, &v| m.min(v));
    let hi = c.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v));
    (st.blend(&c), lo, hi)
}

/// The air's velocity: the three face fields.
#[derive(Clone, Copy)]
pub(crate) struct Velocity<'a> {
    pub u: &'a [f32],
    pub v: &'a [f32],
    pub w: &'a [f32],
    pub d: Dims,
}

impl Velocity<'_> {
    /// Voxels per second at `g` (voxels from the grid's corner). Written
    /// out per axis: `[0, 1, 2].map(..)` doesn't inline here and was most
    /// of the cost of advection.
    #[inline(always)]
    fn at(&self, g: [f32; 3]) -> [f32; 3] {
        let per_voxel = 1.0 / self.d.dx;
        [
            self.component(0, self.u, g) * per_voxel,
            self.component(1, self.v, g) * per_voxel,
            self.component(2, self.w, g) * per_voxel,
        ]
    }

    /// The face field across `axis` sampled at `g`, in m/s.
    #[inline(always)]
    fn component(&self, axis: usize, data: &[f32], g: [f32; 3]) -> f32 {
        let field = Field {
            data,
            size: self.d.face_size(axis),
            offset: Dims::node_offset(Some(axis)),
        };
        sample(&field, g)
    }

    /// Where the air at `g` came from `dt` seconds ago (a negative `dt`:
    /// where it goes), by a midpoint step from `v0`, the velocity at `g`;
    /// in voxels.
    #[inline(always)]
    fn trace_from(&self, g: [f32; 3], v0: [f32; 3], dt: f32) -> [f32; 3] {
        let mid = [
            g[0] - 0.5 * dt * v0[0],
            g[1] - 0.5 * dt * v0[1],
            g[2] - 0.5 * dt * v0[2],
        ];
        let v1 = self.at(mid);
        [g[0] - dt * v1[0], g[1] - dt * v1[1], g[2] - dt * v1[2]]
    }
}

/// Below this many nodes a field is moved on one thread.
const PARALLEL_FROM: usize = 8192;

/// `(0..count).map(f)`, worked out in blocks on the machine's threads and
/// joined in order. Every element depends only on its index, so the
/// result doesn't depend on how many threads there are.
pub(crate) fn par_map<T: Send>(count: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    if count < PARALLEL_FROM || threads < 2 {
        return (0..count).map(f).collect();
    }
    let block = count.div_ceil(threads);
    let f = &f;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..count)
            .step_by(block)
            .map(|start| {
                let end = (start + block).min(count);
                scope.spawn(move || (start..end).map(f).collect::<Vec<T>>())
            })
            .collect();
        let mut out = Vec::with_capacity(count);
        for handle in handles {
            // A panicking block is a bug; pass it on.
            match handle.join() {
                Ok(part) => out.extend(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

/// The grid's open sides (−x, +x, −y, +y, −z, +z), past which lies clean,
/// still air: a value traced back from beyond one is 0, not the edge
/// voxel's. Clamping there let air drawn in through an open side carry
/// the edge's smoke and heat in with it, so a plume that reached a side
/// fed itself and filled the domain (#977).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ambient {
    pub open: [bool; 6],
}

impl Ambient {
    /// None closed: past every side is clean air.
    pub fn open(closed: [bool; 6]) -> Ambient {
        Ambient {
            open: closed.map(|c| !c),
        }
    }

    /// The sides as bits (bit `s` for side `s`), for the graphics card.
    #[cfg(feature = "gpu")]
    pub fn bits(&self) -> u32 {
        (0..6).filter(|&s| self.open[s]).map(|s| 1 << s).sum()
    }

    /// Whether `g` (in voxels from the grid's corner) lies past an open
    /// side of a grid of `n` voxels.
    #[inline(always)]
    fn outside(&self, n: [usize; 3], g: [f32; 3]) -> bool {
        (0..3).any(|a| {
            (self.open[2 * a] && g[a] < 0.0) || (self.open[2 * a + 1] && g[a] > n[a] as f32)
        })
    }
}

/// Moves fields that share their nodes (all cell-centred, or all on the
/// faces of one axis) with the air for `dt` seconds, MacCormack-corrected
/// and clamped. `size` and `offset` say where the nodes are; `ambient`
/// which sides clean, still air comes in through. The velocity needs it
/// too: air drawn in with the edge's own speed feeds the flow that draws
/// it in, and a small domain blows up.
pub(crate) fn advect(
    fields: &[&[f32]],
    size: [usize; 3],
    offset: [f32; 3],
    vel: &Velocity,
    dt: f32,
    ambient: Ambient,
) -> Vec<Vec<f32>> {
    let count = size[0] * size[1] * size[2];
    let node = |n: usize| {
        let (i, j, k) = (
            n % size[0],
            (n / size[0]) % size[1],
            n / (size[0] * size[1]),
        );
        [
            i as f32 + offset[0],
            j as f32 + offset[1],
            k as f32 + offset[2],
        ]
    };
    let traces = par_map(count, |n| {
        let g = node(n);
        // Both ways start from the same velocity at the node.
        let v0 = vel.at(g);
        (vel.trace_from(g, v0, dt), vel.trace_from(g, v0, -dt))
    });
    fields
        .iter()
        .map(|&data| {
            let field = Field { data, size, offset };
            // Forward: the plain semi-Lagrangian step, with the range it read.
            let forward = par_map(count, |n| {
                let back = traces[n].0;
                if ambient.outside(vel.d.n, back) {
                    (0.0, 0.0, 0.0)
                } else {
                    sample_range(&field, back)
                }
            });
            let values: Vec<f32> = forward.iter().map(|f| f.0).collect();
            // Back again, and half the round trip's error added on.
            let there = Field {
                data: &values,
                size,
                offset,
            };
            par_map(count, |n| {
                let round_trip = sample(&there, traces[n].1);
                let (value, lo, hi) = forward[n];
                (value + 0.5 * (data[n] - round_trip)).clamp(lo, hi)
            })
        })
        .collect()
}
