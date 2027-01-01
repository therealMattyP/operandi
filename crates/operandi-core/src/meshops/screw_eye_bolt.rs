//! The Screw op's lifting eye bolt head (similar to DIN 580,
//! `meshop_screw.rs`): a round collar with a ring standing on it.
//!
//! The ring is a torus swept in the XY plane. Its lowest part sinks into
//! the collar, so a patch of the torus grid around its bottom is left out
//! and the patch's edge is moved along the torus, towards the patch's
//! middle, onto the collar's top plane. The collar's top face then runs
//! from its rim in to that edge: one closed body of quads, as if the
//! ring had been welded on.
use crate::screw_heads::HeadMesh;
use crate::screw_parts::{Part, Piece};
use crate::screw_shells::{P2, fillet, sweep};
use crate::screw_uv::{CHART_HEAD, CHART_SWEPT};
use std::f64::consts::PI;

/// The ring's patch edge stays this far (share of the tube radius) above
/// the collar before it is moved onto it.
const EDGE_MARGIN: f64 = 0.08;
/// Rings on the collar's top face between its rim and the ring.
const TOP_RINGS: usize = 2;
/// The collar's edge chamfer, as a share of its height.
const COLLAR_CHAMFER: f64 = 0.12;

/// The eye's dimensions in metres (catalog order: ring inner and outer
/// diameter, collar diameter and height, overall height).
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub d2: f64,
    pub d3: f64,
    pub d4: f64,
    pub e: f64,
    pub h: f64,
}

/// The torus: centre line radius, tube radius and centre height.
#[derive(Clone, Copy)]
struct Torus {
    r: f64,
    rt: f64,
    yc: f64,
}
impl Torus {
    /// The point at angle `b` along the ring (0 = bottom) and `c` around
    /// the tube (0 = facing away from the ring's centre).
    fn at(&self, b: f64, c: f64) -> [f64; 3] {
        let k = self.r + self.rt * c.cos();
        [k * b.sin(), self.yc - k * b.cos(), self.rt * c.sin()]
    }
}

/// Moves the grid point (b, c) towards the patch's middle (0, 0) in
/// angle space until it reaches the plane y = `plane`; returns its
/// angles. The torus rises monotonically along that line.
fn onto_plane(t: &Torus, b: f64, c: f64, plane: f64) -> (f64, f64) {
    if t.at(b, c)[1] <= plane {
        return (b, c);
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        if t.at(m * b, m * c)[1] < plane {
            lo = m;
        } else {
            hi = m;
        }
    }
    (hi * b, hi * c)
}

/// The patch's half sizes in angle (along the ring, around the tube):
/// the smallest whose edge stays above the collar.
fn patch_half_angles(t: &Torus, plane: f64) -> (f64, f64) {
    let lift = plane + EDGE_MARGIN * t.rt;
    let along = ((t.yc - lift) / (t.r + t.rt)).clamp(-1., 1.).acos();
    let around = ((t.yc - t.r - lift) / t.rt).clamp(-1., 0.985).acos();
    (along.max(0.2), around.min(0.94 * PI))
}

/// The patch edge's grid points (k along the ring, j around the tube),
/// in order around the patch.
fn patch_edge(a: usize, b: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(2 * (a + b));
    out.extend((0..a).map(|k| (k, 0)));
    out.extend((0..b).map(|j| (a, j)));
    out.extend((1..=a).rev().map(|k| (k, b)));
    out.extend((1..=b).rev().map(|j| (0, j)));
    out
}

/// Tube points the ring should get: this share of the collar's rays,
/// and at least `MIN_TUBE`.
const TUBE_SHARE: f64 = 0.25;
const MIN_TUBE: f64 = 8.;
/// How much a coarser tube counts against an uneven collar.
const TUBE_WEIGHT: f64 = 2.;

/// The patch left out of the torus grid: `a` steps along the ring and
/// `b` around the tube, its edge moved onto the collar's plane.
struct Patch {
    a: usize,
    b: usize,
    n_ring: usize,
    n_tube: usize,
    beta0: f64,
    gamma0: f64,
    edge: Vec<(usize, usize)>,
    on_plane: Vec<(f64, f64)>,
    edge_pts: Vec<[f64; 3]>,
    /// The edge points' angles around Y.
    theta: Vec<f64>,
}
impl Patch {
    fn new(t: &Torus, plane: f64, half: usize, a: usize, min: (f64, f64)) -> Self {
        let b = half - a;
        let n_ring = ((PI * a as f64 / min.0).floor() as usize).max(a + 3);
        let n_tube = ((PI * b as f64 / min.1).floor() as usize).max(b + 2);
        let beta0 = PI * a as f64 / n_ring as f64;
        let gamma0 = PI * b as f64 / n_tube as f64;
        let edge = patch_edge(a, b);
        let on_plane: Vec<(f64, f64)> = edge
            .iter()
            .map(|&(k, j)| {
                let bb = -beta0 + 2. * PI * k as f64 / n_ring as f64;
                let cc = -gamma0 + 2. * PI * j as f64 / n_tube as f64;
                onto_plane(t, bb, cc, plane)
            })
            .collect();
        let edge_pts: Vec<[f64; 3]> = on_plane.iter().map(|&(bb, cc)| t.at(bb, cc)).collect();
        let theta = edge_pts
            .iter()
            .map(|p| (-p[2]).atan2(p[0]).rem_euclid(2. * PI))
            .collect();
        Patch {
            a,
            b,
            n_ring,
            n_tube,
            beta0,
            gamma0,
            edge,
            on_plane,
            edge_pts,
            theta,
        }
    }
    /// Lower is better: the widest gap between edge angles against the
    /// even step, and a tube coarser than wanted.
    fn score(&self) -> f64 {
        let mut th = self.theta.clone();
        th.sort_by(f64::total_cmp);
        let n = th.len();
        let widest = (0..n)
            .map(|i| (th[(i + 1) % n] - th[i]).rem_euclid(2. * PI))
            .fold(0., f64::max);
        let want = (TUBE_SHARE * n as f64).max(MIN_TUBE);
        let coarse = ((want - self.n_tube as f64) / want).max(0.);
        widest * n as f64 / (2. * PI) + TUBE_WEIGHT * coarse
    }
}

/// Whether the angles mostly rise along the list.
fn winds_up(theta: &[f64]) -> bool {
    let mut sum = 0.;
    for i in 0..theta.len() {
        let mut dt = theta[(i + 1) % theta.len()] - theta[i];
        if dt > PI {
            dt -= 2. * PI;
        } else if dt < -PI {
            dt += 2. * PI;
        }
        sum += dt;
    }
    sum > 0.
}

/// Builds the eye bolt's head on a shank of diameter `d`: `rays` even
/// rays at the shank (its open bottom ring).
pub fn build_eye_head(eye: Eye, d: f64, hole_r: f64, rays: usize) -> HeadMesh {
    let t = Torus {
        r: 0.25 * (eye.d2 + eye.d3),
        rt: 0.25 * (eye.d3 - eye.d2),
        yc: eye.h - 0.5 * eye.d3,
    };
    let (beta_min, gamma_min) = patch_half_angles(&t, eye.e);
    // The patch's split between the ring's and the tube's direction: the
    // one whose edge angles around Y come out the most even, so the
    // collar's rays stay evenly spread; its edge has `rays` points.
    let half = rays / 2;
    let plan = (1..half)
        .map(|a| Patch::new(&t, eye.e, half, a, (beta_min, gamma_min)))
        .min_by(|x, y| x.score().total_cmp(&y.score()))
        .expect("a head has at least 4 rays");
    let Patch {
        a,
        b,
        n_ring,
        n_tube,
        beta0,
        gamma0,
        edge,
        on_plane,
        edge_pts,
        theta,
    } = plan;
    let angle_b = |k: usize| -beta0 + 2. * PI * k as f64 / n_ring as f64;
    let angle_c = |j: usize| -gamma0 + 2. * PI * j as f64 / n_tube as f64;
    let rising = winds_up(&theta);
    let start = (0..theta.len())
        .min_by(|&x, &y| theta[x].total_cmp(&theta[y]))
        .unwrap_or(0);
    let edge_of_ray = |ray: usize| {
        let n = edge.len();
        if rising {
            (start + ray) % n
        } else {
            (start + n - ray) % n
        }
    };
    let (mut part, grid) = build_collar(eye, d, hole_r, rays, &|ray| {
        let p = edge_pts[edge_of_ray(ray)];
        // The angle nearest the ray's own, so the top face doesn't wind.
        let even = 2. * PI * ray as f64 / rays as f64;
        let dt = (theta[edge_of_ray(ray)] - even + PI).rem_euclid(2. * PI) - PI;
        (p[0].hypot(p[2]), even + dt)
    });
    // The torus, its patch edge on the collar's last station.
    let mut ids = vec![vec![u32::MAX; n_tube + 1]; n_ring + 1];
    let mut params = vec![vec![(0., 0.); n_tube + 1]; n_ring + 1];
    for ray in 0..rays {
        let i = edge_of_ray(ray);
        let (k, j) = edge[i];
        ids[k][j] = grid[ray][grid[ray].len() - 1];
        params[k][j] = on_plane[i];
    }
    for k in 0..n_ring {
        for j in 0..n_tube {
            if !(k <= a && j <= b) {
                let (bb, cc) = (angle_b(k), angle_c(j));
                part.points.push(t.at(bb, cc));
                ids[k][j] = part.points.len() as u32 - 1;
                params[k][j] = (bb, cc);
            }
        }
    }
    // Wrap the last row and column onto the first, a turn on in angle.
    for k in 0..=n_ring {
        ids[k][n_tube] = ids[k % n_ring][0];
        params[k][n_tube] = {
            let (bb, cc) = params[k % n_ring][0];
            (bb + if k == n_ring { 2. * PI } else { 0. }, cc + 2. * PI)
        };
    }
    for j in 0..n_tube {
        ids[n_ring][j] = ids[0][j];
        let (bb, cc) = params[0][j];
        params[n_ring][j] = (bb + 2. * PI, cc);
    }
    for k in 0..n_ring {
        for j in 0..n_tube {
            if k < a && j < b {
                continue; // the patch
            }
            let cells = [(k, j), (k + 1, j), (k + 1, j + 1), (k, j + 1)];
            let poly = cells.map(|(kk, jj)| ids[kk][jj]).to_vec();
            let uv = cells.map(|(kk, jj)| {
                let (bb, cc) = params[kk][jj];
                [t.r * bb, t.rt * cc]
            });
            part.push_poly_uv(poly, &uv, Piece::Head, CHART_SWEPT);
        }
    }
    let ring = grid.iter().map(|g| g[0]).collect::<Vec<u32>>();
    let ring_y = ring
        .iter()
        .map(|&i| part.points[i as usize][1])
        .fold(f64::INFINITY, f64::min);
    HeadMesh {
        part,
        ring,
        seat: 0.,
        ring_y,
        top: Vec::new(),
        band: None,
        slot_half: None,
        notes: Vec::new(),
    }
}

/// The collar: fillet at the shank, seat, side and top face, the top
/// face ending on the ring's patch edge (`edge(ray)` = its radius and
/// angle). Returns the part and its ray grid.
fn build_collar(
    eye: Eye,
    d: f64,
    hole_r: f64,
    rays: usize,
    edge: &dyn Fn(usize) -> (f64, f64),
) -> (Part, Vec<Vec<u32>>) {
    let rf = 0.06 * d;
    let ch = COLLAR_CHAMFER * eye.e;
    // The collar is at least a little wider than the ring's footprint.
    let reach = (0..rays).map(|r| edge(r).0).fold(0., f64::max);
    let r4 = (0.5 * eye.d4).max(reach + 1.5 * ch);
    let mut all = Vec::with_capacity(rays);
    for ray in 0..rays {
        let even = 2. * PI * ray as f64 / rays as f64;
        let (re, te) = edge(ray);
        // The fillet stays on the even angles to meet the shank; the seat
        // turns the rays onto the ring's edge angles, so the top face
        // runs straight in from the rim.
        let mut prof: Vec<P2> = fillet(hole_r, rf);
        let mut angles = vec![even; prof.len()];
        prof.push((0.5 * (hole_r + rf + r4), 0.));
        angles.push(0.5 * (even + te));
        prof.extend([(r4 - ch, 0.), (r4, ch), (r4, eye.e - ch), (r4 - ch, eye.e)]);
        angles.extend([te; 4]);
        let r_top = r4 - ch;
        for s in 1..=TOP_RINGS + 1 {
            let f = s as f64 / (TOP_RINGS + 1) as f64;
            prof.push((r_top + (re - r_top) * f, eye.e));
            angles.push(te);
        }
        all.push((prof, angles));
    }
    sweep(&all, &|_| (Piece::Head, CHART_HEAD))
}
