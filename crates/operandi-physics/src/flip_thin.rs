//! Bodies without an inside the liquid's grid can see: triangle meshes (a
//! one-polygon ground, an open bowl) and plates thinner than a voxel. No
//! voxel centre lies in them, so the pressure solve let the liquid fall
//! straight through, and a particle that hopped over one was never inside
//! it to be pushed out.
//!
//! * **The grid.** Where liquid lies on one side of such a body only, the
//!   other side counts as solid for [`DEPTH`] voxels: the liquid rests on
//!   the surface itself, as finely as on a thick body (`flip_level.rs`).
//!   Which side is wet comes from the liquid near each place ([`Votes`]),
//!   so it doesn't matter which way the polygons face, and a bowl holds
//!   water inside while some runs down its outside.
//! * **Both sides wet** (or a mesh whose two walls are closer than a
//!   voxel): every voxel face whose link between the two voxel centres
//!   goes through the body is shut, as for cloth (`flip_cloth.rs`). The
//!   surface is then only as fine as the voxels.
//! * **The particles.** A hop that goes through the surface ends on it, on
//!   the side it came from ([`stay_on_side`]), also when the body moves.
//!
//! Only bodies the simulation doesn't move (static and kinematic ones): a
//! thin dynamic body is still too small for the liquid to feel.
//!
//! Own design. Bodies in collider order, voxels in grid order: the same
//! input gives the same bits.

use rapier3d::math::{Rotation, Vector};
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::parry::query::{PointQuery, Ray};
use rapier3d::parry::shape::{Shape, TriMesh};

use crate::flip::FlipFrame;
use crate::flip_level::{NodeDistance, SolidFaces, body_velocity};
use crate::flip_seed::PlacedCollider;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_world::{Solids, array, cell_range, vector};

/// Voxels: a plate this thin can lie between two voxel centres.
const THIN: f32 = 1.0;
/// Voxels a body must span along two axes to count: a wire or a crumb
/// thinner than the grid is not a wall.
const WIDE: f32 = 2.0;
/// Voxels behind a surface that count as solid: two, so that no way from
/// voxel to voxel steps over them, however the surface is turned.
const DEPTH: f32 = 2.0;
/// Voxels from a surface within which liquid makes its side wet: what
/// falls on it arrives in the next steps.
const WET_REACH: f32 = 2.5;
/// Voxels around a wet place that count as wet too, each way.
const WET_SPREAD: usize = 2;
/// A point is in front of or behind a surface when the way to its nearest
/// place leaves it at least this steeply (the cosine to the normal). Less
/// is beside its rim. A box's corner is 0.58.
const FACING: f32 = 0.5;
/// Voxels: a point this close lies on the surface, which counts as solid
/// (a ground halfway up its voxels goes through their centres).
const ON: f32 = 1.0e-3;
/// The way off a surface this square to it (the cosine) needs no look at
/// the polygons next door.
const SQUARE: f32 = 0.999;
/// Polygons this close to a place, as a share of the way to it, meet there.
const EDGE: f32 = 1.0e-3;
/// Voxels off the surface a stopped particle is put.
const MARGIN: f32 = 0.01;
/// Rounds of stopping a hop: in a corner the place on one polygon can lie
/// behind the next.
const ROUNDS: usize = 3;

const FRONT: u8 = 1;
const BACK: u8 = 2;

/// Whether a collider has no inside voxels of `dx` could find.
pub(crate) fn is_thin(shape: &dyn Shape, dx: f32) -> bool {
    let mut sides = array(shape.compute_local_aabb().extents());
    sides.sort_by(f32::total_cmp);
    let wall = shape.as_trimesh().is_some() || sides[0] < THIN * dx;
    wall && sides[1] >= WIDE * dx
}

/// Which sides of a thin body are wet, by the voxel of the nearest place
/// on it.
pub(crate) struct Votes {
    /// The voxels kept: from `lo`, `n` along each axis.
    lo: [usize; 3],
    n: [usize; 3],
    d: Dims,
    /// [`FRONT`] and [`BACK`] bits.
    wet: Vec<u8>,
}

impl Votes {
    /// The bits at the voxel of `p`; none outside.
    fn at(&self, p: Vector) -> u8 {
        self.index(p).map_or(0, |i| self.wet[i])
    }

    fn index(&self, p: Vector) -> Option<usize> {
        let p = array(p);
        let mut at = [0usize; 3];
        for a in 0..3 {
            let v = ((p[a] - self.d.origin[a]) / self.d.dx).floor() as i64 - self.lo[a] as i64;
            at[a] = usize::try_from(v).ok().filter(|&v| v < self.n[a])?;
        }
        Some(at[0] + self.n[0] * (at[1] + self.n[1] * at[2]))
    }

    /// Every bit spread [`WET_SPREAD`] voxels each way.
    fn spread(&mut self) {
        let stride = [1, self.n[0], self.n[0] * self.n[1]];
        for a in 0..3 {
            let from = self.wet.clone();
            for (i, wet) in self.wet.iter_mut().enumerate() {
                let at = (i / stride[a]) % self.n[a];
                for s in 1..=WET_SPREAD {
                    if at >= s {
                        *wet |= from[i - s * stride[a]];
                    }
                    if at + s < self.n[a] {
                        *wet |= from[i + s * stride[a]];
                    }
                }
            }
        }
    }
}

/// A point seen from a thin body.
struct Look {
    /// The nearest place on it, in the world.
    foot: Vector,
    /// Whether the point is in front of it ([`FRONT`]) or behind
    /// ([`BACK`]); 0 beside its rim.
    side: u8,
    /// How far the point is from the body, metres, and from the body's
    /// other side.
    off: f32,
    through: f32,
}

/// `p` seen from `body`, when it lies within `reach` metres.
fn look(body: &PlacedCollider, p: [f32; 3], reach: f32) -> Option<Look> {
    let x = vector(p);
    let (lo, hi) = (body.aabb.mins, body.aabb.maxs);
    let pad = Vector::splat(reach);
    if x.cmplt(lo - pad).any() || x.cmpgt(hi + pad).any() {
        return None;
    }
    let local = body.pose.inverse() * x;
    let shape = &body.collider.shape;
    let (foot, across, through) = match shape.as_trimesh() {
        Some(mesh) => {
            let near = mesh.project_local_point_with_max_dist(local, false, reach)?;
            let across = across_mesh(mesh, near.subshape, near.point, local - near.point);
            (near.point, across, across.abs())
        }
        None => {
            let near = shape.project_local_point(local, true);
            let bounds = shape.compute_local_aabb();
            let (sides, middle) = (array(bounds.extents()), bounds.center());
            let a = (0..3).min_by(|&a, &b| sides[a].total_cmp(&sides[b]))?;
            let across = local[a] - middle[a];
            (near.point, across, across.abs() + 0.5 * sides[a])
        }
    };
    let away = (local - foot).length();
    if away > reach {
        return None;
    }
    let side = if across.abs() < FACING * away {
        0
    } else if across >= 0.0 {
        FRONT
    } else {
        BACK
    };
    Some(Look {
        foot: body.pose * foot,
        side,
        off: away,
        through,
    })
}

/// How far `away` from the place `foot` on triangle `nearest` of a mesh
/// goes across the surface, along its normal. On an edge or a corner the
/// polygon it crosses most squarely counts: past the edge of a box, away
/// from its side is along its bottom.
fn across_mesh(mesh: &TriMesh, nearest: u32, foot: Vector, away: Vector) -> f32 {
    let along = |t: u32| {
        let normal = mesh.triangle(t).scaled_normal();
        away.dot(normal.normalize_or_zero())
    };
    let across = along(nearest);
    let length = away.length();
    if across.abs() >= SQUARE * length {
        return across;
    }
    let near = EDGE * length;
    let around = Aabb::from_half_extents(foot, Vector::splat(near));
    (mesh.bvh().intersect_aabb(&around))
        .filter(|&t| mesh.triangle(t).distance_to_local_point(foot, true) <= near)
        .map(along)
        .fold(
            across,
            |most, a| if a.abs() > most.abs() { a } else { most },
        )
}

/// How far point `p` is from what counts as solid of `body` (metres):
/// negative on the dry side of a wet place. `None` further off, and where
/// no liquid is near.
fn distance(body: &PlacedCollider, votes: &Votes, p: [f32; 3]) -> Option<f32> {
    let dx = votes.d.dx;
    let seen = look(body, p, DEPTH * dx)?;
    let wet = votes.at(seen.foot);
    if wet == 0 {
        return None;
    }
    let on = ON * dx;
    let dry = (seen.side == FRONT && wet == BACK) || (seen.side == BACK && wet == FRONT);
    Some(if seen.off <= on && wet != FRONT | BACK {
        -on
    } else if dry {
        -seen.through.min(DEPTH * dx - seen.off)
    } else {
        seen.off
    })
}

impl PlacedCollider<'_> {
    /// Whether liquid may not be put at `p`: inside the body, or behind a
    /// thin one.
    pub fn blocks(&self, p: [f32; 3]) -> bool {
        self.contains(p)
            || (self.votes.as_ref())
                .and_then(|votes| distance(self, votes, p))
                .is_some_and(|phi| phi < 0.0)
    }

    /// The furthest any place on the body goes in `h` seconds.
    #[cfg(feature = "gpu")]
    pub fn travel(&self, h: f32) -> f32 {
        let far = (self.aabb.center() - self.centre).length() + self.aabb.half_extents().length();
        (self.linear.length() + self.angular.length() * far) * h
    }
}

/// What the thin bodies do to one step's grid.
#[derive(Default)]
pub(crate) struct ThinWalls {
    /// The grid points near a surface: their index, how far from what
    /// counts as solid (negative inside), and the body.
    nodes: Vec<(usize, f32, u32)>,
    /// The voxels behind a surface, and their velocity.
    cells: Vec<(usize, [f32; 3])>,
    /// Voxel faces shut because the body goes through their link: the
    /// axis, the voxel above the face, the body.
    shut: Vec<(usize, [usize; 3], u32)>,
}

impl ThinWalls {
    /// Works out which sides of the thin ones of `placed` are wet (left
    /// in them for [`PlacedCollider::blocks`]) and what that makes solid
    /// on grid `d`.
    pub fn new(d: &Dims, liquid: &FlipFrame, placed: &mut [PlacedCollider]) -> ThinWalls {
        let mut walls = ThinWalls::default();
        for (n, body) in placed.iter_mut().enumerate() {
            if !body.thin {
                continue;
            }
            body.votes = votes(d, liquid, body);
            if let Some(votes) = &body.votes {
                walls.add(d, n as u32, body, votes);
            }
        }
        walls.cells.sort_by_key(|c| c.0);
        walls
    }

    fn add(&mut self, d: &Dims, n: u32, body: &PlacedCollider, votes: &Votes) {
        // The grid points around the voxels kept, one more than those.
        let nn = d.n.map(|v| v + 1);
        let m = votes.n.map(|v| v + 1);
        let place = |i: usize, m: [usize; 3]| [i % m[0], (i / m[0]) % m[1], i / (m[0] * m[1])];
        let nodes = par_map(m.iter().product(), |i| {
            let at = place(i, m);
            let ijk = [0, 1, 2].map(|a| votes.lo[a] + at[a]);
            let p = [0, 1, 2].map(|a| d.origin[a] + ijk[a] as f32 * d.dx);
            let phi = distance(body, votes, p)?;
            Some((ijk[0] + nn[0] * (ijk[1] + nn[1] * ijk[2]), phi, n))
        });
        self.nodes.extend(nodes.into_iter().flatten());
        // Per voxel: solid, or else which links up from it are cut.
        let cells = par_map(votes.wet.len(), |i| {
            let ijk = [0, 1, 2].map(|a| votes.lo[a] + place(i, votes.n)[a]);
            let p = d.cell_centre(ijk[0], ijk[1], ijk[2]);
            if votes.wet[i] == 0 {
                return (false, [false; 3]);
            }
            if distance(body, votes, p).is_some_and(|phi| phi < 0.0) {
                return (true, [false; 3]);
            }
            let links = [0, 1, 2].map(|a| {
                let mut q = p;
                q[a] += d.dx;
                ijk[a] + 1 < d.n[a] && first_hit(body, p, q).is_some()
            });
            (false, links)
        });
        let solid = |at: [usize; 3]| {
            let inside = (0..3).all(|a| at[a] < votes.n[a]);
            inside && cells[at[0] + votes.n[0] * (at[1] + votes.n[1] * at[2])].0
        };
        for (i, (is_solid, links)) in cells.iter().enumerate() {
            let at = place(i, votes.n);
            let ijk = [0, 1, 2].map(|a| votes.lo[a] + at[a]);
            if *is_solid {
                let p = vector(d.cell_centre(ijk[0], ijk[1], ijk[2]));
                let v = body.linear + body.angular.cross(p - body.centre);
                self.cells.push((d.cell(ijk[0], ijk[1], ijk[2]), array(v)));
            }
            for a in 0..3 {
                let (mut up, mut above) = (at, ijk);
                up[a] += 1;
                above[a] += 1;
                // Into a solid voxel its grid points say how open the
                // face is; between two of them it is shut.
                let cut = if *is_solid {
                    solid(up)
                } else {
                    links[a] && !solid(up)
                };
                if cut {
                    self.shut.push((a, above, n));
                }
            }
        }
    }

    /// Adds the voxels behind the surfaces to `solids`; `None` when there
    /// are none.
    pub fn with(&self, solids: &Solids) -> Option<Solids> {
        if self.cells.is_empty() {
            return None;
        }
        let mut all = Solids {
            solid: solids.solid.clone(),
            velocity: solids.velocity.clone(),
            matter: solids.matter.clone(),
        };
        for &(c, v) in &self.cells {
            if !all.solid[c] {
                all.solid[c] = true;
                all.velocity[c] = v;
            }
        }
        Some(all)
    }

    /// The grid points near the surfaces into the bodies' distances.
    pub fn lower(&self, nodes: &mut [NodeDistance]) {
        for &(i, phi, body) in &self.nodes {
            nodes[i].at_most(phi, body);
        }
    }

    /// Shuts the faces the bodies go through.
    pub fn shut(&self, d: &Dims, placed: &[PlacedCollider], faces: &mut SolidFaces) {
        for &(axis, ijk, body) in &self.shut {
            let size = d.face_size(axis);
            let face = ijk[0] + size[0] * (ijk[1] + size[1] * ijk[2]);
            faces.open[axis][face] = 0.0;
            faces.velocity[axis][face] = body_velocity(&placed[body as usize], d, ijk, axis);
            faces.owner[axis][face] = body;
        }
    }
}

/// Which sides of `body` the liquid (its particles, and under a narrow
/// band its deep voxels) lies near; `None` when it is nowhere near.
fn votes(d: &Dims, liquid: &FlipFrame, body: &PlacedCollider) -> Option<Votes> {
    let reach = WET_REACH * d.dx;
    // Past the liquid's reach as far as the spreading and the depth go.
    let around = body.aabb.loosened(reach + WET_SPREAD as f32 * d.dx);
    let range = cell_range(d, array(around.mins), array(around.maxs))?;
    let lo = range.map(|r| r.0);
    let n = range.map(|r| r.1 - r.0 + 1);
    let mut votes = Votes {
        lo,
        n,
        d: *d,
        wet: vec![0; n.iter().product()],
    };
    let vote = |p: [f32; 3]| {
        let seen = look(body, p, reach)?;
        Some((votes.index(seen.foot)?, seen.side))
    };
    let deep = |i: usize| {
        let c = liquid.interior[i].cell as usize;
        vote(d.cell_centre(c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])))
    };
    let cast = par_map(liquid.positions.len(), |i| vote(liquid.positions[i]));
    let cast_deep = par_map(liquid.interior.len(), deep);
    let mut any = 0;
    for (i, side) in cast.into_iter().chain(cast_deep).flatten() {
        votes.wet[i] |= side;
        any |= side;
    }
    if any == 0 {
        return None;
    }
    votes.spread();
    Some(votes)
}

/// Where the straight way from `from` to `to` first meets the body, and
/// its normal there against the way.
fn first_hit(body: &PlacedCollider, from: [f32; 3], to: [f32; 3]) -> Option<(Vector, Vector)> {
    let (a, b) = (vector(from), vector(to));
    let (lo, hi) = (a.min(b), a.max(b));
    if hi.cmplt(body.aabb.mins).any() || lo.cmpgt(body.aabb.maxs).any() {
        return None;
    }
    let ray = Ray::new(a, b - a);
    let shape = &body.collider.shape;
    let hit = shape.cast_ray_and_get_normal(&body.pose, &ray, 1.0, true)?;
    let normal = hit.normal.normalize_or_zero();
    if normal == Vector::ZERO || (hit.time_of_impact <= 0.0 && shape.as_trimesh().is_none()) {
        return None;
    }
    let facing = if normal.dot(ray.dir) > 0.0 {
        -normal
    } else {
        normal
    };
    Some((ray.point_at(hit.time_of_impact), facing))
}

/// Whether a thin body stands between `a` and `b`: liquid put at one can't
/// have come from the other.
pub(crate) fn parted(bodies: &[PlacedCollider], a: [f32; 3], b: [f32; 3]) -> bool {
    (bodies.iter()).any(|body| body.thin && first_hit(body, a, b).is_some())
}

/// Keeps a particle that hopped from `from` to `p` on its side of the thin
/// bodies: it ends on the surface it met, and gives up its velocity into
/// it (`stop`). `moved` is how long, in seconds, the bodies moved before
/// the hop: `from` goes along with them, so one that sweeps over a
/// particle takes it along.
pub(crate) fn stay_on_side(
    placed: &[PlacedCollider],
    (dx, moved): (f32, f32),
    from: [f32; 3],
    p: &mut [f32; 3],
    mut stop: impl FnMut(&PlacedCollider, Vector, Vector),
) {
    let margin = MARGIN * dx;
    let mut stopped = None;
    for _ in 0..ROUNDS {
        let mut clear = true;
        for body in placed.iter().filter(|b| b.thin) {
            let from = carried(body, from, moved);
            let Some((at, normal)) = first_hit(body, from, *p) else {
                continue;
            };
            // Along the surface as far as the hop went, or where it met it
            // when that leads around an edge.
            let slid =
                slide(body, *p, margin).filter(|(q, _)| first_hit(body, from, array(*q)).is_none());
            let (q, normal) = slid.unwrap_or((at + normal * margin, normal));
            *p = array(q);
            stop(body, at, normal);
            stopped = Some(from);
            clear = false;
        }
        if clear {
            stopped = None;
            break;
        }
    }
    // Wedged in where the bodies meet: it stays where it was.
    if let Some(from) = stopped {
        *p = from;
        return;
    }
    // One that slid up to a surface keeps its distance: on it, the next
    // hop couldn't tell which side it came from.
    for body in placed.iter().filter(|b| b.thin) {
        let Some(seen) = look(body, *p, margin) else {
            continue;
        };
        let off = vector(*p) - seen.foot;
        let away = array(seen.foot + off.normalize_or_zero() * margin);
        if !(placed.iter()).any(|b| b.thin && first_hit(b, *p, away).is_some()) {
            *p = away;
        }
    }
}

/// The place nearest to `p`, which went through `body`, on the side it came
/// from, `margin` off it, and the way there.
fn slide(body: &PlacedCollider, p: [f32; 3], margin: f32) -> Option<(Vector, Vector)> {
    let x = vector(p);
    let near = body.collider.shape.project_point(&body.pose, x, true);
    let normal = (near.point - x).normalize_or_zero();
    (normal != Vector::ZERO).then(|| (near.point + normal * margin, normal))
}

/// Where `body` takes a point of the world in `moved` seconds, up to where
/// it is now.
fn carried(body: &PlacedCollider, x: [f32; 3], moved: f32) -> [f32; 3] {
    if moved == 0.0 || (body.linear == Vector::ZERO && body.angular == Vector::ZERO) {
        return x;
    }
    let was = body.centre - body.linear * moved;
    let turn = Rotation::from_scaled_axis(body.angular * moved);
    array(body.centre + turn * (vector(x) - was))
}
