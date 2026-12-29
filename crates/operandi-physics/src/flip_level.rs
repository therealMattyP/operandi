//! What the FLIP liquid's pressure solve needs to know about where the
//! liquid and the bodies are, finer than whole voxels:
//!
//! * **The liquid's level set** at each voxel centre: the distance to the
//!   nearest particle minus a particle radius (Zhu and Bridson 2005), so
//!   the free surface can sit between two voxel centres instead of on a
//!   voxel face (the ghost-fluid boundary in `flip_pressure.rs`).
//! * **How open each voxel face is**: the share of the face outside every
//!   body, from the bodies' signed distance at the face's four corners
//!   (the face weights of Batty, Bertails and Bridson 2007, "A Fast
//!   Variational Framework for Accurate Solid-Fluid Coupling"), and the
//!   bodies' velocity there. Closed walls are shut faces.
//!
//! Only the grid points near a body get an exact distance (a body's
//! distance query is the expensive part); the rest only need to know
//! which side they are on, which the solid voxels already say.

use crate::flip_grid::{Faces, cell_of};
use crate::flip_seed::PlacedCollider;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_world::{array, vector};

/// How far a particle counts towards the averaged surface, in voxels.
const KERNEL_REACH: f32 = 2.0;
/// The averaged surface's radius, in voxels: with [`KERNEL_REACH`], a
/// flat block of liquid gets its surface on the voxel face where the
/// seeding put it (see the tests below).
const AVERAGED_RADIUS: f32 = 0.54;
/// How far past the surface the level set is worked out, in voxels:
/// further is just "outside".
pub(crate) const FAR: f32 = 3.0;
/// The level set of a liquid voxel is at most this far inside, and of an
/// air voxel at least this far outside, in voxels, so the surface between
/// them never lands on either centre.
const SIDE_MARGIN: f32 = 1.0e-3;
/// Faces less open than this share are shut: a sliver of a face would
/// only add a near-zero weight to the solve.
const MIN_OPEN: f32 = 0.01;

/// Particle indices per voxel, voxel by voxel.
struct Bins {
    start: Vec<u32>,
    items: Vec<u32>,
}

fn bins(d: &Dims, positions: &[[f32; 3]]) -> Bins {
    let mut start = vec![0u32; d.cells() + 1];
    let cells: Vec<usize> = positions.iter().map(|p| cell_of(d, *p)).collect();
    for &c in &cells {
        start[c + 1] += 1;
    }
    for c in 0..d.cells() {
        start[c + 1] += start[c];
    }
    let mut fill = start.clone();
    let mut items = vec![0u32; positions.len()];
    for (i, &c) in cells.iter().enumerate() {
        items[fill[c] as usize] = i as u32;
        fill[c] += 1;
    }
    Bins { start, items }
}

fn ijk_of(d: &Dims, c: usize) -> [usize; 3] {
    [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])]
}

/// The liquid's level set at each voxel centre (metres, negative inside)
/// and the liquid voxels it agrees with.
pub(crate) struct LiquidLevel {
    pub phi: Vec<f32>,
    /// Voxels holding a particle, less those at the surface whose level
    /// set says outside: a stray particle just above the surface doesn't
    /// make its voxel liquid (that voxel would pin the pressure a whole
    /// voxel higher than its neighbours' surface and stir the liquid).
    pub liquid: Vec<bool>,
}

impl LiquidLevel {
    /// Takes the voxels of `count` particles that hold more than `share`
    /// (what fills one) in with the liquid, whatever the level set says.
    /// Particles crowded into a voxel's corner lie further from its centre
    /// than the surface's radius, so it reads as air there. Air takes in
    /// any flow, so ever more liquid would run into that corner and never
    /// leave it (shallow water on a floor that cuts through its voxels).
    pub(crate) fn take_in_full(&mut self, d: &Dims, count: &[u32], solid: &[bool], share: u32) {
        for (c, &held) in count.iter().enumerate() {
            if held > share && !solid[c] && !self.liquid[c] {
                self.liquid[c] = true;
                self.phi[c] = self.phi[c].min(-SIDE_MARGIN * d.dx);
            }
        }
    }
}

/// The level set and liquid voxels from the particles and the voxels
/// holding one or filled under a narrow band (`occupied`, solids already
/// left out; `filled`, the deep voxels, which count as full of particles).
///
/// Only voxels at or next to the surface get a value from the particles;
/// deeper ones are just far inside or outside. The value is Zhu and
/// Bridson's averaged-position surface: the distance to the weighted mean
/// of the particles within [`KERNEL_REACH`] voxels, minus a radius. A
/// plain distance to the nearest particle follows each particle's random
/// jitter much more (what jitter is left, `flip_pressure.rs` settles).
/// Closed walls mirror the particles near them, or the
/// mean would lean away from every wall.
#[cfg(test)]
pub(crate) fn liquid_level(
    d: &Dims,
    positions: &[[f32; 3]],
    filled: Option<&[bool]>,
    occupied: &[bool],
    closed: [bool; 6],
) -> LiquidLevel {
    liquid_level_on(d, (positions, filled), occupied, closed, None)
}

/// The step on the graphics card whose particles give the level set, when
/// Compute is GPU (`flip_gpu.rs`).
#[cfg(feature = "gpu")]
pub(crate) type LevelCard<'a, 'b> = Option<&'a crate::flip_gpu::CardStep<'b>>;
/// Without the `gpu` feature there is never a card.
#[cfg(not(feature = "gpu"))]
pub(crate) type LevelCard<'a, 'b> = Option<&'a NoCard<'b>>;

/// What stands for a step on the card without the `gpu` feature: there
/// never is one.
#[cfg(not(feature = "gpu"))]
pub(crate) enum NoCard<'b> {
    #[allow(dead_code)]
    Never(std::convert::Infallible, std::marker::PhantomData<&'b ()>),
}

/// [`liquid_level`], with the surface's values worked out on `card` when
/// there is one (the CPU when it can't).
pub(crate) fn liquid_level_on(
    d: &Dims,
    (positions, filled): (&[[f32; 3]], Option<&[bool]>),
    occupied: &[bool],
    closed: [bool; 6],
    card: LevelCard,
) -> LiquidLevel {
    let surface: Vec<bool> = par_map(d.cells(), |c| at_surface(d, occupied, c));
    let band: Vec<bool> = par_map(d.cells(), |c| {
        surface[c] || neighbours(d, c).any(|m| surface[m])
    });
    let on_card = phi_on_card(d, (positions, filled), occupied, &band, closed, card);
    let mut phi = on_card.unwrap_or_else(|| {
        raw_phi(
            d,
            positions,
            filled,
            occupied,
            &band,
            closed,
            AVERAGED_RADIUS,
        )
    });
    let liquid: Vec<bool> = (0..d.cells())
        .map(|c| occupied[c] && (!surface[c] || phi[c] < 0.0))
        .collect();
    let margin = SIDE_MARGIN * d.dx;
    for (p, &l) in phi.iter_mut().zip(&liquid) {
        *p = if l { p.min(-margin) } else { p.max(margin) };
    }
    LiquidLevel { phi, liquid }
}

/// [`raw_phi`] on the graphics card, or `None` without one or when it
/// can't.
#[cfg(feature = "gpu")]
fn phi_on_card(
    d: &Dims,
    (positions, filled): (&[[f32; 3]], Option<&[bool]>),
    liquid: &[bool],
    band: &[bool],
    closed: [bool; 6],
    card: LevelCard,
) -> Option<Vec<f32>> {
    use crate::flip_gpu::{LEVEL_BAND, LEVEL_FILLED, LEVEL_LIQUID};
    let card = card.filter(|c| c.len() == positions.len())?;
    let flags: Vec<u32> = (0..d.cells())
        .map(|c| {
            let full = filled.is_some_and(|f| f[c]);
            [
                (band[c], LEVEL_BAND),
                (liquid[c], LEVEL_LIQUID),
                (full, LEVEL_FILLED),
            ]
            .into_iter()
            .fold(0, |bits, (on, bit)| if on { bits | bit } else { bits })
        })
        .collect();
    card.raw_phi(&flags, closed, AVERAGED_RADIUS)
}

/// Without the `gpu` feature the CPU always works it out.
#[cfg(not(feature = "gpu"))]
fn phi_on_card(
    _: &Dims,
    _: (&[[f32; 3]], Option<&[bool]>),
    _: &[bool],
    _: &[bool],
    _: [bool; 6],
    card: LevelCard,
) -> Option<Vec<f32>> {
    let _ = card;
    None
}

/// The up to six face neighbours of voxel `c`.
fn neighbours(d: &Dims, c: usize) -> impl Iterator<Item = usize> + '_ {
    let ijk = ijk_of(d, c);
    let stride = [1, d.n[0], d.n[0] * d.n[1]];
    (0..3).flat_map(move |a| {
        let below = (ijk[a] > 0).then(|| c - stride[a]);
        let above = (ijk[a] + 1 < d.n[a]).then(|| c + stride[a]);
        [below, above].into_iter().flatten()
    })
}

fn at_surface(d: &Dims, liquid: &[bool], c: usize) -> bool {
    neighbours(d, c).any(|m| liquid[m] != liquid[c])
}

/// The walls within `reach` of `centre` that mirror particles: per axis,
/// the plane's coordinate, if any.
fn mirrors(d: &Dims, closed: [bool; 6], centre: [f32; 3], reach: f32) -> [Option<f32>; 3] {
    [0, 1, 2].map(|a| {
        let lo = d.origin[a];
        let hi = lo + d.n[a] as f32 * d.dx;
        if closed[2 * a] && centre[a] - lo < reach {
            Some(lo)
        } else if closed[2 * a + 1] && hi - centre[a] < reach {
            Some(hi)
        } else {
            None
        }
    })
}

/// The averaged-position surface's value at the `band` voxels' centres
/// (far inside or outside elsewhere, by `liquid`).
#[allow(clippy::too_many_arguments)]
fn raw_phi(
    d: &Dims,
    positions: &[[f32; 3]],
    filled: Option<&[bool]>,
    liquid: &[bool],
    band: &[bool],
    closed: [bool; 6],
    radius: f32,
) -> Vec<f32> {
    let bins = bins(d, positions);
    let r = radius * d.dx;
    let reach = KERNEL_REACH * d.dx;
    let span = KERNEL_REACH.ceil() as usize;
    let far = FAR * d.dx;
    par_map(d.cells(), |c| {
        if band[c] {
            let ijk = ijk_of(d, c);
            let centre = d.cell_centre(ijk[0], ijk[1], ijk[2]);
            let lo = ijk.map(|v| v.saturating_sub(span));
            let hi = [0, 1, 2].map(|a| (ijk[a] + span).min(d.n[a] - 1));
            let walls = mirrors(d, closed, centre, reach);
            // The non-empty sets of mirroring walls (each axis at most once).
            let flip_sets: Vec<usize> = (1..8usize)
                .filter(|&f| (0..3).all(|a| (f >> a) & 1 == 0 || walls[a].is_some()))
                .collect();
            let mut weight = 0.0f32;
            let mut mean = [0.0f32; 3];
            let mut add = |p: [f32; 3]| {
                let s2 = (0..3).map(|a| (p[a] - centre[a]).powi(2)).sum::<f32>() / (reach * reach);
                if s2 < 1.0 {
                    let w = (1.0 - s2).powi(3);
                    weight += w;
                    for a in 0..3 {
                        mean[a] += w * p[a];
                    }
                }
            };
            for k in lo[2]..=hi[2] {
                for j in lo[1]..=hi[1] {
                    for i in lo[0]..=hi[0] {
                        let m = d.cell(i, j, k);
                        let own = bins.items[bins.start[m] as usize..bins.start[m + 1] as usize]
                            .iter()
                            .map(|&p| positions[p as usize]);
                        // A filled voxel (deep liquid under a narrow band)
                        // stands in with eight points laid out 2×2×2.
                        let stand_in = filled
                            .is_some_and(|f| f[m])
                            .then(|| {
                                (0..8).map(move |s| {
                                    let ijk = [i, j, k];
                                    std::array::from_fn::<f32, 3, _>(|a| {
                                        let sub = ((s >> a) & 1) as f32;
                                        d.origin[a] + (ijk[a] as f32 + 0.25 + 0.5 * sub) * d.dx
                                    })
                                })
                            })
                            .into_iter()
                            .flatten();
                        for p in own.chain(stand_in) {
                            add(p);
                            for &flips in &flip_sets {
                                let mut q = p;
                                for (a, plane) in walls.iter().enumerate() {
                                    if let (true, Some(plane)) = ((flips >> a) & 1 == 1, plane) {
                                        q[a] = 2.0 * plane - p[a];
                                    }
                                }
                                add(q);
                            }
                        }
                    }
                }
            }
            if weight > 0.0 {
                let dist = (0..3)
                    .map(|a| (mean[a] / weight - centre[a]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                (dist - r).clamp(-far, far)
            } else {
                far
            }
        } else if liquid[c] {
            -far
        } else {
            far
        }
    })
}

/// Where the surface crosses between a liquid voxel (level set `inside`,
/// negative) and an air one (`outside`, positive), as a share of the way
/// from the liquid's centre.
pub(crate) fn crossing(inside: f32, outside: f32) -> f32 {
    inside / (inside - outside)
}

/// The faces' open shares and the bodies' velocity at them.
pub(crate) struct SolidFaces {
    /// 0 (shut) to 1 (open), per face across x, y and z.
    pub open: Faces,
    /// m/s of whatever covers the face (zero for a wall).
    pub velocity: Faces,
    /// Which of the placed colliders covers the face ([`NO_BODY`] for
    /// none, a wall or a face deep inside a body).
    pub owner: [Vec<u32>; 3],
}

/// [`SolidFaces::owner`] of a face no placed collider covers.
pub(crate) const NO_BODY: u32 = u32::MAX;

/// A grid point's signed distance to the nearest body (negative inside)
/// and which body that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NodeDistance {
    phi: f32,
    body: Option<u32>,
}

impl NodeDistance {
    /// No further than `phi` from `body` (`flip_thin.rs`).
    pub fn at_most(&mut self, phi: f32, body: u32) {
        if phi < self.phi {
            *self = NodeDistance {
                phi,
                body: Some(body),
            };
        }
    }
}

/// Samples along each axis of a voxel for [`room_in`].
const ROOM_SAMPLES: usize = 4;

/// The share of voxel `c` outside every body, from the distances at its
/// eight corners (linear between them).
pub(crate) fn room_in(d: &Dims, nodes: &[NodeDistance], c: usize) -> f32 {
    let nn = node_dims(d);
    let ijk = ijk_of(d, c);
    let corner = |s: usize| {
        let at = [0, 1, 2].map(|a| ijk[a] + ((s >> a) & 1));
        nodes[at[0] + nn[0] * (at[1] + nn[1] * at[2])].phi
    };
    let phi: [f32; 8] = std::array::from_fn(corner);
    if phi.iter().all(|&p| p >= 0.0) {
        return 1.0;
    }
    let step = 1.0 / ROOM_SAMPLES as f32;
    let place = |n: usize| (n as f32 + 0.5) * step;
    let mut open = 0.0;
    for n in 0..ROOM_SAMPLES.pow(3) {
        let at = [n, n / ROOM_SAMPLES, n / ROOM_SAMPLES.pow(2)].map(|v| place(v % ROOM_SAMPLES));
        let here: f32 = (0..8)
            .map(|s| {
                let weight = |a: usize| {
                    if (s >> a) & 1 == 1 {
                        at[a]
                    } else {
                        1.0 - at[a]
                    }
                };
                phi[s] * weight(0) * weight(1) * weight(2)
            })
            .sum();
        // A sample's own little voxel, cut by the surface through it.
        open += (0.5 + here / (step * d.dx)).clamp(0.0, 1.0);
    }
    open * step.powi(3)
}

fn node_dims(d: &Dims) -> [usize; 3] {
    d.n.map(|v| v + 1)
}

/// Every grid point's distance to the bodies: exact near solid voxels,
/// just inside or outside elsewhere.
pub(crate) fn node_distances(
    d: &Dims,
    solid: &[bool],
    bodies: &[PlacedCollider],
) -> Vec<NodeDistance> {
    node_distances_by(d, solid, !bodies.is_empty(), |ijk| {
        exact_distance(d, ijk, bodies)
    })
}

/// [`node_distances`] with the exact distance of a grid point near a
/// solid voxel from `exact` (by its place in `d`'s grid points), so a box
/// can take what its domain already worked out (`flip_solid_cache.rs`).
/// Which points count as near comes from `solid` alone, as always.
pub(crate) fn node_distances_by(
    d: &Dims,
    solid: &[bool],
    has_bodies: bool,
    exact: impl Fn([usize; 3]) -> NodeDistance + Sync,
) -> Vec<NodeDistance> {
    let nn = node_dims(d);
    let far = FAR * d.dx;
    let any = solid.iter().any(|&s| s);
    let near: Vec<bool> = if any {
        par_map(d.cells(), |c| {
            solid[c] || face_neighbour_solid(d, solid, ijk_of(d, c))
        })
    } else {
        Vec::new()
    };
    par_map(nn[0] * nn[1] * nn[2], |node| {
        if !any {
            return NodeDistance {
                phi: far,
                body: None,
            };
        }
        let ijk = [node % nn[0], (node / nn[0]) % nn[1], node / (nn[0] * nn[1])];
        // The up to eight voxels around this grid point.
        let mut any_solid = false;
        let mut all_solid = true;
        let mut near_solid = false;
        for corner in 0..8 {
            let cell = [0, 1, 2].map(|a| ijk[a] as i64 - ((corner >> a) & 1) as i64);
            if (0..3).any(|a| cell[a] < 0 || cell[a] >= d.n[a] as i64) {
                continue;
            }
            let c = d.cell(cell[0] as usize, cell[1] as usize, cell[2] as usize);
            any_solid |= solid[c];
            all_solid &= solid[c];
            near_solid |= near[c];
        }
        if !near_solid || !has_bodies {
            return NodeDistance {
                phi: if any_solid && all_solid { -far } else { far },
                body: None,
            };
        }
        exact(ijk)
    })
}

/// The signed distance from grid point `ijk` of `d` to the nearest of
/// `bodies` within two voxels (or the far distance).
fn exact_distance(d: &Dims, ijk: [usize; 3], bodies: &[PlacedCollider]) -> NodeDistance {
    let p = [0, 1, 2].map(|a| d.origin[a] + ijk[a] as f32 * d.dx);
    let mut best = NodeDistance {
        phi: FAR * d.dx,
        body: None,
    };
    for (n, b) in bodies.iter().enumerate() {
        let (lo, hi) = (b.aabb.mins, b.aabb.maxs);
        let reach = 2.0 * d.dx;
        let x = vector(p);
        if x.x < lo.x - reach || x.y < lo.y - reach || x.z < lo.z - reach {
            continue;
        }
        if x.x > hi.x + reach || x.y > hi.y + reach || x.z > hi.z + reach {
            continue;
        }
        let proj = b.collider.shape.project_point(&b.pose, x, false);
        let dist = (proj.point - x).length();
        let phi = if proj.is_inside { -dist } else { dist };
        if phi < best.phi {
            best = NodeDistance {
                phi,
                body: Some(n as u32),
            };
        }
    }
    best
}

fn face_neighbour_solid(d: &Dims, solid: &[bool], ijk: [usize; 3]) -> bool {
    (0..3).any(|a| {
        let mut down = ijk;
        let mut up = ijk;
        let below = ijk[a] > 0 && {
            down[a] -= 1;
            solid[d.cell(down[0], down[1], down[2])]
        };
        let above = ijk[a] + 1 < d.n[a] && {
            up[a] += 1;
            solid[d.cell(up[0], up[1], up[2])]
        };
        below || above
    })
}

/// The share of a triangle with corner values `v` (linear between them)
/// below zero.
fn triangle_inside(v: [f32; 3]) -> f32 {
    let inside = v.iter().filter(|&&x| x < 0.0).count();
    match inside {
        0 => 0.0,
        3 => 1.0,
        _ => {
            // The corner alone on its side, and the share of the
            // triangle on that corner's side.
            let lone = (0..3).find(|&n| (v[n] < 0.0) == (inside == 1)).unwrap_or(0);
            let a = v[lone];
            let [b, c] = [v[(lone + 1) % 3], v[(lone + 2) % 3]];
            let share = (a / (a - b)) * (a / (a - c));
            if inside == 1 { share } else { 1.0 - share }
        }
    }
}

/// The share of a square face below zero, from its corners in order
/// around it: four triangles to the centre, which gets the mean.
pub(crate) fn square_inside(corners: [f32; 4]) -> f32 {
    let centre = corners.iter().sum::<f32>() / 4.0;
    (0..4)
        .map(|n| triangle_inside([corners[n], corners[(n + 1) % 4], centre]))
        .sum::<f32>()
        / 4.0
}

/// Every face's open share and the velocity of what covers it.
/// `unknown` is the voxels that get a pressure (the liquid and the solid
/// voxels beside it); `cell_velocity` is the solid voxels' velocity, for
/// faces deep inside a body.
#[cfg(test)]
pub(crate) fn solid_faces(
    d: &Dims,
    closed: [bool; 6],
    (solid, unknown): (&[bool], &[bool]),
    cell_velocity: &[[f32; 3]],
    bodies: &[PlacedCollider],
) -> SolidFaces {
    let nodes = node_distances(d, solid, bodies);
    solid_faces_from(d, closed, (solid, unknown), cell_velocity, (bodies, &nodes))
}

/// [`solid_faces`] from the grid points' distances to the bodies, worked
/// out already ([`node_distances`] or [`node_distances_by`]).
pub(crate) fn solid_faces_from(
    d: &Dims,
    closed: [bool; 6],
    (solid, unknown): (&[bool], &[bool]),
    cell_velocity: &[[f32; 3]],
    (bodies, nodes): (&[PlacedCollider], &[NodeDistance]),
) -> SolidFaces {
    let nn = node_dims(d);
    let node = |ijk: [usize; 3]| nodes[ijk[0] + nn[0] * (ijk[1] + nn[1] * ijk[2])];
    let mut open: Faces = [0, 1, 2].map(|a| vec![1.0f32; d.face_size(a).iter().product()]);
    let mut velocity: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
    let mut owner = [0, 1, 2].map(|a| vec![NO_BODY; d.face_size(a).iter().product()]);
    for axis in 0..3 {
        let size = d.face_size(axis);
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let faces = par_map(open[axis].len(), |face| {
            let ijk = [
                face % size[0],
                (face / size[0]) % size[1],
                face / (size[0] * size[1]),
            ];
            let wall = (ijk[axis] == 0 && closed[2 * axis])
                || (ijk[axis] == d.n[axis] && closed[2 * axis + 1]);
            if wall {
                return (0.0, 0.0, NO_BODY);
            }
            let at = |du: usize, dv: usize| {
                let mut c = ijk;
                c[u] += du;
                c[v] += dv;
                node(c)
            };
            let corners = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
            let share = 1.0 - square_inside(corners.map(|n| n.phi));
            let share = if share < MIN_OPEN || beside_buried(d, solid, unknown, ijk, axis) {
                0.0
            } else {
                share.min(1.0)
            };
            if share >= 1.0 {
                return (1.0, 0.0, NO_BODY);
            }
            let nearest = corners
                .iter()
                .min_by(|a, b| a.phi.total_cmp(&b.phi))
                .and_then(|n| n.body);
            let speed = match nearest {
                Some(b) => body_velocity(&bodies[b as usize], d, ijk, axis),
                None => cell_side_velocity(d, solid, cell_velocity, ijk, axis),
            };
            (share, speed, nearest.unwrap_or(NO_BODY))
        });
        for (face, (share, speed, body)) in faces.into_iter().enumerate() {
            open[axis][face] = share;
            velocity[axis][face] = speed;
            owner[axis][face] = body;
        }
    }
    SolidFaces {
        open,
        velocity,
        owner,
    }
}

/// Whether the face at `ijk` across `axis` leads into a solid voxel that
/// gets no pressure (none of its neighbours is liquid). An opening its
/// corners see there (a body's side lying on a grid plane, or the seam
/// where two bodies meet) runs on inside the bodies, and the projection
/// would take the voxel at its end for air: a channel the liquid drains
/// through, under a wall standing on the floor say.
fn beside_buried(d: &Dims, solid: &[bool], unknown: &[bool], ijk: [usize; 3], axis: usize) -> bool {
    let buried = |c: [usize; 3]| {
        let c = d.cell(c[0], c[1], c[2]);
        solid[c] && !unknown[c]
    };
    let mut below = ijk;
    let lower = ijk[axis] > 0 && {
        below[axis] -= 1;
        buried(below)
    };
    lower || (ijk[axis] < d.n[axis] && buried(ijk))
}

/// Body `b`'s velocity along `axis` at the centre of a face.
pub(crate) fn body_velocity(b: &PlacedCollider, d: &Dims, ijk: [usize; 3], axis: usize) -> f32 {
    let p = d.world(Dims::node_offset(Some(axis)), ijk[0], ijk[1], ijk[2]);
    let x = vector(p);
    array(b.linear + b.angular.cross(x - b.centre))[axis]
}

/// The mean velocity along `axis` of the solid voxels either side of a
/// face.
fn cell_side_velocity(
    d: &Dims,
    solid: &[bool],
    cell_velocity: &[[f32; 3]],
    ijk: [usize; 3],
    axis: usize,
) -> f32 {
    let mut sum = 0.0;
    let mut count = 0.0;
    for below in [true, false] {
        let mut c = ijk;
        if below {
            if c[axis] == 0 {
                continue;
            }
            c[axis] -= 1;
        } else if c[axis] >= d.n[axis] {
            continue;
        }
        let cell = d.cell(c[0], c[1], c[2]);
        if solid[cell] {
            sum += cell_velocity[cell][axis];
            count += 1.0;
        }
    }
    if count > 0.0 { sum / count } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_shares() {
        assert_eq!(square_inside([1.0; 4]), 0.0);
        assert_eq!(square_inside([-1.0; 4]), 1.0);
        // Half the square below a straight line through its middle.
        let half = square_inside([-1.0, 1.0, 1.0, -1.0]);
        assert!((half - 0.5).abs() < 1.0e-6, "{half}");
        // A quarter-ish corner.
        let corner = square_inside([-1.0, 1.0, 3.0, 1.0]);
        assert!(corner > 0.0 && corner < 0.25, "{corner}");
    }

    /// A floor filling the bottom layer of voxels, its top on a grid
    /// plane, with liquid over its first two columns only. The side faces
    /// between its voxels have their lower corners inside and their upper
    /// ones on the surface, which reads as half open. Under the liquid
    /// that is harmless (those voxels get a pressure); a face into a floor
    /// voxel with no liquid over it is shut, or the liquid would drain
    /// along the floor's top row into "air" there.
    #[test]
    fn faces_into_buried_solid_voxels_are_shut() {
        let d = Dims {
            n: [4, 3, 4],
            dx: 1.0,
            origin: [0.0; 3],
        };
        let solid: Vec<bool> = (0..d.cells()).map(|c| ijk_of(&d, c)[1] == 0).collect();
        let unknown: Vec<bool> = (0..d.cells()).map(|c| ijk_of(&d, c)[0] < 2).collect();
        let at_rest = vec![[0.0; 3]; d.cells()];
        let faces = solid_faces(&d, [false; 6], (&solid, &unknown), &at_rest, &[]);
        let size = d.face_size(0);
        let open = |i: usize, j: usize, k: usize| faces.open[0][i + size[0] * (j + size[1] * k)];
        for k in 0..4 {
            assert_eq!(open(1, 0, k), 0.5, "{k}");
            assert_eq!(open(2, 0, k), 0.0, "{k}");
            assert_eq!(open(3, 0, k), 0.0, "{k}");
            assert_eq!(open(2, 1, k), 1.0, "{k}");
        }
    }

    #[test]
    fn a_flat_block_has_its_surface_half_a_voxel_out() {
        // A slab of particles seeded 2×2×2 per voxel filling z layers 0..4
        // of an 8-voxel-tall grid: the surface should sit near z = 4.
        let d = Dims {
            n: [4, 4, 8],
            dx: 1.0,
            origin: [0.0; 3],
        };
        let mut positions = Vec::new();
        for k in 0..4 {
            for j in 0..4 {
                for i in 0..4 {
                    for s in 0..8 {
                        let o = [s & 1, (s >> 1) & 1, (s >> 2) & 1].map(|b| 0.25 + 0.5 * b as f32);
                        positions.push([i as f32 + o[0], j as f32 + o[1], k as f32 + o[2]]);
                    }
                }
            }
        }
        let occupied: Vec<bool> = (0..d.cells()).map(|c| c / 16 < 4).collect();
        let level = liquid_level(&d, &positions, None, &occupied, [true; 6]);
        assert_eq!(level.liquid, occupied);
        let phi = level.phi;
        let (inside, outside) = (phi[d.cell(1, 1, 3)], phi[d.cell(1, 1, 4)]);
        let surface = 3.5 + crossing(inside, outside);
        assert!((surface - 4.0).abs() < 0.02, "surface at {surface}");
    }
}
